const csrf = document.querySelector('[name=csrf]').value;
for (const button of document.querySelectorAll('button[data-archive]')) {
  button.addEventListener('click', () => review(button));
}

function review(button) {
  const {archive: bottle, revision, action} = button.dataset;
  const details = [...button.closest('li').querySelectorAll('h2, p')].map(el => el.textContent);
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#archive-review').content);
  const heading = main.querySelector('h1');
  const confirm = main.querySelector('#confirm-archive');
  const result = main.querySelector('#result');
  const archive = action === 'archive';
  document.title = `${button.textContent} · Caskhead`;
  heading.textContent = `${button.textContent}?`;
  main.querySelector('#purchase').textContent = details.join(' · ');
  main.querySelector('#effect').textContent = archive
    ? 'Hide it from the default collection. Select Include archived bottles and apply filters to find and restore it.'
    : 'Show it in the default collection and allow edits again.';
  confirm.textContent = archive ? 'Confirm archive' : 'Confirm restore';
  heading.focus();

  confirm.addEventListener('click', async () => {
    confirm.disabled = true;
    result.textContent = 'Saving…';
    result.focus();
    const uncertain = 'Save not confirmed. Return to the collection, select Include archived bottles and apply filters to check before trying again.';
    try {
      const response = await fetch('/owner/archive', {
        method: 'POST', mode: 'same-origin', redirect: 'manual',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, bottle, revision, action, confirm: true}),
      });
      if (response.type === 'opaqueredirect') {
        result.textContent = archive ? 'Bottle archived.' : 'Bottle restored.';
      } else if ([404, 409].includes(response.status)) {
        result.textContent = 'Bottle changed or unavailable. Return to the collection to check the current bottle.';
      } else if (response.status === 401) {
        result.textContent = 'Session expired. Restart Caskhead to sign in.';
      } else {
        result.textContent = uncertain;
      }
    } catch {
      result.textContent = uncertain;
    }
    // A longer message can push the focused return link below the viewport.
    const active = document.activeElement;
    if (result.isConnected && document.hasFocus() && active && (active === result || active === result.nextElementSibling)) {
      active.scrollIntoView({block: 'nearest'});
    }
  }, {once: true});
}
