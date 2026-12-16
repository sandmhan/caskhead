// The phone page calls this after pairing. Its callbacks own transport and credentials.
// Both save callbacks receive cost_minor and currency as strings, or neither for unknown prices.
// scanPng(fileOrBlob, signal) returns {status, format, digits, gtin14} on 200.
// Optional readLabel(file, signal) returns {status, text, names, age_years, abv,
// volume_ml} on 200. Each list holds {value, source}, with source the exact text
// excerpt, not an offset. Both callbacks return {status} on other outcomes.
// Call cleanup before mounting again; it does not undo a write.
function mountPhoneEntry(save, checkBarcode, saveMapped, scanPng, readLabel) {
  if (document.getElementById('phone-entry')) throw new Error('Phone entry is already mounted');
  const template = document.getElementById('mobile-entry');
  const entry = template.content.cloneNode(true).firstElementChild;
  const get = id => entry.querySelector(`#phone-entry-${id}`);
  const form = get('form');
  const fields = get('fields');
  const errorLink = get('error-link');
  const result = get('result');
  const jump = get('jump');
  const review = get('review');
  const edit = get('edit');
  const submit = get('save');
  const inputIds = ['name', 'brand', 'age', 'abv', 'capacity', 'purchased', 'location'];
  const inputs = inputIds.map(get);
  const amount = get('amount');
  const currency = get('currency');
  const currencyMismatch = priceCurrencyGuard(amount, currency);
  const priceValue = get('price-value');
  const isPriceField = input => input === amount || input === currency;
  const descriptions = new Map([...inputs, amount, currency].map(input => [input, input.getAttribute('aria-describedby')]));
  const [name, brand, age, abv, capacity, purchased, location] = inputs;
  const releaseFields = [name, brand, age, abv, capacity];
  const bottleFields = [purchased, location];
  const manualOnly = ['name-field', 'brand-field', 'age-field', 'abv-field', 'age-review', 'abv-review'].map(get);
  const matchedIdentity = get('matched-identity');
  const matchedName = get('matched-name');
  const matchedBrand = get('matched-brand');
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
  const barcodeCheck = bindBarcodeCheck(get, checkBarcode, setMatch, signal, scanPng, () => labelCheck?.clear());
  const labelCheck = typeof readLabel === 'function'
    ? bindLabelRead(get, readLabel, signal, validText, encoder, applySuggestion) : undefined;
  labelCheck?.show(true);

  function setMatch(selection, awaitingChoice) {
    // A late lookup can hide the focused field or push it below a long catalog name.
    // Apply the result in the background too, but only repair focus in the active document.
    const foreground = document.hasFocus();
    const active = foreground && selection && !matched ? document.activeElement : null;
    if (selection) {
      // The purchase date, price and location belong to the bottle in either mode.
      if (!matched) manual = releaseFields.map(input => input.value);
      matched = selection;
      const {choice} = selection;
      [name.value, brand.value, capacity.value] = [choice.name, choice.brand ?? '', String(choice.package_ml)];
      age.value = abv.value = '';
      if (releaseFields.includes(invalidField)) clearError();
    } else if (matched) {
      releaseFields.forEach((input, index) => { input.value = manual[index]; });
      matched = manual = undefined;
    }
    for (const input of releaseFields) input.readOnly = Boolean(matched);
    for (const wrapper of manualOnly) wrapper.hidden = Boolean(matched);
    // Single-line inputs strip line feeds, so show the original catalog text directly.
    matchedName.textContent = matched?.choice.name ?? '';
    matchedBrand.textContent = matched ? matched.choice.brand ?? 'Not specified' : '';
    matchedIdentity.hidden = !matched;
    legend.textContent = matched ? 'Existing release and sealed bottle' : manualLegend;
    labelCheck?.show(!fields.disabled && !matched && !awaitingChoice, foreground ? get('choice') : undefined);
    labelCheck?.clear();
    if ([name, brand, age, abv].includes(active)) get('choice').focus();
    else if ([capacity, purchased, amount, currency, location].includes(active)) {
      active.scrollIntoView({block: 'nearest'});
    }
  }

  function clearError() {
    if (!invalidField) return;
    invalidField.removeAttribute('aria-invalid');
    const description = descriptions.get(invalidField);
    if (description) invalidField.setAttribute('aria-describedby', description);
    else invalidField.removeAttribute('aria-describedby');
    invalidField = undefined;
    errorLink.removeAttribute('href');
    errorLink.textContent = '';
  }

  function invalid(input, message, focus = true) {
    if (invalidField !== input) {
      clearError();
      invalidField = input;
      const description = descriptions.get(input);
      input.setAttribute('aria-invalid', 'true');
      input.setAttribute('aria-describedby', description ? `${description} phone-entry-error` : 'phone-entry-error');
      errorLink.setAttribute('href', `#${input.id}`);
    }
    if (errorLink.textContent !== message) errorLink.textContent = message;
    if (focus) input.focus();
  }

  function validText(value) {
    return value.length <= 512 && !/^\p{White_Space}*$/u.test(value)
      && !/[\0\r\n\p{Surrogate}]/u.test(value) && encoder.encode(value).length <= 512;
  }

  function wholeYears(value) {
    if (!/^[0-9]+$/.test(value)) return;
    const years = Number(value);
    if (years <= 65535) return years;
  }

  function basisPoints(value) {
    const parts = /^([0-9]+)(?:\.([0-9]{1,2}))?$/.exec(value);
    if (!parts) return;
    // Join decimal digits into an integer instead of multiplying a floating-point percent.
    const points = Number(parts[1] + (parts[2] ?? '').padEnd(2, '0'));
    if (points <= 10000) return points;
  }

  function validPurchaseDate(value) {
    if (value.length !== 10 || !/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(value) || value.startsWith('0000')) return false;
    // As on desktop, round-trip an ISO date to reject normalized days like February 30.
    const date = new Date(value);
    return Number.isFinite(date.getTime()) && date.toISOString().slice(0, 10) === value;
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
    if (input === purchased && value !== '' && !validPurchaseDate(value)) {
      return 'Purchase date: enter a real date as YYYY-MM-DD or leave it blank.';
    }
    if (input === location && value !== '' && !validText(value)) {
      return 'Location: enter up to 512 UTF-8 bytes, not just spaces, or leave blank.';
    }
    if (input === age && value !== '' && wholeYears(value) === undefined) {
      return 'Age: enter whole years from 0 to 65535, or leave blank.';
    }
    if (input === abv && value !== '' && basisPoints(value) === undefined) {
      return 'ABV: enter 0 to 100 with up to two decimal places (e.g. 46.25), or leave blank.';
    }
  }

  function priceError() {
    const mismatch = currencyMismatch();
    if (mismatch) return [currency, 'Clear the amount or restore the original currency before changing currency.'];
    const value = amount.value;
    if (!priceAmountValid(value, currency.value)) {
      return [amount, 'Enter USD dollars with up to two decimal places, or whole minor units for other currencies, without leading zeros and within the supported limit.'];
    }
    if (value !== '' && currency.value === '') return [currency, 'Choose a currency for this price.'];
    if (value === '' && currency.value !== '') return [amount, 'Enter a price or choose Unknown for currency.'];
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
    jump.hidden = false;
    fields.disabled = fields.hidden = barcode.hidden = false;
    edit.disabled = submit.disabled = false;
    reviewTitle.textContent = manualTitle;
    reviewedCode.hidden = true;
    reviewedCode.textContent = '';
    for (const id of inputIds) get(`${id}-value`).textContent = '';
    priceValue.textContent = '';
    labelCheck?.show(!matched);
  }

  function draftEdited(input) {
    barcodeCheck.cancelScan();
    labelCheck?.cancelRead();
    if (isPriceField(input)) {
      // Observe every edit, even before validation, to bind an entered amount to its currency.
      const problem = priceError();
      if (isPriceField(invalidField)) {
        if (problem) invalid(...problem, false);
        else clearError();
      }
    } else if (invalidField && input === invalidField && !validationError(invalidField)) {
      clearError();
    }
  }

  function applySuggestion(field, value) {
    const input = {names: name, volume_ml: capacity, age_years: age, abv}[field];
    input.value = field === 'abv' ? (value / 100).toFixed(2) : String(value);
    draftEdited(input);
    input.focus();
  }

  jump.addEventListener('click', () => {
    if (jump.hidden) return;
    const target = barcodeCheck.requiredChoice() ?? (matched ? purchased : name);
    target.focus({preventScroll: true});
    target.scrollIntoView({block: 'nearest'});
  }, {signal});

  form.addEventListener('input', event => draftEdited(event.target), {signal});
  form.addEventListener('change', event => {
    if (isPriceField(event.target)) draftEdited(event.target);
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

    for (const input of matched ? bottleFields : inputs) {
      const error = validationError(input);
      if (error) return invalid(input, error);
    }
    const priceProblem = priceError();
    if (priceProblem) return invalid(...priceProblem);
    let id;
    try {
      id = draftId(matched ? 1 : 2);
    } catch {
      result.textContent = 'Could not prepare the bottle for saving. Nothing was sent.';
      result.focus();
      return;
    }
    const details = {draft: id, confirm: true, location: location.value};
    if (purchased.value !== '') details.purchase_date = purchased.value;
    if (amount.value !== '') {
      details.cost_minor = priceMinor(amount.value, currency.value);
      details.currency = currency.value;
    }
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
      const years = wholeYears(age.value);
      const points = basisPoints(abv.value);
      if (years !== undefined) bottle.age_years = years;
      if (points !== undefined) bottle.abv_bp = points;
      get('age-value').textContent = years === undefined ? 'Not specified' : `${years} ${years === 1 ? 'year' : 'years'}`;
      get('abv-value').textContent = points === undefined ? 'Not specified' : `${abv.value}%`;
      draft = {send: save, payload: {...details, ...bottle}};
    }
    get('name-value').textContent = bottle.name;
    get('brand-value').textContent = bottle.brand || 'Not specified';
    get('capacity-value').textContent = `${bottle.capacity_ml} mL`;
    get('purchased-value').textContent = details.purchase_date ?? 'Not specified';
    get('location-value').textContent = details.location || 'Not specified';
    priceValue.textContent = details.cost_minor === undefined
      ? 'Unknown' : priceLabel(details.cost_minor, details.currency);
    barcodeCheck.pause();
    labelCheck?.clear();
    labelCheck?.show(false);
    jump.hidden = true;
    fields.disabled = fields.hidden = barcode.hidden = true;
    review.hidden = false;
    reviewTitle.focus({preventScroll: true});
    reviewTitle.scrollIntoView({block: 'nearest'});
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
      labelCheck?.reset();
      form.reset();
      currencyMismatch();
      showFields();
      result.textContent = 'Bottle saved. You can add another bottle.';
    } else if (status === 403) {
      result.textContent = 'Phone access was denied. Reload this page and ask the owner for a fresh PIN to pair again. Reloading discards unsaved details.';
    } else if (status === 409) {
      result.textContent = 'This draft conflicts with the collection. Check the desktop before adding this bottle again.';
    } else {
      result.textContent = 'Save not confirmed. Check the desktop collection before adding this bottle again.';
    }
    // The final text can wrap and a confirmed save reopens the form. Don't take focus back.
    if (document.activeElement === result && document.hasFocus() && document.visibilityState === 'visible') {
      result.scrollIntoView({block: 'nearest'});
    }
  }, {signal});

  template.after(entry);
  get('title').focus();
  return () => {
    listeners.abort();
    labelCheck?.reset();
    draft = undefined;
    entry.remove();
  };
}

