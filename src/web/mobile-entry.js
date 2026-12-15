// The phone page calls this after pairing. Its callbacks own transport and
// credentials. Call cleanup before mounting again; it does not undo a write.
function mountPhoneEntry(save, checkBarcode, saveMapped, scanPng) {
  if (document.getElementById('phone-entry')) throw new Error('Phone entry is already mounted');
  const template = document.getElementById('mobile-entry');
  const entry = template.content.cloneNode(true).firstElementChild;
  const get = id => entry.querySelector(`#phone-entry-${id}`);
  const form = get('form');
  const fields = get('fields');
  const errorLink = get('error-link');
  const result = get('result');
  const review = get('review');
  const edit = get('edit');
  const submit = get('save');
  const inputs = ['name', 'brand', 'capacity', 'location'].map(get);
  const [name, brand, capacity, location] = inputs;
  const releaseFields = [name, brand, capacity];
  const encoder = new TextEncoder();
  const listeners = new AbortController();
  const {signal} = listeners;
  const barcode = get('barcode');
  const legend = get('legend');
  const reviewTitle = get('review-title');
  const reviewedCode = get('reviewed-code');
  const manualLegend = legend.textContent;
  const manualTitle = reviewTitle.textContent;
  let invalidField;
  let draft;
  let matched;
  let manual;
  const barcodeCheck = bindBarcodeCheck(get, checkBarcode, setMatch, scanPng, signal);

  function setMatch(selection) {
    if (selection) {
      // Location belongs to this bottle in either mode; only save the release fields.
      if (!matched) manual = releaseFields.map(input => input.value);
      matched = selection;
      const {choice} = selection;
      [name.value, brand.value, capacity.value] = [choice.name, choice.brand ?? '', String(choice.package_ml)];
      if (releaseFields.includes(invalidField)) clearError();
    } else if (matched) {
      [name.value, brand.value, capacity.value] = manual;
      matched = manual = undefined;
    }
    for (const input of releaseFields) input.readOnly = Boolean(matched);
    legend.textContent = matched ? 'Existing release and sealed bottle' : manualLegend;
  }

  function clearError() {
    if (!invalidField) return;
    invalidField.removeAttribute('aria-invalid');
    invalidField.removeAttribute('aria-describedby');
    invalidField = undefined;
    errorLink.removeAttribute('href');
    errorLink.textContent = '';
  }

  function invalid(input, message) {
    invalidField = input;
    input.setAttribute('aria-invalid', 'true');
    input.setAttribute('aria-describedby', 'phone-entry-error');
    errorLink.setAttribute('href', `#${input.id}`);
    errorLink.textContent = message;
    input.focus();
  }

  function validText(value) {
    return value.length <= 512 && !/^\p{White_Space}*$/u.test(value)
      && !/[\0\r\n\p{Surrogate}]/u.test(value) && encoder.encode(value).length <= 512;
  }

  function validationError(input) {
    const {value} = input;
    if (input === name && !validText(value)) {
      return 'Release name: enter a name of up to 512 UTF-8 bytes, not just spaces.';
    }
    if (input === brand && value !== '' && !validText(value)) {
      return 'Brand: enter up to 512 UTF-8 bytes, not just spaces, or leave blank.';
    }
    if (input === capacity && (!/^[1-9][0-9]{0,9}$/.test(value) || Number(value) > 4294967295)) {
      return 'Capacity: enter whole mL from 1 to 4294967295 without leading zeros.';
    }
    if (input === location && value !== '' && !validText(value)) {
      return 'Location: enter up to 512 UTF-8 bytes, not just spaces, or leave blank.';
    }
  }

  function draftId(uuidCount) {
    // getRandomValues works on trusted-LAN HTTP even without a secure context.
    const bytes = new Uint8Array(uuidCount * 16);
    crypto.getRandomValues(bytes);
    for (let offset = 0; offset < bytes.length; offset += 16) {
      bytes[offset + 6] = (bytes[offset + 6] & 0x0f) | 0x40;
      bytes[offset + 8] = (bytes[offset + 8] & 0x3f) | 0x80;
    }
    return Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('');
  }

  function showFields() {
    draft = undefined;
    review.hidden = true;
    fields.disabled = fields.hidden = barcode.hidden = false;
    edit.disabled = submit.disabled = false;
    reviewTitle.textContent = manualTitle;
    reviewedCode.hidden = true;
    reviewedCode.textContent = '';
    for (const id of ['name', 'brand', 'capacity', 'location']) get(`${id}-value`).textContent = '';
  }

  form.addEventListener('input', event => {
    if (invalidField && event.target === invalidField && !validationError(invalidField)) clearError();
  }, {signal});

  errorLink.addEventListener('click', event => {
    event.preventDefault();
    invalidField?.focus();
  }, {signal});

  form.addEventListener('submit', event => {
    event.preventDefault();
    if (fields.disabled) return;
    clearError();
    result.textContent = '';
    if (!barcodeCheck.canReview()) return;

    for (const input of matched ? [location] : inputs) {
      const error = validationError(input);
      if (error) return invalid(input, error);
    }
    let id;
    try {
      id = draftId(matched ? 1 : 2);
    } catch {
      result.textContent = 'Could not prepare the bottle for saving. Nothing was sent.';
      result.focus();
      return;
    }
    const details = {draft: id, confirm: true, location: location.value};
    let bottle;
    if (matched) {
      const {choice, format, digits, text} = matched;
      const {release, revision, package_ml} = choice;
      draft = {send: saveMapped, payload: {...details, release, revision, format, digits, package_ml}};
      bottle = {name: choice.name, brand: choice.brand, capacity_ml: package_ml};
      reviewTitle.textContent = 'Confirm sealed bottle for an existing release';
      reviewedCode.textContent = `Barcode: ${format.replace('_', '-')} ${digits} (GTIN-14: ${text}). Release ID: ${release}`;
      reviewedCode.hidden = false;
    } else {
      bottle = {name: name.value, brand: brand.value, capacity_ml: Number(capacity.value)};
      draft = {send: save, payload: {...details, ...bottle}};
    }
    get('name-value').textContent = bottle.name;
    get('brand-value').textContent = bottle.brand || 'Not specified';
    get('capacity-value').textContent = `${bottle.capacity_ml} mL`;
    get('location-value').textContent = details.location || 'Not specified';
    barcodeCheck.pause();
    fields.disabled = fields.hidden = barcode.hidden = true;
    review.hidden = false;
    reviewTitle.focus();
  }, {signal});

  edit.addEventListener('click', () => {
    if (edit.disabled || review.hidden) return;
    showFields();
    (matched ? location : name).focus();
  }, {signal});

  submit.addEventListener('click', async () => {
    if (submit.disabled || review.hidden || !draft) return;
    const {send, payload} = draft;
    draft = undefined;
    edit.disabled = submit.disabled = true;
    result.textContent = 'Saving…';
    result.focus();
    if (signal.aborted) return;
    let status;
    try {
      status = await send(payload);
    } catch {
      // A lost response does not tell us whether the write happened.
    }
    if (signal.aborted) return;
    if (status === 201) {
      barcodeCheck.reset();
      form.reset();
      showFields();
      result.textContent = 'Bottle saved. You can add another bottle.';
    } else if (status === 403) {
      result.textContent = 'Phone access was denied. Pair again before adding a bottle.';
    } else if (status === 409) {
      result.textContent = 'This draft conflicts with the collection. Check the desktop before adding this bottle again.';
    } else {
      result.textContent = 'Save not confirmed. Check the desktop collection before adding this bottle again.';
    }
  }, {signal});

  template.after(entry);
  get('title').focus();
  return () => {
    listeners.abort();
    draft = undefined;
    entry.remove();
  };
}

