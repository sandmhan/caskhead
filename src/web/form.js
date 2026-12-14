// WebKit sends Origin: null for a POST with an empty referrer. Supply only
// the public origin root to this same-origin request, never the page URL.
const form = document.querySelector('form');
form.addEventListener('submit', async (event) => {
  event.preventDefault();
  const button = form.querySelector('button');
  button.disabled = true;
  try {
    const response = await fetch(form.action, {
      method: 'POST', mode: 'same-origin', referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: new URLSearchParams(new FormData(form)),
    });
    if (response.redirected && response.ok) {
      location.replace(response.url);
      return;
    }
    document.querySelector('[role=alert]').textContent =
      'Request denied. Check the code or restart Caskhead for a new sign-in.';
  } catch {
    document.querySelector('[role=alert]').textContent =
      'Unable to confirm your session. Check that Caskhead is running, then reload.';
  } finally {
    form.reset();
    button.disabled = false;
  }
});
