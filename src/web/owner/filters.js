const filters = document.querySelector('form');
const nativeDesktop = document.documentElement.hasAttribute('data-native-desktop');
const sessionFailure = () => document.documentElement?.dataset?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.';
const message = filters.querySelector('#filter-error');
const filterProgress = filters.querySelector('#filter-progress');
const textareas = new Set(filters.querySelectorAll('textarea[data-max-bytes]'));
let pendingReveal;
let nativeDisconnected = false;

// Keep only the layout flag in tab-local storage across filter and page links.
// The checkbox and CSS still work when the viewer blocks storage.
const shelfView = document.querySelector('#shelf-view');
if (shelfView) {
  const key = 'caskhead.collection.shelf';
  try { shelfView.checked = window.sessionStorage.getItem(key) === '1'; } catch {}
  shelfView.addEventListener('change', () => {
    try { window.sessionStorage.setItem(key, shelfView.checked ? '1' : '0'); } catch {}
  });
}

// Fragment navigation can leave the focused results above the viewport in WebKit at zoom.
for (const id of ['results', 'pages']) {
  const skip = document.querySelector(`.cellar-skip[href="#${id}"]`);
  const target = document.querySelector(`#${id}`);
  if (!skip || !target) continue;
  skip.addEventListener('click', event => {
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    target.focus({preventScroll: true});
    target.scrollIntoView({block: 'start'});
  });
}

function showSessionFailure(feedback) {
  feedback.textContent = sessionFailure();
  if (!nativeDesktop) return;
  // A revoked native session cannot recover in this window, even after a later lost reply.
  nativeDisconnected = true;
  const otherFeedback = feedback === message ? result : message;
  if (otherFeedback.querySelector('a[href="/owner/collection"]')) otherFeedback.textContent = '';
  const deferredReload = document.querySelector('#filter-reload');
  if (deferredReload) deferredReload.hidden = true;
}

function showReloadFeedback(feedback, browserText, nativeText) {
  if (nativeDisconnected) {
    feedback.textContent = sessionFailure();
  } else if (!nativeDesktop) {
    feedback.textContent = browserText;
  } else {
    const link = document.createElement('a');
    link.href = '/owner/collection';
    link.textContent = 'Reload collection';
    // Keep the existing alert or live region. A plain link requests only a fresh collection page.
    feedback.textContent = `${nativeText} `;
    feedback.append(link);
  }
}

function queueReveal(target, {tabEvent, warning} = {}) {
  const reveal = {target, tabEvent};
  pendingReveal = reveal;
  // Measure after native focus scrolling and layout changes. WebKit can leave
  // a textarea partly clipped on Tab even when its scroll margin is set.
  requestAnimationFrame(() => {
    if (pendingReveal !== reveal) return;
    pendingReveal = undefined;
    const {target} = reveal;
    if (tabEvent?.defaultPrevented || !target?.isConnected || document.activeElement !== target) return;
    if (warning && warning.previousElementSibling !== target) return;

    // The collection scrolls the document, not the fieldsets.
    const {top, bottom, height} = target.getBoundingClientRect();
    const viewportHeight = document.documentElement.clientHeight;
    const {outlineStyle, outlineWidth, outlineOffset} = getComputedStyle(target);
    const outset = outlineStyle === 'none' ? 0 : Math.max(0, parseFloat(outlineWidth) + parseFloat(outlineOffset));
    if (!height || height + 2 * outset > viewportHeight) return;
    const above = top - outset;
    let edge = bottom + outset;
    // Reveal the warning only if it fits together with the field's outline.
    if (warning) {
      const warningEdge = warning.getBoundingClientRect().bottom;
      if (warningEdge - above <= viewportHeight) edge = Math.max(edge, warningEdge);
    }
    const below = edge - viewportHeight;
    const delta = above < 0 ? Math.floor(above) : below > 0 ? Math.ceil(below) : 0;
    if (!delta) return;
    // At 200% zoom WebKit can scroll wrapped text half a CSS pixel less
    // than requested. Allow for rounding only when both edges still fit.
    const wrapped = target === result || edge > bottom + outset;
    const extra = wrapped && edge - above + 2 <= viewportHeight ? Math.sign(delta) : 0;
    window.scrollBy({top: delta + extra, behavior: 'instant'});
  });
}