async function hasPngSignature(file) {
  // File.type can follow the extension. This only checks the signature;
  // the server still validates the complete image.
  const signature = [137, 80, 78, 71, 13, 10, 26, 10];
  try {
    const header = new Uint8Array(await file.slice(0, signature.length).arrayBuffer());
    return signature.every((byte, i) => header[i] === byte);
  } catch {
    return false;
  }
}

function bindLabelRead(get, readLabel, signal, validText, encoder, apply) {
  const panel = get('label-panel');
  const input = get('label-file');
  const button = get('label-read');
  const status = get('label-status');
  const results = get('label-results');
  const text = get('label-text');
  const options = get('label-options');
  const maxTextBytes = 16 * 1024;
  const maxImageBytes = 10 * 1024 * 1024;
  const inRange = (value, min, max) => Number.isInteger(value) && value >= min && value <= max;
  const groups = [
    ['names', validText, 'Name', String],
    ['volume_ml', value => inRange(value, 1, 4294967295), 'Capacity', value => `${value} mL`],
    ['age_years', value => inRange(value, 0, 65535), 'Age', value => `${value} ${value === 1 ? 'year' : 'years'}`],
    ['abv', value => inRange(value, 0, 10000), 'ABV', value => `${(value / 100).toFixed(2)}%`],
  ];
  const readErrors = new Map([
    [204, 'No readable label text was found.'],
    [401, 'Phone access was denied. Reload and ask the owner for a fresh PIN to pair again.'],
    [403, 'Phone access was denied. Reload and ask the owner for a fresh PIN to pair again.'],
    [404, 'Label reading is not available on this server.'],
    [408, 'Label reading timed out. Try a smaller PNG.'],
    [413, 'Image limits exceeded. Choose a smaller PNG.'],
    [415, 'Choose a PNG image.'],
    [422, 'Invalid or unsupported image. Choose a non-interlaced still PNG.'],
    [429, 'The label reader is busy. Try again shortly.'],
    [503, 'Label reading is not available on this server.'],
  ]);
  let pending;
  let displayed;

  function cancelRead() {
    if (!pending) return;
    const {controller} = pending;
    pending = undefined;
    status.textContent = '';
    controller.abort();
  }

  function clear() {
    cancelRead();
    displayed = undefined;
    status.textContent = text.textContent = '';
    results.hidden = true;
    options.replaceChildren();
  }

  function feedback(message) {
    status.textContent = `${message} You can enter the bottle manually.`;
  }

  function current(request) {
    if (signal.aborted || pending !== request) return false;
    if (!panel.hidden && input.files[0] === request.file) return true;
    clear();
    return false;
  }

  function validResponse(response) {
    const value = response.text;
    return typeof value === 'string' && value.length <= maxTextBytes && encoder.encode(value).length <= maxTextBytes
      && groups.every(([key, valid]) => Array.isArray(response[key]) && response[key].length <= value.length
        && response[key].every(candidate => candidate && valid(candidate.value)
          && typeof candidate.source === 'string' && candidate.source.length > 0
          && candidate.source.length <= value.length));
  }

  input.addEventListener('change', clear, {signal});
  button.addEventListener('click', async () => {
    if (panel.hidden || pending) return;
    clear();
    const file = input.files[0];
    const jpeg = file?.type === 'image/jpeg';
    if ((!jpeg && file?.type !== 'image/png') || !inRange(file.size, 1, maxImageBytes)) {
      feedback('Choose a nonempty PNG or JPEG up to 10 MiB.');
      return;
    }
    const request = {controller: new AbortController(), file};
    pending = request;
    let upload;
    if (jpeg) {
      status.textContent = 'Preparing JPEG on this phone…';
      try {
        upload = await phoneJpegPng(file);
      } catch {
        // Never use the original JPEG as a fallback.
      }
      // Local conversion may finish after the read was cancelled.
      if (!current(request)) return;
      if (upload?.type !== 'image/png' || !(upload instanceof Blob) || !inRange(upload.size, 1, maxImageBytes)) {
        pending = undefined;
        feedback('Could not prepare this JPEG. Choose a supported JPEG up to 10 MiB and 20 MP, or choose a PNG.');
        return;
      }
    } else {
      status.textContent = 'Checking PNG on this phone…';
      const validSignature = await hasPngSignature(file);
      if (!current(request)) return;
      if (!validSignature) {
        pending = undefined;
        feedback('Could not verify the PNG signature. Choose a PNG or JPEG.');
        return;
      }
      upload = file;
    }
    status.textContent = 'Reading label…';
    let response;
    try {
      response = await readLabel(upload, request.controller.signal);
    } catch {
      // Keep the draft usable and never retry or display internal errors.
    }
    if (!current(request)) return;
    pending = undefined;
    if (response?.status !== 200 || !validResponse(response)) {
      feedback(readErrors.get(response?.status) ?? 'Label reading could not be confirmed.');
      return;
    }
    text.textContent = response.text;
    displayed = request;
    let hasSuggestions = false;
    for (const [key, , label, format] of groups) {
      for (const {value, source} of response[key]) {
        const row = document.createElement('li');
        const use = document.createElement('button');
        use.type = 'button';
        use.textContent = `Use ${label}: ${format(value)} — Source: ${source}`;
        use.addEventListener('click', () => {
          if (panel.hidden || displayed !== request || input.files[0] !== request.file) return;
          status.textContent = `${label} applied to the draft. Not saved yet.`;
          apply(key, value);
        });
        row.append(use);
        options.append(row);
        hasSuggestions = true;
      }
    }
    results.hidden = false;
    if (hasSuggestions) status.textContent = 'Check the label text and suggestions. Nothing is applied automatically.';
    else feedback('No suggestions were found.');
  }, {signal});

  return {
    cancelRead,
    clear,
    show(visible, fallbackFocus) {
      const moveFocus = !visible && !panel.hidden && fallbackFocus && panel.contains(document.activeElement);
      panel.hidden = !visible;
      if (moveFocus) fallbackFocus.focus();
    },
    reset() { clear(); input.value = ''; },
  };
}

