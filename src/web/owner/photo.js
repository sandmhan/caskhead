// Give each opening its own DOM and request lifetime. A late response from a
// closed dialog must never supply the image or revision for another purchase.
const template = document.querySelector('#photo-template');
const csrf = document.querySelector('[name=csrf]').value;
const filesUnavailable = document.documentElement.hasAttribute('data-native-files-unavailable');
for (const button of document.querySelectorAll('button[data-bottle]')) {
  button.addEventListener('click', () => openPhoto(button));
}

// Cards only advertise saved images. Use the same verified, private read as the
// dialog, one visible purchase at a time, without putting IDs in image URLs.
if (typeof IntersectionObserver === 'function') {
  const lifetime = new AbortController();
  const {signal} = lifetime;
  const previews = new Map();
  const visible = new Set();
  let queue = Promise.resolve();
  const observer = new IntersectionObserver(entries => {
    for (const {target, isIntersecting} of entries) {
      if (!isIntersecting) {
        visible.delete(target);
        continue;
      }
      visible.add(target);
      queue = queue.then(async () => {
        // Keep observing queued cards: an earlier read may outlast a scroll.
        if (signal.aborted || !visible.delete(target)) return;
        observer.unobserve(target);
        const {canvas, button} = previews.get(target);
        const {bottle, revision} = button.dataset;
        const response = await fetch('/owner/photo', {
          mode: 'same-origin', cache: 'no-store', redirect: 'error', signal,
          headers: {'X-Caskhead-Bottle': bottle, 'X-Caskhead-Csrf': csrf},
        });
        if (response.status !== 200 || response.headers.get('Content-Type') !== 'image/png' ||
            response.headers.get('X-Caskhead-Revision') !== revision) {
          await response.body?.cancel();
          return;
        }
        const image = await createImageBitmap(await response.blob());
        try {
          if (signal.aborted) return;
          const scale = Math.min(1, 192 / Math.max(image.width, image.height));
          canvas.width = Math.max(1, Math.round(image.width * scale));
          canvas.height = Math.max(1, Math.round(image.height * scale));
          canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
          canvas.hidden = false;
        } finally { image.close(); }
      }).catch(() => {}); // Optional preview; Bottle photo provides errors and recovery.
    }
  });
  for (const button of document.querySelectorAll('button[data-bottle]')) {
    const card = button.closest('li');
    const canvas = card.querySelector('.shelf-photo');
    if (!canvas) continue;
    previews.set(card, {canvas, button});
    observer.observe(card);
  }
  window.addEventListener('pagehide', () => {
    observer.disconnect();
    lifetime.abort();
    for (const {canvas} of previews.values()) {
      canvas.hidden = true;
      canvas.width = 0;
    }
  }, {once: true});
}

