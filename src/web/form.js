const form = document.querySelector('form');
const button = form.querySelector('button[type="submit"]');
const warning = document.querySelector('[role=alert]');
const token = document.querySelector('#token');
const picker = document.querySelector('#signin-file');
const status = document.querySelector('#signin-status');
const desktop = form.hasAttribute('data-desktop-disconnect');
const launchPort = location.port || '80';
const launchPattern = `owner-${launchPort}-*.txt`;
const codeLength = 64;
const validCode = value => value.length === codeLength && !/[^0-9a-f]/.test(value);
let selection = 0;
let left = false;

function clearFeedback() {
  warning.textContent = '';
  status.textContent = '';
  token.removeAttribute('aria-invalid');
  picker.removeAttribute('aria-invalid');
}

function showError(message, field) {
  field?.setAttribute('aria-invalid', 'true');
  warning.textContent = message;
}

function revealCodeError() {
  token.focus({preventScroll: true});
  // At high zoom prioritize the field and its outline if both cannot fit.
  const options = {block: 'nearest', behavior: 'instant'};
  warning.scrollIntoView(options);
  token.scrollIntoView(options);
}

function showDisconnectError(message, waiting) {
  warning.textContent = message;
  if (!waiting || document.activeElement !== button ||
      document.visibilityState !== 'visible' || !document.hasFocus()) return;
  if (warning.getAttribute('tabindex') === null) warning.setAttribute('tabindex', '-1');
  warning.style.scrollMarginBlock = '8px'; // Leave room for the focus outline at high zoom.
  warning.focus({preventScroll: true});
  warning.scrollIntoView({block: 'nearest', behavior: 'instant'});
}

async function readSignInFile(file) {
  // File is a local Blob. Check its byte size before allocating or decoding it.
  const name = new RegExp(`^owner-${launchPort}-[A-Za-z0-9]+\\.txt$`);
  if (!name.test(file.name) || (file.type !== 'text/plain' && file.type !== '') ||
      file.size < codeLength || file.size > codeLength + 2) {
    return null;
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  try {
    if (bytes.length !== file.size) return null;
    const end = bytes.length - codeLength;
    if ((end === 1 && bytes[codeLength] !== 10) ||
        (end === 2 && (bytes[codeLength] !== 13 || bytes[codeLength + 1] !== 10))) return null;
    const code = String.fromCharCode(...bytes.subarray(0, codeLength));
    return validCode(code) ? code : null;
  } finally {
    bytes.fill(0);
  }
}

if (token) {
  document.querySelector('#signin-pattern').textContent = launchPattern;
  document.querySelector('#signin-file-option').hidden = false;
  // Keep native constraints when the script is unavailable; otherwise give a
  // linked, announced error with the same bounded validation.
  form.noValidate = true;
  token.addEventListener('input', () => {
    if (token.disabled || left) return;
    selection++;
    clearFeedback();
    button.disabled = false;
  });
  picker.addEventListener('change', async () => {
    const file = picker.files.length === 1 ? picker.files[0] : null;
    picker.value = '';
    if (!file || picker.disabled || left) return;
    const current = ++selection;
    token.value = '';
    clearFeedback();
    button.disabled = true;
    status.textContent = 'Reading your sign-in file…';
    try {
      const code = await readSignInFile(file);
      if (current !== selection) return;
      if (code) {
        token.value = code;
        status.textContent = 'Code ready. Choose Sign in to open your collection.';
      } else {
        status.textContent = '';
        showError(`Choose the matching ${launchPattern} sign-in file, or paste its code below.`, picker);
      }
    } catch {
      if (current !== selection) return;
      status.textContent = '';
      showError('Could not read the sign-in file. Try again or paste its code below.', picker);
    } finally {
      if (current === selection) button.disabled = false;
    }
  });
  // As on private pages, do not restore an old view from the back/forward cache.
  // Reuse this script on login so it doesn't need another asset request.
  window.addEventListener('pagehide', () => {
    selection++;
    form.reset();
    document.body?.replaceChildren();
  });
  window.addEventListener('pageshow', (event) => {
    if (event.persisted) location.reload();
  });
}

window.addEventListener('pagehide', () => { left = true; });

form.addEventListener('submit', async (event) => {
  event.preventDefault();
  if (left || button.disabled || (desktop && button.getAttribute('aria-disabled') === 'true')) return;
  let body;
  if (token) {
    clearFeedback();
    if (!validCode(token.value)) {
      token.value = '';
      showError('Choose your sign-in file or paste the 64-character code from it.', token);
      revealCodeError();
      return;
    }
    body = new URLSearchParams({token: token.value});
    token.value = '';
    token.disabled = picker.disabled = true;
  } else {
    body = new URLSearchParams(new FormData(form));
  }
  let waiting = desktop && document.activeElement === button;
  const leaveSubmission = () => { waiting = false; };
  if (desktop) {
    // Native disabling can drop focus to the body. Guard duplicate submits
    // without blurring the button or treating the body as a waiting user.
    if (waiting) button.addEventListener('blur', leaveSubmission, {once: true});
    button.setAttribute('aria-disabled', 'true');
  } else {
    button.disabled = true;
  }
  try {
    // WebKit sends Origin: null for a POST with an empty referrer. Supply
    // only the public origin root, never the page URL. Leave the landing
    // GET to navigation so we don't read the collection twice or treat a
    // collection load error as a rejected one-time code.
    const response = await fetch(form.action, {
      method: 'POST', mode: 'same-origin', redirect: 'manual',
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' }, body,
    });
    if (left) return;
    if (desktop && (response.type === 'opaqueredirect' || response.status === 401)) {
      location.replace('/owner/disconnected');
      return;
    }
    if (response.type === 'opaqueredirect') {
      location.replace(token ? '/owner/collection' : '/owner/login');
      return;
    }
    if (token && response.status === 401) {
      showError('That code did not work. Choose the newest file. If the code expired or was used, restart Caskhead for a fresh code.', token);
    } else if (token) {
      showError('Could not open your collection. Reload this page to check if you are signed in.');
    } else if (desktop) {
      showDisconnectError('Could not disconnect. Close this window to end access.', waiting);
    } else {
      warning.textContent = 'Request denied. Check the code or restart Caskhead for a new sign-in.';
    }
  } catch {
    if (left) return;
    if (desktop) {
      showDisconnectError('Could not confirm the disconnect. Close this window, then open Caskhead again if needed.', waiting);
    } else {
      warning.textContent = 'Unable to confirm your session. Check that Caskhead is running, then reload.';
    }
  } finally {
    if (desktop) button.removeEventListener('blur', leaveSubmission);
    if (!left) {
      form.reset();
      if (desktop) button.removeAttribute('aria-disabled');
      else button.disabled = false;
      if (token) {
        token.disabled = picker.disabled = false;
        if (token.getAttribute('aria-invalid') &&
            (document.activeElement === document.body || document.activeElement === button ||
             document.activeElement === token)) revealCodeError();
      }
    }
  }
});
