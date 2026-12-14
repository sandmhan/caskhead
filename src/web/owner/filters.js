const filters = document.querySelector('form');
filters.addEventListener('submit', async event => {
  event.preventDefault();
  const message = filters.querySelector('[role=alert]');
  const fields = filters.querySelector('fieldset');
  const data = new FormData(filters);
  const clear = event.submitter?.name === 'clear';
  if (!clear) {
    for (const input of filters.querySelectorAll('input[maxlength]')) {
      if (input.value && (!input.value.trim() || new TextEncoder().encode(input.value).length > input.maxLength)) {
        message.textContent = `${input.labels[0].textContent}: enter up to ${input.maxLength} UTF-8 bytes or leave blank. Spaces alone are not valid.`;
        input.focus();
        return;
      }
    }
  }
  const payload = clear ? {csrf: data.get('csrf'), clear: true}
    : {...Object.fromEntries(data), archived: data.has('archived')};
  fields.disabled = true;
  try {
    // As on sign-in, send the public root only so WebKit supplies Origin.
    const response = await fetch(filters.action, {
      method: 'POST', mode: 'same-origin', referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: {'Content-Type': 'application/json'}, body: JSON.stringify(payload),
    });
    if (response.redirected && response.ok) {
      location.assign(response.url);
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
