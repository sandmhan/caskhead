(() => {
  'use strict';

  function mountPairing(doc, view) {
    const template = doc.getElementById('pairing-template');
    const form = template.content.querySelector('form');
    const pin = form.querySelector('#pairing-pin');
    const button = form.querySelector('button');
    const status = doc.getElementById('pairing-status');
    const hint = pin.getAttribute('aria-describedby');
    const unconfirmed = 'Pairing could not be confirmed. Check your connection and ask the owner for a fresh PIN.';
    let pending;
    let csrf;
    let unmount;
    let entryRequest;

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
      const controller = new AbortController();
      entryRequest = controller;
      function postJson(path, payload) {
        if (controller.signal.aborted || !csrf) return;
        return post(path, {
          'Content-Type': 'application/json', 'X-Caskhead-Csrf': csrf,
        }, JSON.stringify(payload), controller.signal);
      }
      unmount = mountPhoneEntry(
        async draft => (await postJson('/bottles', draft))?.status ?? 403,
        async barcode => {
          const response = await postJson('/scan', barcode);
          if (!response || controller.signal.aborted) return {status: 403};
          if (response.status !== 200) return {status: response.status};
          const text = await response.text();
          return controller.signal.aborted ? {status: 403} : {status: 200, text};
        },
      );
    }

    function isPin(digits) {
      return digits.length === 8 && /^[0-9]{8}$/.test(digits);
    }

    function clearPinError() {
      if (!pin.hasAttribute('aria-invalid')) return;
      pin.removeAttribute('aria-invalid');
      pin.setAttribute('aria-describedby', hint);
      status.textContent = '';
    }

    pin.addEventListener('input', () => {
      if (isPin(pin.value)) clearPinError();
    });

    form.addEventListener('submit', async (event) => {
      event.preventDefault();
      const digits = pin.value;
      pin.value = '';
      if (pending || csrf) return;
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
          status.textContent = 'Pairing was declined. Ask the owner for a fresh PIN.';
          return;
        }
        if (response.status === 200) {
          const secret = await response.text();
          if (pending !== request) return;
          if (secret.length === 64 && /^[0-9a-f]{64}$/.test(secret)) {
            csrf = secret;
            form.hidden = true;
            if (typeof mountPhoneEntry === 'function') {
              status.textContent = 'Phone paired.';
              startEntry();
            } else {
              status.textContent = 'Phone paired. Bottle entry is not available on this page.';
              status.focus();
            }
            return;
          }
        }
        status.textContent = unconfirmed;
      } catch {
        if (pending === request) {
          status.textContent = csrf ? 'Phone paired, but entry failed to load. Reload and use a fresh PIN.' : unconfirmed;
          if (csrf) status.focus();
        }
      } finally {
        if (pending === request) {
          pending = undefined;
          if (!csrf) {
            pin.readOnly = false;
            button.disabled = false;
            pin.focus();
          }
        }
      }
    });

    view.addEventListener('pagehide', () => {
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
      pin.readOnly = false;
      button.disabled = false;
      form.hidden = false;
      status.textContent = needsFreshPin ? 'Ask the owner for a fresh PIN to pair this page again.' : '';
    });

    // The form is inert until its submit handler has been installed.
    template.replaceWith(form);
    status.textContent = '';
  }

  mountPairing(document, window);
})();
