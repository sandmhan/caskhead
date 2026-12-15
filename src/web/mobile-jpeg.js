// Preflight a single still JPEG before browser decode. Dimensions are in SOF
// order, before EXIF orientation. This does not decode or verify pixel data.
function phoneJpegSize(bytes) {
  if (!ArrayBuffer.isView(bytes) || Object.prototype.toString.call(bytes) !== '[object Uint8Array]' ||
      bytes.length > 10 * 1024 * 1024 || bytes[0] !== 0xff || bytes[1] !== 0xd8) return null;

  const u16 = at => bytes[at] * 256 + bytes[at + 1];

  function scanEnd(at) {
    let hasData = false;
    while (at < bytes.length) {
      const prefix = bytes.indexOf(0xff, at);
      if (prefix < 0) return -1;
      if (prefix > at) hasData = true;
      at = prefix + 1;
      while (bytes[at] === 0xff) ++at;
      const marker = bytes[at++];
      // FF00 encodes a data byte; RST0–RST7 do not end a scan.
      if (marker === 0) {
        if (at !== prefix + 2) return -1;
        hasData = true;
      } else if (!(marker >= 0xd0 && marker <= 0xd7)) {
        return hasData ? prefix : -1;
      }
    }
    return -1;
  }

  function quantizationTables(at, end) {
    if (at === end) return false;
    while (at < end) {
      const info = bytes[at++];
      const precision = info >> 4;
      const stride = precision + 1;
      if (precision > 1 || (info & 15) > 3 || at + 64 * stride > end) return false;
      for (let i = 0; i < 64; ++i, at += stride) {
        if ((precision === 0 ? bytes[at] : u16(at)) === 0) return false;
      }
    }
    return true;
  }

  function huffmanTables(at, end) {
    if (at === end) return false;
    while (at < end) {
      if (end - at < 17) return false;
      const info = bytes[at++];
      if ((info >> 4) > 1 || (info & 15) > 3) return false;
      let symbols = 0;
      let slots = 1;
      for (let i = 0; i < 16; ++i) {
        const count = bytes[at++];
        symbols += count;
        slots = 2 * slots - count;
        // The all-ones code is reserved for padding.
        if (slots <= 0) return false;
      }
      if (symbols === 0 || symbols > 256 || at + symbols > end) return false;
      at += symbols;
    }
    return true;
  }

  let offset = 2;
  let dimensions = null;
  let progressive = false;
  let components;
  let componentCount;
  let scans = 0;
  while (offset < bytes.length) {
    if (bytes[offset++] !== 0xff) return null;
    while (bytes[offset] === 0xff) ++offset; // Optional marker fill.
    const marker = bytes[offset++];
    if (marker === 0xd9) return scans > 0 && offset === bytes.length ? dimensions : null;

    if (offset + 2 > bytes.length) return null;
    const length = u16(offset);
    const start = offset + 2;
    const end = offset + length;
    if (length < 2 || end > bytes.length) return null;
    offset = end;

    switch (marker) {
      case 0xc0: // Baseline SOF
      case 0xc2: { // Progressive SOF
        if (dimensions || length < 8 || bytes[start] !== 8) return null;
        const height = u16(start + 1);
        const width = u16(start + 3);
        componentCount = bytes[start + 5];
        if (width === 0 || height === 0 || width * height > 20_000_000 ||
            componentCount === 0 || componentCount > 4 || length !== 8 + 3 * componentCount) return null;
        components = new Uint8Array(256);
        for (let at = start + 6; at < end; at += 3) {
          const id = bytes[at];
          const horizontal = bytes[at + 1] >> 4;
          const vertical = bytes[at + 1] & 15;
          if (components[id] || horizontal < 1 || horizontal > 4 ||
              vertical < 1 || vertical > 4 || bytes[at + 2] > 3) return null;
          components[id] = 1;
        }
        dimensions = {width, height};
        progressive = marker === 0xc2;
        break;
      }
      case 0xda: { // SOS
        // Each progressive pass can revisit the raster even in a small file.
        if (!dimensions || length < 6 || ++scans > 64) return null;
        const count = bytes[start];
        if (count === 0 || count > 4 || count > componentCount || length !== 6 + 2 * count) return null;
        for (let at = start + 1; at < end - 3; at += 2) {
          const id = bytes[at];
          const tables = bytes[at + 1];
          if (!components[id] || (tables >> 4) > 3 || (tables & 15) > 3) return null;
          for (let prev = start + 1; prev < at; prev += 2) {
            if (bytes[prev] === id) return null;
          }
        }
        const first = bytes[end - 3];
        const last = bytes[end - 2];
        const approximation = bytes[end - 1];
        if (progressive) {
          const high = approximation >> 4;
          const low = approximation & 15;
          if (first > last || last > 63 || (first === 0 ? last !== 0 : count !== 1) ||
              low > 13 || high > 13 || (high !== 0 && high !== low + 1)) return null;
        } else if (first !== 0 || last !== 63 || approximation !== 0) {
          return null;
        }
        offset = scanEnd(end);
        if (offset < 0) return null;
        break;
      }
      case 0xdb: // DQT
        if (!quantizationTables(start, end)) return null;
        break;
      case 0xc4: // DHT
        if (!huffmanTables(start, end)) return null;
        break;
      case 0xdd: // DRI
        if (length !== 4) return null;
        break;
      default:
        // Skip opaque APPn/COM payloads. Reject DNL, other coding modes,
        // unrecognized markers and standalone markers out of place.
        if (!(marker >= 0xe0 && marker <= 0xef) && marker !== 0xfe) return null;
    }
  }
  return null;
}