function bindBarcodeCheck(get, check, setMatch, scanPng, signal) {
  const panel = get('barcode');
  const format = get('barcode-format');
  const digits = get('barcode-digits');
  const photo = get('camera-file');
  const cameraResult = get('camera-result');
  const hint = get('barcode-hint').id;
  const error = get('barcode-error').id;
  const link = get('barcode-error-link');
  const result = get('barcode-result');
  const matches = get('matches');
  const select = get('choice');
  const lengths = new Map([['UPC_A', 12], ['UPC_E', 8], ['EAN_8', 8], ['EAN_13', 13]]);
  select.setAttribute('aria-describedby', result.id);
  let pending;
  let lookup;
  let invalidField;
  let scan;

  function cancelScan() {
    scan?.abort();
    scan = undefined;
    cameraResult.textContent = '';
  }

  function clearPhoto() {
    cancelScan();
    photo.value = '';
  }

  function description(input) {
    return input === select ? result.id : hint;
  }

  function digitError() {
    const length = lengths.get(format.value);
    if (digits.value.length === length && !/[^0-9]/.test(digits.value)) return '';
    return `Enter exactly ${length} digits (0 to 9).`;
  }

  function clearError() {
    if (!invalidField) return;
    invalidField.removeAttribute('aria-invalid');
    invalidField.setAttribute('aria-describedby', description(invalidField));
    invalidField = undefined;
    link.removeAttribute('href');
    link.textContent = '';
  }

  function showError(input, message) {
    invalidField = input;
    input.setAttribute('aria-invalid', 'true');
    input.setAttribute('aria-describedby', `${description(input)} ${error}`);
    link.setAttribute('href', `#${input.id}`);
    link.textContent = message;
  }

  function clearResult() {
    pending = undefined;
    result.textContent = '';
  }

  function discardLookup() {
    if (invalidField === select) clearError();
    lookup = undefined;
    matches.hidden = true;
    select.replaceChildren();
    setMatch(undefined);
  }

  function edited() {
    cancelScan();
    clearResult();
    discardLookup();
    if (invalidField === format && !lengths.has(format.value)) return;
    if (invalidField === digits && lengths.has(format.value)) {
      const message = digitError();
      if (message) {
        if (link.textContent !== message) link.textContent = message;
        return;
      }
    }
    clearError();
  }

  function validChoice(choice) {
    if (!choice) return false;
    const {release, revision, name, brand, package_ml} = choice;
    return typeof release === 'string' && release.length === 32 && !/[^0-9a-f]/.test(release)
      && typeof revision === 'string' && /^[1-9]/.test(revision) && !/[^0-9]/.test(revision)
      && (revision.length < 19 || (revision.length === 19 && revision <= '9223372036854775807'))
      && typeof name === 'string' && (brand === null || typeof brand === 'string')
      && Number.isInteger(package_ml) && package_ml > 0 && package_ml <= 4294967295;
  }

  function sameCode(code) {
    return code.format === format.value && code.digits === digits.value;
  }

  function updateSelection() {
    // Index 0 is the manual option; -1 means no decision yet.
    const choice = lookup?.choices[select.selectedIndex - 1];
    const selection = choice && {...lookup.payload, text: lookup.text, choice};
    setMatch(selection);
  }

  function showMatches(payload, text, choices) {
    lookup = {payload, text, choices};
    const key = `GTIN-14: ${text}.`;
    if (!choices.length) {
      result.textContent = `${key} No local match. You can enter the bottle manually.`;
      return;
    }
    const option = (value, label) => {
      const node = document.createElement('option');
      node.value = value;
      node.textContent = label;
      return node;
    };
    select.replaceChildren(option('', 'Enter manually (new release)'), ...choices.map((choice, index) => {
      const {name, brand, package_ml, release} = choice;
      // A narrow picker may truncate the label. Keep its position and size first,
      // then show the same stable ID as the desktop barcode confirmation.
      return option(String(index), `${index + 1}. ${package_ml} mL — ${name}${brand ? ` — ${brand}` : ''} — ID: ${release}`);
    }));
    select.selectedIndex = choices.length === 1 ? 1 : -1;
    matches.hidden = false;
    updateSelection();
    result.textContent = choices.length === 1
      ? `${key} One local match. Use it or enter the bottle manually.`
      : `${key} Multiple local matches. Choose a release and size, or enter manually.`;
  }

  format.addEventListener('change', edited, {signal});
  digits.addEventListener('input', edited, {signal});
  select.addEventListener('change', () => {
    if (panel.hidden || matches.hidden) return;
    if (invalidField === select && select.selectedIndex >= 0) clearError();
    updateSelection();
  }, {signal});
  link.addEventListener('click', event => {
    event.preventDefault();
    invalidField?.focus();
  }, {signal});

  photo.addEventListener('change', cancelScan, {signal});
  signal.addEventListener('abort', clearPhoto, {once: true});
  get('camera-button').addEventListener('click', async () => {
    if (panel.hidden || scan || signal.aborted) return;
    const file = photo.files?.[0];
    if (!file) {
      cameraResult.textContent = 'Choose a JPEG photo first, or type the barcode below.';
      return;
    }
    photo.value = '';
    clearError();
    clearResult();
    discardLookup();
    const request = new AbortController();
    scan = request;
    cameraResult.textContent = 'Preparing JPEG on this phone…';
    const fallback = 'You can type the barcode or enter the bottle manually.';
    let failure = `Could not prepare this JPEG. Choose a supported JPEG up to 10 MiB and 20 MP. ${fallback}`;
    try {
      const png = await phoneJpegPng(file);
      // Browser decode cannot be recalled; do not upload its stale result.
      if (request.signal.aborted) return;
      failure = `Could not scan this photo. ${fallback}`;
      cameraResult.textContent = 'Scanning barcode…';
      const {status, code} = (await scanPng(png, request.signal)) ?? {};
      if (request.signal.aborted) return;
      if (status === 200 && code && Object.keys(code).length === 3
          && typeof code.digits === 'string' && code.digits.length === lengths.get(code.format)
          && !/[^0-9]/.test(code.digits) && typeof code.gtin14 === 'string'
          && code.gtin14.length === 14 && !/[^0-9]/.test(code.gtin14)) {
        format.value = code.format;
        digits.value = code.digits;
        cameraResult.textContent = 'Barcode read. Verify the format and digits, then choose Check barcode.';
      } else if (status === 204) {
        cameraResult.textContent = `No readable barcode found. ${fallback}`;
      } else if (status === 403) {
        cameraResult.textContent = 'Phone access was denied. Reload and ask the owner for a fresh PIN to pair again.';
      } else if (status === 429) {
        cameraResult.textContent = `Image processing is busy. ${fallback}`;
      } else {
        cameraResult.textContent = failure;
      }
    } catch {
      if (!request.signal.aborted) cameraResult.textContent = failure;
    } finally {
      if (scan === request) scan = undefined;
    }
  }, {signal});

  get('barcode-check').addEventListener('click', async () => {
    if (panel.hidden || pending) return;
    cancelScan();
    clearError();
    clearResult();
    discardLookup();
    if (!lengths.has(format.value)) {
      showError(format, 'Choose the barcode format.');
      format.focus();
      return;
    }
    const message = digitError();
    if (message) {
      showError(digits, message);
      digits.focus();
      return;
    }

    const payload = {format: format.value, digits: digits.value};
    pending = payload;
    result.textContent = 'Checking barcode…';
    let response;
    try {
      response = await check(payload);
    } catch {
      // No retry; manual entry and a new explicit check remain available.
    }
    // An earlier check must not replace feedback after an edit or exit.
    if (signal.aborted || pending !== payload) return;
    clearResult();
    if (!sameCode(payload)) return;
    const {status, text, choices} = response ?? {};
    if (status === 200 && typeof text === 'string' && text.length === 14 && /^[0-9]{14}$/.test(text)
        && Array.isArray(choices) && choices.length <= 256 && choices.every(validChoice)) {
      showMatches(payload, text, choices);
    } else if (status === 422) {
      showError(digits, 'Invalid barcode. Check the format and digits.');
    } else if (status === 403) {
      result.textContent = 'Phone access was denied. Reload and ask the owner for a fresh PIN to pair again.';
    } else {
      result.textContent = 'Barcode check could not be confirmed. You can still enter the bottle manually.';
    }
  }, {signal});

  return {
    canReview() {
      if (lookup && !sameCode(lookup.payload)) edited();
      if (!matches.hidden && select.selectedIndex < 0) {
        showError(select, 'Choose a barcode match or select manual entry.');
        select.focus();
        return false;
      }
      if (!matches.hidden) updateSelection();
      return true;
    },
    pause() {
      clearPhoto();
      if (!lookup) clearResult();
      clearError();
    },
    reset() {
      clearResult();
      clearError();
      discardLookup();
      format.value = digits.value = '';
    },
  };
}