function bindBarcodeCheck(get, check, setMatch, signal, scanPng, cancelLabel) {
  const panel = get('barcode');
  const format = get('barcode-format');
  const digits = get('barcode-digits');
  const hint = get('barcode-hint').id;
  const error = get('barcode-error').id;
  const link = get('barcode-error-link');
  const result = get('barcode-result');
  const matches = get('matches');
  const select = get('choice');
  const scanFile = scanPng && get('scan-file');
  const scanStatus = scanPng && get('scan-status');
  const cameraFile = scanPng && get('camera-file');
  const cameraStatus = scanPng && get('camera-result');
  const lengths = new Map([['UPC_A', 12], ['UPC_E', 8], ['EAN_8', 8], ['EAN_13', 13]]);
  select.setAttribute('aria-describedby', result.id);
  let pending;
  let lookup;
  let invalidField;

  function description(input) {
    return input === select ? result.id : hint;
  }

  function isDigits(value, length) {
    return typeof value === 'string' && value.length === length && !/[^0-9]/.test(value);
  }

  function digitError() {
    const length = lengths.get(format.value);
    return isDigits(digits.value, length) ? '' : `Enter exactly ${length} digits (0 to 9).`;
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

  function clearScan() {
    if (pending?.file) {
      pending.controller.abort();
      // Once decoded, this same request owns the lookup's progress message.
      // Before then, keep any result from a previous, completed lookup.
      if (pending.gtin14) clearResult();
      else pending = undefined;
    }
    if (scanStatus) scanStatus.textContent = '';
    if (cameraStatus) cameraStatus.textContent = '';
  }

  function cancelScan() {
    if (pending?.file) clearScan();
  }

  function discardLookup() {
    if (invalidField === select) clearError();
    lookup = undefined;
    matches.hidden = true;
    select.replaceChildren();
    setMatch(undefined);
  }

  function edited() {
    clearScan();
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

  function current(request) {
    if (signal.aborted || pending !== request) return false;
    if (sameCode(request.code) && (!request.file || request.input.files[0] === request.file)) return true;
    if (request.file) clearScan();
    else clearResult();
    return false;
  }

  function updateSelection() {
    // Index 0 is the manual option; -1 means no decision yet.
    const choice = lookup?.choices[select.selectedIndex - 1];
    const selection = choice && {...lookup.payload, text: lookup.text, choice};
    setMatch(selection, select.selectedIndex < 0);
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
    result.textContent = choices.length === 1
      ? `${key} One local match. Use it or enter the bottle manually.`
      : `${key} Multiple local matches. Choose a release and size, or enter manually.`;
    updateSelection();
  }

  format.addEventListener('change', edited, {signal});
  digits.addEventListener('input', edited, {signal});
  select.addEventListener('change', () => {
    if (panel.hidden || matches.hidden) return;
    cancelScan();
    if (invalidField === select && select.selectedIndex >= 0) clearError();
    updateSelection();
  }, {signal});
  link.addEventListener('click', event => {
    event.preventDefault();
    invalidField?.focus();
  }, {signal});

  async function lookupCode(request) {
    result.textContent = 'Checking barcode…';
    let response;
    try {
      response = await check(request.code);
    } catch {
      // No retry; manual entry and a new explicit check remain available.
    }
    if (!current(request)) return;
    clearResult();
    const {status, text, choices} = response ?? {};
    if (status === 200 && isDigits(text, 14) && (!request.file || text === request.gtin14)
        && Array.isArray(choices) && choices.length <= 256 && choices.every(validChoice)) {
      showMatches(request.code, text, choices);
    } else if (status === 422) {
      showError(digits, 'Invalid barcode. Check the format and digits.');
    } else if (status === 403) {
      result.textContent = 'Phone access was denied. Reload and ask the owner for a fresh PIN to pair again.';
    } else {
      result.textContent = 'Barcode check could not be confirmed. You can still enter the bottle manually.';
    }
  }

  get('barcode-check').addEventListener('click', () => {
    if (panel.hidden || (pending && !pending.file)) return;
    clearScan();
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
    pending = {code: {format: format.value, digits: digits.value}};
    lookupCode(pending);
  }, {signal});

  if (scanFile) {
    const maxBytes = 10 * 1024 * 1024;
    const fallback = 'Type the barcode or enter the bottle manually.';
    const scanErrors = new Map([
      [204, 'No readable UPC/EAN barcode was found.'],
      [401, 'Phone access was denied. Reload and ask the owner for a fresh PIN to pair again.'],
      [403, 'Phone access was denied. Reload and ask the owner for a fresh PIN to pair again.'],
      [404, 'PNG scanning is not available on this server.'],
      [408, 'The scan timed out. Try a smaller PNG.'],
      [413, 'Image limits exceeded. Choose a smaller PNG.'],
      [415, 'Choose a PNG image.'],
      [422, 'Invalid or unsupported image. Choose a non-interlaced still PNG.'],
      [429, 'The scanner is busy. Try again shortly.'],
    ]);
    for (const input of [scanFile, cameraFile]) {
      input.addEventListener('change', () => { clearScan(); cancelLabel(); }, {signal});
    }
    signal.addEventListener('abort', () => pending?.controller?.abort(), {once: true});
    get('scan-button').addEventListener('click', () => scan(scanFile, scanStatus), {signal});
    get('camera-button').addEventListener('click', () => scan(cameraFile, cameraStatus), {signal});

    async function scan(input, feedback) {
      if (panel.hidden || pending?.file) return;
      clearScan();
      const jpeg = input === cameraFile;
      const kind = jpeg ? 'JPEG' : 'PNG';
      const failScan = message => { feedback.textContent = `${message} ${fallback}`; };
      const file = input.files[0];
      if (!file || file.type !== (jpeg ? 'image/jpeg' : 'image/png')
          || !Number.isInteger(file.size) || file.size <= 0 || file.size > maxBytes) {
        failScan(`Choose a nonempty ${kind} up to 10 MiB.`);
        return;
      }
      cancelLabel();
      if (pending) clearResult();
      const request = {file, input, controller: new AbortController(), code: {format: format.value, digits: digits.value}};
      pending = request;
      let png = file;
      if (jpeg) {
        feedback.textContent = 'Preparing JPEG on this phone…';
        try {
          png = await phoneJpegPng(file);
        } catch {
          if (current(request)) {
            pending = undefined;
            failScan('Could not prepare this JPEG. Use a supported JPEG up to 10 MiB and 20 MP.');
          }
          return;
        }
        // Browser decode can finish after cancellation. Never send stale pixels.
        if (!current(request)) return;
      } else {
        feedback.textContent = 'Checking PNG on this phone…';
        const validSignature = await hasPngSignature(file);
        if (!current(request)) return;
        if (!validSignature) {
          pending = undefined;
          failScan('Could not verify the PNG signature. Choose a PNG image.');
          return;
        }
      }
      feedback.textContent = `Scanning ${kind}…`;
      let response;
      try {
        response = await scanPng(png, request.controller.signal);
      } catch {
        // Treat a lost response like any other unconfirmed scan.
      }
      if (!current(request)) return;
      const {status, format: decodedFormat, digits: decodedDigits, gtin14} = response ?? {};
      if (status !== 200 || !isDigits(decodedDigits, lengths.get(decodedFormat)) || !isDigits(gtin14, 14)) {
        pending = undefined;
        failScan(scanErrors.get(status) ?? 'Scan could not be confirmed.');
        return;
      }
      clearError();
      discardLookup();
      format.value = decodedFormat;
      digits.value = decodedDigits;
      request.code = {format: decodedFormat, digits: decodedDigits};
      request.gtin14 = gtin14;
      feedback.textContent = `Barcode read from ${kind}.`;
      await lookupCode(request);
    }
  }

  function requiredChoice() {
    if (!matches.hidden && select.selectedIndex < 0) return select;
  }

  return {
    requiredChoice,
    canReview() {
      if (lookup && !sameCode(lookup.payload)) edited();
      if (requiredChoice()) {
        showError(select, 'Choose a barcode match or select manual entry.');
        select.focus();
        return false;
      }
      if (!matches.hidden) updateSelection();
      return true;
    },
    cancelScan,
    pause() {
      cancelScan();
      if (!lookup) clearResult();
      clearError();
    },
    reset() {
      clearScan();
      if (scanFile) scanFile.value = '';
      if (cameraFile) cameraFile.value = '';
      clearResult();
      clearError();
      discardLookup();
      format.value = digits.value = '';
    },
  };
}
