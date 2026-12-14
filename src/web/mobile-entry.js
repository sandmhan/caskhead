// The phone page calls this after pairing. Its callbacks own transport and
// credentials. Call cleanup before mounting again; it does not undo a write.
function mountPhoneEntry(save, checkBarcode) {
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
  const encoder = new TextEncoder();
  const listeners = new AbortController();
  const {signal} = listeners;
  const barcode = get('barcode');
  const leaveBarcodeCheck = bindBarcodeCheck(get, checkBarcode, signal);
  let invalidField;
  let draft;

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

  function draftId() {
    // getRandomValues works on trusted-LAN HTTP even without a secure context.
    const bytes = new Uint8Array(32);
    crypto.getRandomValues(bytes);
    for (const offset of [0, 16]) {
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

    for (const input of inputs) {
      const error = validationError(input);
      if (error) return invalid(input, error);
    }
    let id;
    try {
      id = draftId();
    } catch {
      result.textContent = 'Could not prepare the bottle for saving. Nothing was sent.';
      result.focus();
      return;
    }
    draft = {
      draft: id,
      confirm: true,
      name: name.value,
      brand: brand.value,
      capacity_ml: Number(capacity.value),
      location: location.value,
    };
    get('name-value').textContent = draft.name;
    get('brand-value').textContent = draft.brand || 'Not specified';
    get('capacity-value').textContent = `${draft.capacity_ml} mL`;
    get('location-value').textContent = draft.location || 'Not specified';
    leaveBarcodeCheck();
    fields.disabled = fields.hidden = barcode.hidden = true;
    review.hidden = false;
    get('review-title').focus();
  }, {signal});

  edit.addEventListener('click', () => {
    if (edit.disabled || review.hidden) return;
    showFields();
    name.focus();
  }, {signal});

  submit.addEventListener('click', async () => {
    if (submit.disabled || review.hidden || !draft) return;
    const confirmed = draft;
    draft = undefined;
    edit.disabled = submit.disabled = true;
    result.textContent = 'Saving…';
    result.focus();
    if (signal.aborted) return;
    let status;
    try {
      status = await save(confirmed);
    } catch {
      // A lost response does not tell us whether the write happened.
    }
    if (signal.aborted) return;
    if (status === 201) {
      form.reset();
      // These optional controls are outside the bottle form.
      get('barcode-format').value = '';
      get('barcode-digits').value = '';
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

function bindBarcodeCheck(get, check, signal) {
  const panel = get('barcode');
  const format = get('barcode-format');
  const digits = get('barcode-digits');
  const hint = get('barcode-hint').id;
  const error = get('barcode-error').id;
  const link = get('barcode-error-link');
  const result = get('barcode-result');
  const lengths = new Map([['UPC_A', 12], ['UPC_E', 8], ['EAN_8', 8], ['EAN_13', 13]]);
  let pending;
  let invalidField;

  function digitError() {
    const length = lengths.get(format.value);
    if (digits.value.length === length && !/[^0-9]/.test(digits.value)) return '';
    return `Enter exactly ${length} digits (0 to 9).`;
  }

  function clearError() {
    if (!invalidField) return;
    invalidField.removeAttribute('aria-invalid');
    invalidField.setAttribute('aria-describedby', hint);
    invalidField = undefined;
    link.removeAttribute('href');
    link.textContent = '';
  }

  function showError(input, message) {
    invalidField = input;
    input.setAttribute('aria-invalid', 'true');
    input.setAttribute('aria-describedby', `${hint} ${error}`);
    link.setAttribute('href', `#${input.id}`);
    link.textContent = message;
  }

  function clearResult() {
    pending = undefined;
    result.textContent = '';
  }

  function edited() {
    clearResult();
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

  format.addEventListener('change', edited, {signal});
  digits.addEventListener('input', edited, {signal});
  link.addEventListener('click', event => {
    event.preventDefault();
    invalidField?.focus();
  }, {signal});

  get('barcode-check').addEventListener('click', async () => {
    if (panel.hidden || pending) return;
    clearError();
    clearResult();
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
    if (format.value !== payload.format || digits.value !== payload.digits) return;
    const {status, text} = response ?? {};
    if (status === 200 && typeof text === 'string' && text.length === 14 && /^[0-9]{14}$/.test(text)) {
      result.textContent = `GTIN-14: ${text}`;
    } else if (status === 422) {
      showError(digits, 'Invalid barcode. Check the format and digits.');
    } else if (status === 403) {
      result.textContent = 'Phone access was denied. Reload and ask the owner for a fresh PIN to pair again.';
    } else {
      result.textContent = 'Barcode check could not be confirmed. You can still enter the bottle manually.';
    }
  }, {signal});

  return () => {
    clearResult();
    clearError();
  };
}
