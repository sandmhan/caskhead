(() => {
  'use strict';

  function mountPairing(doc, view) {
    const template = doc.getElementById('pairing-template');
    const form = template.content.querySelector('form');
    const pin = form.querySelector('#pairing-pin');
    const button = form.querySelector('button');
    const status = doc.getElementById('pairing-status');
    const unconfirmed = 'Pairing could not be confirmed. Check your connection and ask the owner for a fresh PIN.';
    let pending;
    // Keep this inside the page controller for future same-page entry writes.
    let csrf;

    form.addEventListener('submit', async (event) => {
      event.preventDefault();
      const digits = pin.value;
      pin.value = '';
      if (pending || csrf) return;
      if (digits.length !== 8 || !/^[0-9]{8}$/.test(digits)) {
        pin.setAttribute('aria-invalid', 'true');
        status.textContent = 'Enter exactly eight digits (0 to 9).';
        pin.focus();
        return;
      }

      pin.removeAttribute('aria-invalid');
      pin.readOnly = true;
      button.disabled = true;
      status.textContent = 'Pairing phone…';
      const request = new AbortController();
      pending = request;
      try {
        // Like owner sign-in, use the public origin root for WebKit's POST
        // Origin calculation. Never send the current page URL as a referrer.
        const response = await view.fetch('/pair/redeem', {
          method: 'POST',
          mode: 'same-origin',
          credentials: 'same-origin',
          redirect: 'error',
          cache: 'no-store',
          referrer: view.location.origin + '/',
          referrerPolicy: 'same-origin',
          headers: { 'Content-Type': 'text/plain' },
          body: digits,
          signal: request.signal,
        });
        if (pending !== request) return;
        if (response.status === 401) {
          status.textContent = 'Pairing was declined. Ask the owner for a fresh PIN.';
          return;
        }
        if (response.status === 200) {
          const secret = await response.text();
          if (pending !== request) return;
          if (secret.length === 64 && /^[0-9a-f]{64}$/.test(secret)) {
            csrf = secret;
            form.hidden = true;
            status.textContent = 'Phone paired. Bottle entry is not available on this page.';
            status.focus();
            return;
          }
        }
        status.textContent = unconfirmed;
      } catch {
        if (pending === request) status.textContent = unconfirmed;
      } finally {
        if (pending === request) {
          pending = undefined;
          if (!csrf) {
            pin.readOnly = false;
            button.disabled = false;
            pin.focus();
          }
        }
      }
    });

    view.addEventListener('pagehide', () => {
      const needsFreshPin = pending || csrf;
      pending?.abort();
      pending = undefined;
      csrf = undefined;
      pin.value = '';
      pin.removeAttribute('aria-invalid');
      pin.readOnly = false;
      button.disabled = false;
      form.hidden = false;
      status.textContent = needsFreshPin ? 'Ask the owner for a fresh PIN to pair this page again.' : '';
    });

    // The form is inert until its submit handler has been installed.
    template.replaceWith(form);
    status.textContent = '';
  }

  mountPairing(document, window);
})();