// Associate only the next focus transition before paint with this Tab, rather
// than treating later pointer or programmatic focus as keyboard navigation.
document.addEventListener('keydown', event => {
  // WebKitGTK may identify Shift+Tab only by its physical key code.
  const tab = event.key === 'Tab' || (event.key === 'Unidentified' && event.code === 'Tab');
  if (tab && !event.defaultPrevented && !event.ctrlKey && !event.altKey && !event.metaKey) {
    queueReveal(null, {tabEvent: event});
  }
});
document.addEventListener('focusin', event => {
  if (pendingReveal?.tabEvent && !pendingReveal.target && textareas.has(event.target)) {
    pendingReveal.target = event.target;
  } else {
    pendingReveal = undefined;
  }
}, true);
function cancelReveal() {
  pendingReveal = undefined;
}
document.addEventListener('pointerdown', cancelReveal, true);
document.addEventListener('wheel', cancelReveal, {capture: true, passive: true});
window.addEventListener('blur', cancelReveal);

// Keep the correction link reachable even when its field is folded away.
const advanced = filters.querySelector('details');
advanced.addEventListener('toggle', () => {
  const invalid = filters.querySelector('[aria-invalid="true"]');
  if (invalid?.closest('details') !== advanced) return;
  const anchor = advanced.open ? invalid : filterProgress;
  if (message.previousElementSibling !== anchor) anchor.after(message);
});

function focusInvalid(input) {
  if (input.closest('details')) advanced.open = true;
  if (message.previousElementSibling !== input) input.after(message);
  input.focus();
  queueReveal(input, {warning: message});
}

function clearError() {
  const invalid = filters.querySelector('[aria-invalid="true"]');
  if (invalid) {
    invalid.removeAttribute('aria-invalid');
    const description = (invalid.getAttribute('aria-describedby') ?? '').split(/\s+/)
      .filter(id => id && id !== message.id).join(' ');
    if (description) invalid.setAttribute('aria-describedby', description);
    else invalid.removeAttribute('aria-describedby');
  }
  message.replaceChildren();
  // Request feedback belongs outside the fieldset that is disabled during a POST.
  if (message.previousElementSibling !== filterProgress) filterProgress.after(message);
}

function textError(input) {
  const {value} = input;
  const label = input.labels[0].textContent;
  const limit = Number(input.dataset.maxBytes);
  if (input.name === 'bottle_id') {
    if (value && (value.length !== limit || /[^0-9a-f]/.test(value))) {
      return `${label}: enter all ${limit} lowercase hexadecimal characters (0–9 and a–f) or leave blank.`;
    }
    return;
  }
  if (value.includes('\0')) return `${label}: remove the null character or retype the filter.`;
  // TextEncoder replaces lone surrogates; Unicode matching leaves valid pairs intact.
  if (value.length <= limit && /[\uD800-\uDFFF]/u.test(value)) {
    return `${label}: retype the filter to replace the invalid character.`;
  }
  // Check length before encoding so even a large paste has bounded encoding cost.
  if (value.length > limit || /^\p{White_Space}+$/u.test(value) || new TextEncoder().encode(value).length > limit) {
    return `${label}: enter up to ${limit} UTF-8 bytes or leave blank. Spaces alone are not valid.`;
  }
}

filters.addEventListener('input', event => {
  resetRawConsent();
  const input = event.target;
  if (input.getAttribute('aria-invalid') !== 'true') return;
  const error = textError(input);
  if (!error) {
    clearError();
  } else {
    // Keep the same link and only update the alert when the reason changes.
    const link = message.children[0];
    if (link && link.textContent !== error) link.textContent = error;
  }
});
filters.addEventListener('change', resetRawConsent);

function filterFormIsLive() {
  return !pageLeft && filters.isConnected;
}

