const filters = document.querySelector('form');
const message = filters.querySelector('#filter-error');

function clearError() {
  const invalid = filters.querySelector('[aria-invalid="true"]');
  invalid?.removeAttribute('aria-invalid');
  invalid?.removeAttribute('aria-describedby');
  message.replaceChildren();
}

filters.addEventListener('input', event => {
  if (event.target.hasAttribute('aria-invalid')) clearError();
});

filters.addEventListener('submit', async event => {
  event.preventDefault();
  clearError();
  const fields = filters.querySelector('fieldset');
  const clear = event.submitter?.name === 'clear';
  if (!clear) {
    // Native maxlength can silently apply a different, truncated filter.
    // Check length before encoding so even a large paste has bounded encoding cost.
    for (const input of filters.querySelectorAll('input[data-max-bytes]')) {
      const limit = Number(input.dataset.maxBytes);
      const value = input.value;
      if (value.length > limit || /^\p{White_Space}+$/u.test(value) || new TextEncoder().encode(value).length > limit) {
        const link = document.createElement('a');
        link.href = '#' + input.id;
        link.textContent = `${input.labels[0].textContent}: enter up to ${limit} UTF-8 bytes or leave blank. Spaces alone are not valid.`;
        link.addEventListener('click', event => {
          event.preventDefault();
          input.focus();
        });
        message.append(link);
        input.setAttribute('aria-invalid', 'true');
        input.setAttribute('aria-describedby', message.id);
        input.focus();
        return;
      }
    }
  }
  const payload = clear ? {csrf: filters.elements.namedItem('csrf').value, clear: true}
    : {...Object.fromEntries(new FormData(filters)), archived: filters.elements.namedItem('archived').checked};
  fields.disabled = true;
  try {
    // As on sign-in, send the public root only so WebKit supplies Origin.
    const response = await fetch(filters.action, {
      method: 'POST', mode: 'same-origin', redirect: 'manual',
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: {'Content-Type': 'application/json'}, body: JSON.stringify(payload),
    });
    // Only success redirects. Navigate once so a failed read shows the
    // collection recovery page, not a rejection of an already-applied filter.
    if (response.type === 'opaqueredirect') {
      location.assign('/owner/collection');
      return;
    }
    message.textContent = response.status === 401 ? 'Session expired. Restart Caskhead to sign in.'
      : 'Cannot apply filters. Check your entries or reload the collection.';
  } catch {
    message.textContent = 'Cannot confirm filters. Check that Caskhead is running and reload.';
  } finally {
    fields.disabled = false;
  }
});
