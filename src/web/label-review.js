// Shared optional label review. No image or text goes into browser storage.
function bindLabelRead(get, readLabel, signal, validText, encoder, apply, {phone = false} = {}) {
  const panel = get('label-panel');
  const input = get('label-file');
  const button = get('label-read');
  const status = get('label-status');
  const results = get('label-results');
  const text = get('label-text');
  const options = get('label-options');
  const clearButton = get('label-clear');
  const preview = get('label-photo');
  const canvas = get('label-canvas');
  const attach = get('label-attach');
  const maxTextBytes = 16 * 1024;
  const maxImageBytes = 10 * 1024 * 1024;
  const inRange = (value, min, max) => Number.isInteger(value) && value >= min && value <= max;
  const groups = [
    ['names', validText, 'Name', String],
    ['brands', validText, 'Brand', String],
    ['volume_ml', value => inRange(value, 1, 4294967295), 'Capacity', value => `${value} mL`],
    ...(phone ? [
      ['age_years', value => inRange(value, 0, 65535), 'Age', value => `${value} ${value === 1 ? 'year' : 'years'}`],
      ['abv', value => inRange(value, 0, 10000), 'ABV', value => `${(value / 100).toFixed(2)}%`],
    ] : []),
  ];
  const denied = phone ? 'Phone access was denied. Reload and ask the owner for a fresh PIN to pair again.'
    : 'Desktop access was denied. Reopen Caskhead to scan again.';
  const readErrors = new Map([
    [204, 'No readable label text was found.'],
    [401, denied], [403, denied],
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
  let thumbnail;

  function cancelRead() {
    if (!pending) return;
    const {controller} = pending;
    pending = undefined;
    status.textContent = '';
    controller.abort();
  }

  function clearResults() {
    cancelRead();
    displayed = undefined;
    status.textContent = text.textContent = '';
    results.hidden = true;
    options.replaceChildren();
  }

  function clear() {
    clearResults();
    thumbnail = undefined;
    attach.checked = false;
    preview.hidden = true;
    canvas.width = canvas.height = 0;
  }

  function reset() { clear(); input.value = ''; }

  function feedback(message) {
    status.textContent = `${message} You can enter the bottle manually.`;
  }

  function current(request) {
    if (signal?.aborted || pending !== request) return false;
    if (!panel.hidden && input.files[0] === request.file) return true;
    clear();
    return false;
  }

  function validResponse(response) {
    const value = response.text;
    return typeof value === 'string' && value.length <= maxTextBytes && encoder.encode(value).length <= maxTextBytes
      && groups.every(([key, valid]) => {
        const candidates = key === 'brands' ? response[key] ?? [] : response[key];
        return Array.isArray(candidates) && candidates.length <= value.length && candidates.every(candidate => candidate
          && valid(candidate.value) && typeof candidate.source === 'string' && candidate.source.length > 0
          && candidate.source.length <= value.length);
      });
  }

  async function paintThumbnail(encoded, request) {
    if (typeof encoded !== 'string' || encoded.length > 2 * 160 * 1024 || encoded.length % 2
        || !/^89504e470d0a1a0a[0-9a-f]+$/.test(encoded)) return;
    const bytes = new Uint8Array(encoded.length / 2);
    for (let i = 0; i < bytes.length; i++) bytes[i] = Number.parseInt(encoded.slice(2 * i, 2 * i + 2), 16);
    if (bytes.length < 24) return;
    const header = new DataView(bytes.buffer);
    if (!inRange(header.getUint32(16), 1, 192) || !inRange(header.getUint32(20), 1, 192)) return;
    try {
      const image = await createImageBitmap(new Blob([bytes], {type: 'image/png'}));
      try {
        if (!current(request) || !inRange(image.width, 1, 192) || !inRange(image.height, 1, 192)) return;
        canvas.width = image.width;
        canvas.height = image.height;
        canvas.getContext('2d').drawImage(image, 0, 0);
        thumbnail = {encoded, file: request.file};
        preview.hidden = false;
      } finally { image.close(); }
    } catch {
      // If preview decoding is unavailable, OCR suggestions and manual entry still work.
    }
  }

  input.addEventListener('change', clear, {signal});
  clearButton.addEventListener('click', () => {
    reset();
    input.focus();
  }, {signal});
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
      status.textContent = phone ? 'Preparing JPEG on this phone…' : 'Preparing JPEG on this computer…';
      try { upload = await phoneJpegPng(file); } catch {
        // Never use the original JPEG as a fallback.
      }
      if (!current(request)) return;
      if (upload?.type !== 'image/png' || !(upload instanceof Blob) || !inRange(upload.size, 1, maxImageBytes)) {
        pending = undefined;
        feedback('Could not prepare this JPEG. Choose a supported JPEG up to 10 MiB and 20 MP, or choose a PNG.');
        return;
      }
    } else {
      status.textContent = phone ? 'Checking PNG on this phone…' : 'Checking PNG…';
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
    try { response = await readLabel(upload, request.controller.signal); } catch {
      // Keep the draft usable and never retry or display internal errors.
    }
    if (!current(request)) return;
    if (response?.status !== 200 || !validResponse(response)) {
      pending = undefined;
      feedback(readErrors.get(response?.status) ?? 'Label reading could not be confirmed.');
      return;
    }
    if (response.thumbnail_png !== undefined) await paintThumbnail(response.thumbnail_png, request);
    if (!current(request)) return;
    pending = undefined;
    text.textContent = response.text;
    displayed = request;
    let hasSuggestions = false;
    for (const [key, , label, format] of groups) {
      for (const {value, source} of response[key] ?? []) {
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
    clearResults,
    attachment: () => attach.checked && thumbnail?.file === input.files[0] ? thumbnail?.encoded : undefined,
    show(visible, fallbackFocus) {
      const moveFocus = !visible && !panel.hidden && fallbackFocus && panel.contains(document.activeElement);
      panel.hidden = !visible;
      if (moveFocus) fallbackFocus.focus();
    },
    reset,
  };
}

async function hasPngSignature(file) {
  // File.type can follow the extension. The server validates the entire image.
  const signature = [137, 80, 78, 71, 13, 10, 26, 10];
  try {
    const header = new Uint8Array(await file.slice(0, signature.length).arrayBuffer());
    return signature.every((byte, i) => header[i] === byte);
  } catch {
    return false;
  }
}