filters.addEventListener('submit', async event => {
  event.preventDefault();
  if (!filterFormIsLive()) return;
  resetRawConsent();
  const fields = filters.querySelector('fieldset');
  if (fields.disabled) return;
  clearError();
  const clear = event.submitter?.name === 'clear';
  let payload;
  if (clear) {
    payload = {csrf: filters.elements.namedItem('csrf').value, clear: true};
  } else {
    // Native maxlength can silently apply a different, truncated filter.
    for (const input of textareas) {
      const error = textError(input);
      if (error) {
        const link = document.createElement('a');
        link.href = '#' + input.id;
        link.textContent = error;
        link.addEventListener('click', event => {
          event.preventDefault();
          focusInvalid(input);
        });
        input.after(message);
        message.append(link);
        input.setAttribute('aria-invalid', 'true');
        const description = input.getAttribute('aria-describedby');
        input.setAttribute('aria-describedby', description ? `${description} ${message.id}` : message.id);
        focusInvalid(input);
        return;
      }
    }
    payload = {...Object.fromEntries(new FormData(filters)), archived: filters.elements.namedItem('archived').checked};
    // Use the same LF values that were validated; FormData can normalize them to CRLF.
    for (const textarea of textareas) {
      payload[textarea.name] = textarea.value;
    }
  }
  // Move focus outside the fieldset before disabling the submit button.
  filterProgress.textContent = clear ? 'Clearing filters…' : 'Applying filters…';
  filterProgress.focus();
  fields.disabled = true;
  let failed = false;
  try {
    // As on sign-in, send the public root only so WebKit supplies Origin.
    const response = await fetch(filters.action, {
      method: 'POST', mode: 'same-origin', redirect: 'manual',
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: {'Content-Type': 'application/json'}, body: JSON.stringify(payload),
    });
    if (!filterFormIsLive()) return;
    if (response.type === 'opaqueredirect') {
      if (!document.querySelector('dialog[open]')) {
        // Navigate once so a failed read shows the collection recovery page,
        // not a rejection of an already-applied filter.
        location.assign('/owner/collection');
        return;
      }
      // A dialog may now hold an unsaved draft. Leave reloading to the owner.
      const reload = document.querySelector('#filter-reload');
      if (reload) reload.hidden = false;
    } else {
      failed = true;
      if (response.status === 401) showSessionFailure(message);
      else showReloadFeedback(message, 'Cannot apply filters. Check your entries or reload the collection.',
        'Cannot apply filters. Check your entries.');
    }
  } catch {
    if (!filterFormIsLive()) return;
    failed = true;
    showReloadFeedback(message, 'Cannot confirm filters. Check that Caskhead is running and reload.',
      'Cannot confirm filters. Check that Caskhead is running, then reload and review Applied filters before trying again.');
  }
  if (!filterFormIsLive()) return;
  fields.disabled = false;
  if (failed && document.activeElement === filterProgress && document.hasFocus() && document.visibilityState === 'visible') {
    message.focus();
  }
  filterProgress.textContent = '';
});

// Compare with server-rendered defaults, not potentially restored form values.
function unapplied() {
  return [...filters.querySelectorAll('input, select, textarea')].some(input => {
    if (input.type === 'checkbox' || input.type === 'radio') return input.checked !== input.defaultChecked;
    if (input.options) return !input.selectedOptions[0]?.defaultSelected;
    return input.value !== input.defaultValue;
  });
}

const csv = document.querySelector('#csv');
const raw = csv.querySelector('#csv-raw');
const download = csv.querySelector('#csv-download');
const result = csv.querySelector('#csv-result');
const nativeFilesUnavailable = document.documentElement.hasAttribute('data-native-files-unavailable');
let releaseFile = () => {};
let pageLeft = false;
window.addEventListener('pagehide', () => {
  pageLeft = true;
  cancelReveal();
  releaseFile();
});

function csvIsActive() {
  return !pageLeft && csv.isConnected;
}

function updateDownloadLabel() {
  download.textContent = raw.checked ? 'Download raw CSV' : 'Download CSV';
}

function resetRawConsent() {
  raw.checked = false;
  updateDownloadLabel();
}

resetRawConsent();
if (nativeFilesUnavailable) {
  // The macOS viewer refuses downloads. Disable only the controls, not the status or Print catalog.
  raw.disabled = download.disabled = true;
  result.textContent = 'CSV export is unavailable in this macOS preview. Close Caskhead, then start the separate browser service ' +
    '(caskhead serve --owner) with the same data directory and sign in there.';
}
raw.addEventListener('change', nativeFilesUnavailable ? resetRawConsent : updateDownloadLabel);

