(() => {
  'use strict';

  function isChoice(choice) {
    if (!choice || typeof choice !== 'object' || Object.keys(choice).length !== 5) return false;
    const {release, revision, name, brand, package_ml} = choice;
    // Compare decimal strings without rounding a revision beyond JS safe integers.
    return typeof release === 'string' && /^[0-9a-f]{32}$/.test(release)
      && typeof revision === 'string' && /^[1-9][0-9]{0,18}$/.test(revision)
      && (revision.length < 19 || revision <= '9223372036854775807')
      && typeof name === 'string' && (brand === null || typeof brand === 'string')
      && Number.isInteger(package_ml) && package_ml >= 1 && package_ml <= 4294967295;
  }

  function isLookup(result) {
    return result && typeof result === 'object' && Object.keys(result).length === 2
      && typeof result.gtin14 === 'string' && /^[0-9]{14}$/.test(result.gtin14)
      && Array.isArray(result.choices) && result.choices.length <= 256
      && result.choices.every(isChoice);
  }

  const scanDigitLengths = new Map([['UPC_A', 12], ['UPC_E', 8], ['EAN_8', 8], ['EAN_13', 13]]);

  function isPngScan(result) {
    if (!result || typeof result !== 'object' || Object.keys(result).length !== 3) return false;
    const {format, digits, gtin14} = result;
    // Validate the wire shape; checksum validation and normalization belong to the server.
    return typeof digits === 'string' && digits.length === scanDigitLengths.get(format)
      && !/[^0-9]/.test(digits)
      && typeof gtin14 === 'string' && gtin14.length === 14 && !/[^0-9]/.test(gtin14);
  }

  function isLabelRead(result) {
    if (!result || typeof result !== 'object' || Object.keys(result).some(key =>
      !['text', 'names', 'brands', 'age_years', 'abv', 'volume_ml', 'thumbnail_png'].includes(key))) return false;
    const {text, names, brands, age_years, abv, volume_ml, thumbnail_png} = result;
    if (thumbnail_png !== undefined && (typeof thumbnail_png !== 'string' || thumbnail_png.length > 2 * 160 * 1024
      || thumbnail_png.length % 2 || !/^89504e470d0a1a0a[0-9a-f]+$/.test(thumbnail_png))) return false;
    const maxTextBytes = 16 * 1024;
    // Reject lone surrogates rather than counting TextEncoder's replacements as OCR text.
    const loneSurrogate = /[\uD800-\uDFFF]/u;
    if (typeof text !== 'string' || text.length > maxTextBytes || loneSurrogate.test(text)) return false;
    const encoder = new TextEncoder();
    if (encoder.encode(text).length > maxTextBytes) return false;

    // Repeated suggestions need separate source spans in the order read.
    function candidates(list, validValue) {
      if (!Array.isArray(list) || list.length > text.length) return false;
      let cursor = 0;
      for (const item of list) {
        if (!item || typeof item !== 'object' || Object.keys(item).length !== 2) return false;
        const {source, value} = item;
        if (typeof source !== 'string' || !source || source.length > text.length - cursor
            || loneSurrogate.test(source) || !validValue(value, source)) return false;
        const start = text.indexOf(source, cursor);
        if (start < 0) return false;
        cursor = start + source.length;
      }
      return true;
    }
    const integer = (min, max) => value => Number.isInteger(value) && value >= min && value <= max;
    const heading = (name, source) => typeof name === 'string' && name.length <= 512 && source.endsWith(name)
      && !/^\p{White_Space}*$/u.test(name) && !/\p{Cc}/u.test(name) && !loneSurrogate.test(name)
      && encoder.encode(name).length <= 512;
    return candidates(names, heading)
      && (brands === undefined || candidates(brands, heading))
      && candidates(age_years, integer(0, 65535))
      && candidates(abv, integer(0, 10000))
      && candidates(volume_ml, integer(1, 4294967295));
  }

  function mountPairing(doc, view) {
    const template = doc.getElementById('pairing-template');
    const form = template.content.querySelector('form');
    const pin = form.querySelector('#pairing-pin');
    const button = form.querySelector('button');
    const status = doc.getElementById('pairing-status');
    const heading = doc.getElementById('pairing-title');
    const unpairedHeading = heading?.textContent;
    const hint = pin.getAttribute('aria-describedby');
    const hintElement = doc.getElementById(hint);
    const unconfirmed = 'Pairing could not be confirmed. Check your connection and ask the owner for a fresh PIN.';
    let pending;
    let csrf;
    let unmount;
    let entryRequest;
    let retryAdvice = false;

    // Use the public origin root for WebKit's POST Origin calculation, not
    // the current page URL. Do not follow redirects or retry.
    function post(path, headers, body, signal) {
      return view.fetch(path, {
        method: 'POST', mode: 'same-origin', credentials: 'same-origin',
        redirect: 'error', cache: 'no-store',
        referrer: view.location.origin + '/', referrerPolicy: 'same-origin',
        headers, body, signal,
      });
    }

    function startEntry() {
      const labelEnabled = doc.getElementById('mobile-entry')?.hasAttribute('data-label-reader');
      const controller = new AbortController();
      entryRequest = controller;
      // A confirmed denial ends this entry session. Never tear down a new
      // pairing for a late response, or treat an uncertain save as denied.
      function checkAccess(response) {
        if (entryRequest !== controller || ![401, 403].includes(response.status)) return;
        if (!doc.getElementById('phone-entry-choice')?.hasAttribute('data-explicit-choice')) return;
        clearSession();
        showRetryAdvice('Phone access was denied. Unsaved details cleared. Ask the owner for a fresh PIN to pair again.');
        if (doc.visibilityState === 'visible' && doc.hasFocus()) pin.focus();
      }
      async function postJson(path, payload) {
        if (controller.signal.aborted || !csrf) return;
        try {
          const response = await post(path, {
            'Content-Type': 'application/json', 'X-Caskhead-Csrf': csrf,
          }, JSON.stringify(payload), controller.signal);
          checkAccess(response);
          if (!controller.signal.aborted) return response;
        } catch (error) {
          if (!controller.signal.aborted) throw error;
        }
      }
      async function postPng(path, validate, file, signal = controller.signal) {
        const inactive = () => controller.signal.aborted || signal.aborted || !csrf;
        if (inactive()) return {status: 403};
        try {
          // Send only PNG bytes, not a multipart filename or metadata fields.
          const response = await post(path, {
            'Content-Type': 'image/png', 'X-Caskhead-Csrf': csrf,
          }, file, signal);
          checkAccess(response);
          if (inactive()) return {status: 403};
          if (response.status !== 200) return {status: response.status};
          const result = await response.json();
          if (!inactive() && validate(result)) return {status: 200, ...result};
        } catch {
          // A lost response or invalid JSON is not a valid empty result.
        }
        return {status: inactive() ? 403 : 502};
      }
      unmount = mountPhoneEntry(
        async draft => (await postJson(draft.thumbnail_png ? '/bottles/label' : '/bottles', draft))?.status ?? 403,
        async barcode => {
          try {
            const response = await postJson('/scan/choices', barcode);
            if (!response || controller.signal.aborted) return {status: 403};
            if (response.status !== 200) return {status: response.status};
            const result = await response.json();
            if (!controller.signal.aborted && isLookup(result)) {
              return {status: 200, text: result.gtin14, choices: result.choices};
            }
          } catch {
            // Network and parse failures are unavailable, not an empty lookup.
          }
          return {status: controller.signal.aborted ? 403 : 502};
        },
        async ({draft, confirm, release, revision, format, digits, package_ml, purchase_date, location, cost_minor, currency}) => {
          const response = await postJson('/bottles/mapped', {
            draft, confirm, release, revision, format, digits, package_ml, purchase_date, location, cost_minor, currency,
          });
          return response?.status ?? 403;
        },
        (file, signal) => postPng('/scan/png', isPngScan, file, signal),
        // Read-only suggestions for review; this callback never applies them or saves a draft.
        labelEnabled ? (file, signal) => postPng('/ocr', isLabelRead, file, signal) : undefined,
      );
    }

    function isPin(digits) {
      return digits.length === 8 && /^[0-9]{8}$/.test(digits);
    }

    function setPaired(paired) {
      form.hidden = paired;
      if (heading) heading.textContent = paired ? 'Phone paired' : unpairedHeading;
      if (hintElement) hintElement.hidden = paired;
    }

    function clearPinError() {
      if (!pin.hasAttribute('aria-invalid')) return;
      pin.removeAttribute('aria-invalid');
      pin.setAttribute('aria-describedby', hint);
      status.textContent = '';
    }

    function clearRetryAdvice() {
      if (!retryAdvice) return;
      retryAdvice = false;
      pin.setAttribute('aria-describedby', hint);
      status.textContent = '';
    }

    function showRetryAdvice(message) {
      status.textContent = message;
      pin.setAttribute('aria-describedby', `${hint} ${status.id}`);
      retryAdvice = true;
    }

    pin.addEventListener('input', () => {
      clearRetryAdvice();
      if (isPin(pin.value)) clearPinError();
    });

    form.addEventListener('submit', async (event) => {
      event.preventDefault();
      const digits = pin.value;
      pin.value = '';
      if (pending || csrf) return;
      clearRetryAdvice();
      if (!isPin(digits)) {
        pin.setAttribute('aria-invalid', 'true');
        pin.setAttribute('aria-describedby', `${hint} ${status.id}`);
        status.textContent = 'Enter exactly eight digits (0 to 9).';
        pin.focus();
        return;
      }

      clearPinError();
      pin.readOnly = true;
      button.disabled = true;
      status.textContent = 'Pairing phone…';
      const request = new AbortController();
      pending = request;
      try {
        const response = await post('/pair/redeem', { 'Content-Type': 'text/plain' }, digits, request.signal);
        if (pending !== request) return;
        if (response.status === 401) {
          showRetryAdvice('Pairing was declined. Ask the owner for a fresh PIN.');
          return;
        }
        if (response.status === 200) {
          const secret = await response.text();
          if (pending !== request) return;
          if (secret.length === 64 && /^[0-9a-f]{64}$/.test(secret)) {
            csrf = secret;
            setPaired(true);
            if (typeof mountPhoneEntry === 'function') {
              status.textContent = 'Phone paired.';
              startEntry();
              if (heading) status.className = 'paired-announcement';
            } else {
              status.textContent = 'Phone paired. Bottle entry is not available on this page.';
              status.focus();
            }
            return;
          }
        }
        showRetryAdvice(unconfirmed);
      } catch {
        if (pending === request) {
          if (csrf) {
            status.textContent = 'Phone paired, but entry failed to load. Reload and use a fresh PIN.';
            status.focus();
          } else {
            showRetryAdvice(unconfirmed);
          }
        }
      } finally {
        if (pending === request) {
          pending = undefined;
          if (!csrf) {
            pin.readOnly = false;
            button.disabled = false;
            if (doc.visibilityState === 'visible' && doc.hasFocus()) pin.focus();
          }
        }
      }
    });

    function clearSession() {
      const needsFreshPin = pending || csrf;
      pending?.abort();
      pending = undefined;
      csrf = undefined;
      entryRequest?.abort();
      entryRequest = undefined;
      unmount?.();
      unmount = undefined;
      pin.value = '';
      clearPinError();
      clearRetryAdvice();
      pin.readOnly = false;
      button.disabled = false;
      setPaired(false);
      status.className = '';
      status.textContent = needsFreshPin ? 'Ask the owner for a fresh PIN to pair this page again.' : '';
    }
    view.addEventListener('pagehide', clearSession);

    // The form is inert until its submit handler has been installed.
    template.replaceWith(form);
    status.textContent = '';
  }

  mountPairing(document, window);
})();