function openPhoto(button) {
  const {bottle, revision, archived} = button.dataset;
  const headers = {'X-Caskhead-Bottle': bottle, 'X-Caskhead-Csrf': csrf};
  const dialog = template.content.querySelector('dialog').cloneNode(true);
  const close = dialog.querySelector('#photo-close');
  const departure = dialog.querySelector('#photo-departure');
  const keep = departure?.querySelector('#photo-keep');
  const discard = departure?.querySelector('#photo-discard');
  const warning = departure?.querySelector('#photo-warning');
  const message = departure?.querySelector('#photo-message');
  const status = dialog.querySelector('#photo-status');
  const reload = dialog.querySelector('#photo-reload');
  const canvas = dialog.querySelector('canvas');
  const fields = dialog.querySelector('fieldset');
  const file = dialog.querySelector('input');
  const error = dialog.querySelector('#photo-error');
  const save = dialog.querySelector('#photo-save');
  // The macOS preview can read saved photos, but its viewer does not offer a file chooser.
  if (filesUnavailable) file.disabled = save.disabled = true;
  const card = button.closest('li');
  const releaseID = card.querySelector('[id^="release-"] .bottle-id');
  const details = [...card.querySelectorAll('h2, p')].filter(el => el !== releaseID)
    .map(el => el.textContent).join(' · ');
  dialog.querySelector('#photo-details').textContent = details;
  dialog.querySelector('.release-reference .bottle-id').textContent = releaseID.textContent;
  const lifetime = new AbortController();
  const options = {mode: 'same-origin', cache: 'no-store', signal: lifetime.signal};
  const expired = document.documentElement?.dataset?.nativeRecovery ??
    'Session expired. Restart Caskhead to sign in.';
  const changed = 'Bottle changed. Reload the collection before editing.';
  let upload = 'idle';
  let returnFocus;

  function dispose() {
    lifetime.abort();
    window.removeEventListener('pagehide', dispose);
    window.removeEventListener('keydown', escapePhoto);
    file.value = '';
    canvas.width = 0;
    dialog.remove();
  }
  window.addEventListener('pagehide', dispose);
  dialog.addEventListener('close', dispose, {once: true});

  // Native close clears `open` before its event; pagehide may dispose while
  // `open` is still set. Check both before using an asynchronous result.
  const isLive = () => dialog.open && !lifetime.signal.aborted;

  function needsDeparture() {
    // A busy or rejected upload still leaves an editable file selection.
    return departure && (departure.open || upload !== 'idle' || (!fields.hidden && !file.disabled && file.files.length));
  }

  function showDeparture(source) {
    if (departure.open) return;
    const unconfirmed = upload !== 'idle';
    warning.textContent = unconfirmed ? 'Photo save not confirmed' : 'Discard photo selection?';
    message.textContent = unconfirmed
      ? 'Your save may still succeed. Reopen Bottle photo and check before trying again.'
      : 'Closing clears your selection without saving a photo. Your original file stays unchanged.';
    discard.textContent = unconfirmed ? 'Close anyway' : 'Discard selection';
    returnFocus = dialog.contains(source) ? source : close;
    departure.showModal();
  }

  function dismissDeparture() {
    if (!isLive() || !departure?.open) return;
    departure.close();
    // Native close restores focus; pointer activation may not have focused Close.
    if (document.hasFocus() && document.activeElement !== returnFocus) returnFocus.focus();
  }

  function escapePhoto(event) {
    if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing || !isLive()) return;
    if (event.target !== document.body && !dialog.contains(event.target)) return;
    if (!needsDeparture()) return;
    // WebKit can send a non-cancelable cancel event on a later Escape.
    event.preventDefault();
    if (event.repeat) return;
    if (departure.open) dismissDeparture();
    else showDeparture(document.activeElement);
  }
  window.addEventListener('keydown', escapePhoto);
  close.addEventListener('click', () => {
    if (!isLive()) return;
    if (needsDeparture()) showDeparture(close);
    else dialog.close();
  });
  dialog.addEventListener('cancel', event => {
    if (event.target !== dialog || !event.cancelable || !isLive() || !needsDeparture()) return;
    event.preventDefault();
    showDeparture(document.activeElement);
  });
  keep?.addEventListener('click', dismissDeparture);
  departure?.addEventListener('cancel', event => {
    event.preventDefault();
    dismissDeparture();
  });
  discard?.addEventListener('click', () => {
    if (!isLive() || !departure.open) return;
    departure.close();
    dialog.close();
  });

  function expire(afterSave) {
    fields.hidden = true;
    file.disabled = save.disabled = true;
    file.value = '';
    canvas.hidden = true;
    canvas.width = 0;
    status.textContent = (afterSave ? 'Photo saved. ' : '') + expired;
  }

  function offerReload() {
    if (document.documentElement?.dataset?.nativeDesktop !== undefined) reload.hidden = false;
  }

  function revealSaveFocus() {
    if (!isLive() || !document.hasFocus()) return;
    // Status changes and preview layout can move an already-focused control.
    const active = document.activeElement;
    if (active === status || active === close) active.scrollIntoView({block: 'nearest'});
  }

  // Only decode verified server output. Do not display arbitrary local files
  // or put a filename, secret or identifier in an image URL.
  async function current(afterSave) {
    if (!isLive()) return;
    status.textContent = afterSave ? 'Saved. Checking the photo…' : 'Checking the photo…';
    if (afterSave) revealSaveFocus();
    try {
      const response = await fetch('/owner/photo', {...options, headers, redirect: 'error'});
      if (!isLive()) return;
      if (response.status === 401) {
        expire(afterSave);
        return;
      }
      if (response.status === 429) {
        status.textContent = (afterSave ? 'Photo saved. ' : '') +
          'The photo check is busy. Wait a moment, then close and reopen to check again.';
        if (afterSave) offerReload();
        return;
      }
      const version = response.headers.get('X-Caskhead-Revision');
      const present = response.status === 200;
      if (!version || (!present && response.status !== 204)) throw new Error();
      if (present) {
        if (response.headers.get('Content-Type') !== 'image/png') throw new Error();
        const blob = await response.blob();
        if (!isLive()) return;
        const image = await createImageBitmap(blob);
        try {
          if (!isLive()) return;
          const scale = Math.min(1, 1024 / Math.max(image.width, image.height));
          canvas.width = Math.max(1, Math.round(image.width * scale));
          canvas.height = Math.max(1, Math.round(image.height * scale));
          canvas.getContext('2d').drawImage(image, 0, 0, canvas.width, canvas.height);
          canvas.hidden = false;
        } finally {
          image.close();
        }
      }
      let message = present ? 'Current photo.' : 'No photo saved.';
      if (afterSave && present && version === String(BigInt(revision) + 1n)) {
        message = 'Photo saved. Reload the collection before further edits.';
        offerReload();
      } else if (afterSave || version !== revision) {
        message += ` ${changed}`;
        offerReload();
      } else if (archived === 'true') {
        message += ' Archived bottles are read-only.';
      } else if (!filesUnavailable) {
        save.textContent = present ? 'Replace photo' : 'Save photo';
        fields.hidden = false;
      }
      status.textContent = filesUnavailable
        ? `${message} Photo selection and saving are unavailable in this macOS preview.`
        : message;
    } catch {
      if (!isLive()) return;
      status.textContent = (afterSave ? 'Saved. ' : '') + 'Cannot check the photo. Close and reopen to check again.';
    }
  }

  function invalid(message) {
    save.disabled = true;
    const link = document.createElement('a');
    link.href = '#photo-file';
    link.textContent = message;
    link.addEventListener('click', event => { event.preventDefault(); file.focus(); });
    error.replaceChildren(link);
    file.setAttribute('aria-invalid', 'true');
    file.setAttribute('aria-describedby', error.id);
  }
  file.addEventListener('change', () => {
    if (filesUnavailable) return;
    error.replaceChildren();
    file.removeAttribute('aria-invalid');
    file.removeAttribute('aria-describedby');
    const selected = file.files[0];
    save.disabled = !selected;
    if (selected && (!selected.size || selected.size > 10 * 1024 * 1024)) {
      invalid('Choose a nonempty PNG up to 10 MiB.');
      file.focus();
    }
  });

  save.addEventListener('click', async () => {
    if (filesUnavailable || save.disabled || fields.hidden || !file.files.length) return;
    upload = 'posting';
    save.disabled = file.disabled = true;
    canvas.hidden = true;
    status.textContent = 'Saving…';
    status.focus();
    function unconfirmed() {
      upload = 'uncertain';
      fields.hidden = true;
      status.textContent = 'Save not confirmed. Close and reopen to check the current photo before trying again.';
    }
    try {
      let response;
      try {
        response = await fetch('/owner/photo', {
          ...options, method: 'POST', redirect: 'manual', body: file.files[0],
          headers: {...headers, 'Content-Type': 'image/png', 'X-Caskhead-Revision': revision},
          referrer: location.origin + '/', referrerPolicy: 'same-origin',
        });
      } finally {
        // The confirmation GET is read-only. Consent to closing during a POST
        // does not carry over to its settled result, including a rejected file.
        upload = 'idle';
        dismissDeparture();
      }
      if (!isLive()) return;
      if (response.status === 429) {
        // Busy guarantees no write; a timeout or lost response does not.
        file.disabled = save.disabled = false;
        canvas.hidden = canvas.width === 0;
        status.textContent = `Not saved: photo processing is busy. Wait a moment, then choose ${save.textContent} again.`;
        return;
      }
      const tooLarge = response.status === 413;
      if (tooLarge || response.status === 422) {
        file.disabled = false;
        canvas.hidden = canvas.width === 0;
        status.textContent = 'Not saved.';
        invalid(tooLarge
          ? 'Photo size limit exceeded. Resize to at most 20 million pixels and 131,072 pixels wide, then choose the file again. ' +
            'The original and processed PNG must each fit within 10 MiB.'
          : 'Invalid or unsupported image. Re-export as a valid non-interlaced still PNG, then choose that file.');
        // Guide correction unless the owner already moved away from Saving.
        if (document.hasFocus() && document.activeElement === status) file.focus();
        return;
      }
      fields.hidden = true;
      if (response.type === 'opaqueredirect') await current(true);
      else if (response.status === 401) expire(false);
      else if (response.status === 409) {
        status.textContent = changed;
        offerReload();
      } else unconfirmed();
    } catch {
      if (!isLive()) return;
      unconfirmed();
    } finally {
      revealSaveFocus();
    }
  });
  document.body.append(dialog);
  dialog.showModal();
  current(false);
}