download.addEventListener('click', async () => {
  if (!csvIsActive()) return;
  const machine = raw.checked;
  // A blocked attempt must consume the opt-in too.
  resetRawConsent();
  if (nativeFilesUnavailable) return;
  const fields = filters.querySelector('fieldset');
  if (fields.disabled || unapplied()) {
    result.textContent = 'Apply filters and wait for the collection to reload before downloading.';
    result.focus();
    return;
  }
  const headers = {
    'X-Caskhead-Csrf': filters.elements.namedItem('csrf').value,
    'X-Caskhead-Filters': csv.dataset.filterVersion,
  };
  if (machine) headers['X-Caskhead-Csv'] = 'raw-confirmed';
  fields.disabled = csv.disabled = true;
  result.textContent = 'Preparing CSV…';
  result.focus();
  queueReveal(result);
  try {
    const response = await fetch('/owner/export.csv', {
      mode: 'same-origin', redirect: 'error', headers,
    });
    if (!csvIsActive()) return;
    if (response.status === 401) showSessionFailure(result);
    else if (response.status === 409) {
      showReloadFeedback(result, 'Filters changed. Reload the collection and check the filters.',
        'Filters changed. Review Applied filters after reloading.');
    } else if ([408, 413].includes(response.status)) {
      const reason = response.status === 408 ? 'CSV preparation timed out.' : 'CSV file is too large (64 MiB limit).';
      result.textContent = `${reason} Narrow the filters, choose Apply filters, check Applied filters, then download again.`;
    } else if (response.status === 429) {
      result.textContent = 'A CSV preview, CSV import, CSV download, or full backup is in progress. ' +
        'Wait for it to finish, then choose Download CSV again.' +
        (machine ? ' To retry in raw mode, select Raw text for machine import only again before downloading.' : '');
    } else if (response.status === 200) {
      const filename = machine ? 'caskhead-raw.csv' : 'caskhead.csv';
      if (response.headers.get('Content-Type') !== 'text/csv; charset=utf-8' ||
          response.headers.get('Content-Disposition') !== `attachment; filename="${filename}"`) throw new Error();
      const file = await response.blob();
      if (!csvIsActive()) return;
      if (!file.size || file.size !== Number(response.headers.get('Content-Length'))) throw new Error();
      const link = document.createElement('a');
      link.download = filename;
      // Keep at most one object URL while the browser starts saving.
      releaseFile();
      link.href = URL.createObjectURL(file);
      const timer = setTimeout(() => releaseFile(), 30000);
      releaseFile = () => {
        clearTimeout(timer);
        URL.revokeObjectURL(link.href);
        releaseFile = () => {};
      };
      link.click();
      // The native chooser does not report a save outcome to the page.
      let status = nativeDesktop
        ? `${machine ? 'Raw CSV' : 'CSV'} prepared. If a save dialog opens, choose a new filename in a private folder outside the data directory. ` +
          'Verify the file before relying on it.'
        : `Check your downloads for ${link.download}. Keep it private.`;
      const records = response.headers.get('X-Caskhead-Csv-Records');
      // Advisory metadata only. Keep the decimal text exact; convert only for the limit check.
      if (records !== null && /^(?:0|[1-9][0-9]*)$/.test(records)) {
        status += ` The CSV contains ${records} data ${records === '1' ? 'record' : 'records'}.`;
        if (Number(records) > 10_000) {
          status += ' This exceeds Caskhead’s import limit of 10,000 data records. Apply narrower filters. For import, download raw CSV and never open it in a spreadsheet.';
        }
      }
      result.textContent = status;
    } else throw new Error();
  } catch {
    if (csvIsActive()) {
      showReloadFeedback(result, 'Could not download CSV. Check that Caskhead is running and reload.',
        'Could not download CSV. Check that Caskhead is running.');
    }
  } finally {
    if (csvIsActive()) {
      fields.disabled = csv.disabled = false;
      // A longer result may now be clipped. Only scroll if focus is still on the status.
      if (document.activeElement === result && document.hasFocus()) queueReveal(result);
    }
  }
});
