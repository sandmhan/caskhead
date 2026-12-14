(() => {
  const controls = document.querySelector('#owner-pair-controls');
  const logout = document.querySelector('form[action="/owner/logout"]');
  const csrf = logout?.querySelector('input[name="csrf"]');
  if (!controls || !csrf?.value) return;

  const actions = ['pair', 'revoke'].map((name) => ({
    name,
    confirmation: controls.querySelector(`#owner-${name}-confirm`),
    button: controls.querySelector(`#owner-${name}-button`),
  }));
  const status = document.querySelector('#owner-pair-status');
  const pin = document.querySelector('#owner-pair-pin');
  const value = document.querySelector('#owner-pair-value');
  const expired = 'The PIN display time expired. Generate a new PIN when ready.';
  let active = true;
  let timer;
  let remainingTime;

  function clearPin() {
    clearTimeout(timer);
    remainingTime = undefined;
    value.textContent = '';
    pin.hidden = true;
  }

  function checkExpiry() {
    if (!remainingTime) return;
    const remaining = remainingTime();
    if (remaining <= 0) {
      clearPin();
      status.textContent = expired;
    } else {
      clearTimeout(timer);
      timer = setTimeout(checkExpiry, Math.ceil(remaining));
    }
  }

  function resetConfirmations() {
    for (const {confirmation, button} of actions) {
      confirmation.checked = false;
      button.disabled = true;
    }
  }

  function stop(message) {
    active = false;
    clearPin();
    resetConfirmations();
    controls.disabled = true;
    status.textContent = message;
  }

  async function submit(action) {
    if (!active || controls.disabled || !action.confirmation.checked) return;
    const issuing = action.name === 'pair';
    clearPin();
    resetConfirmations();
    controls.disabled = true;
    status.textContent = issuing ? 'Requesting a pairing PIN…' : 'Revoking phone access…';
    status.focus();
    // Count time spent waiting for the response, including system sleep on
    // platforms where the monotonic clock pauses. Neither clock extends the window.
    const started = performance.now();
    const startedWall = Date.now();
    const timeLeft = () => 300_000 - Math.max(performance.now() - started, Date.now() - startedWall);
    try {
      const response = await fetch(issuing ? '/owner/pair/challenge' : '/owner/pair/revoke', {
        method: 'POST', mode: 'same-origin', redirect: 'error', cache: 'no-store',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/x-www-form-urlencoded'},
        body: new URLSearchParams({csrf: csrf.value, confirm: action.name}),
      });
      if (!active) return;
      if (response.status === 401) {
        status.textContent = 'Owner session expired. Restart Caskhead to sign in.';
      } else if (!issuing && response.status === 204) {
        status.textContent = 'Phone access revoked. Any pending PIN and paired phone session were canceled.';
      } else if (issuing && response.status === 200) {
        const digits = new Uint8Array(await response.arrayBuffer());
        if (!active) return;
        if (digits.length !== 8 || digits.some((byte) => byte < 48 || byte > 57)) throw new Error();
        if (timeLeft() <= 0) {
          status.textContent = expired;
          return;
        }
        value.textContent = String.fromCharCode(...digits);
        pin.hidden = false;
        status.textContent = 'Use the one-time pairing PIN below on your phone. It is valid for up to five minutes from the request.';
        remainingTime = timeLeft;
        checkExpiry();
      } else {
        throw new Error();
      }
    } catch {
      if (!active) return;
      status.textContent = issuing
        ? 'Could not confirm whether a new PIN was created. No PIN is shown. Revoking phone access cancels any pending PIN.'
        : 'Could not confirm revocation. A pending PIN or paired phone may still work.';
    } finally {
      if (active) {
        resetConfirmations();
        controls.disabled = false;
      }
    }
  }

  for (const action of actions) {
    action.confirmation.addEventListener('change', () => {
      action.button.disabled = controls.disabled || !action.confirmation.checked;
    });
    action.button.addEventListener('click', () => submit(action));
  }
  logout.addEventListener('submit', () => stop('Pairing controls are unavailable after attempting to sign out. Reload to use them again.'), {capture: true});
  window.addEventListener('pagehide', () => stop(''));
  document.addEventListener('visibilitychange', checkExpiry);
  resetConfirmations();
  controls.disabled = false;
})();
