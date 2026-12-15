'use strict';

let phoneJpegConversionBusy = false;

// Convert locally. The caller owns the lifetime of the result and any upload.
async function phoneJpegPng(file) {
  const maxBytes = 10 * 1024 * 1024;
  if (phoneJpegConversionBusy) throw new Error('A JPEG conversion is already in progress.');
  phoneJpegConversionBusy = true;
  try {
    const size = file?.size;
    if (file?.type !== 'image/jpeg' || !Number.isSafeInteger(size) || size < 1 || size > maxBytes) {
      throw new Error('Choose a nonempty JPEG up to 10 MiB.');
    }
    if (typeof file.arrayBuffer !== 'function' || typeof phoneJpegSize !== 'function'
      || typeof createImageBitmap !== 'function' || typeof Blob !== 'function'
      || typeof document === 'undefined' || typeof document?.createElement !== 'function') {
      throw new Error('Local JPEG conversion is unavailable.');
    }

    const buffer = await file.arrayBuffer();
    if (!(buffer instanceof ArrayBuffer) || buffer.byteLength !== size) throw new Error('Cannot read JPEG.');
    const bytes = new Uint8Array(buffer);
    const {width: sourceWidth, height: sourceHeight} = phoneJpegSize(bytes) ?? {};
    if (!Number.isSafeInteger(sourceWidth) || !Number.isSafeInteger(sourceHeight)
      || sourceWidth < 1 || sourceHeight < 1 || sourceWidth * sourceHeight > 20_000_000) {
      throw new Error('Invalid or unsupported JPEG dimensions.');
    }

    const canvas = document.createElement('canvas');
    if (!canvas) throw new Error('Local PNG encoding is unavailable.');
    try {
      if (typeof canvas.toBlob !== 'function' || typeof canvas.getContext !== 'function') {
        throw new Error('Local PNG encoding is unavailable.');
      }
      const context = canvas.getContext('2d');
      if (typeof context?.drawImage !== 'function') throw new Error('Local PNG encoding is unavailable.');

      // Decode the exact preflighted bytes, not a second read of the file.
      const bitmap = await createImageBitmap(new Blob([bytes], {type: 'image/jpeg'}));
      if (typeof bitmap?.close !== 'function') throw new Error('Local JPEG conversion is unavailable.');
      try {
        const {width, height} = bitmap;
        // EXIF orientation can swap the encoded width and height.
        if (!((width === sourceWidth && height === sourceHeight)
          || (width === sourceHeight && height === sourceWidth))) {
          throw new Error('Decoded JPEG dimensions do not match its header.');
        }
        const scale = Math.min(1, 2048 / Math.max(width, height));
        canvas.width = Math.max(1, Math.round(width * scale));
        canvas.height = Math.max(1, Math.round(height * scale));
        context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      } finally {
        bitmap.close();
      }

      const png = await new Promise(resolve => canvas.toBlob(resolve, 'image/png'));
      if (!(png instanceof Blob) || png.type !== 'image/png' || png.size < 1 || png.size > maxBytes) {
        throw new Error('Cannot encode a nonempty PNG up to 10 MiB.');
      }
      return png;
    } finally {
      canvas.width = 0;
      canvas.height = 0;
    }
  } finally {
    phoneJpegConversionBusy = false;
  }
}
