const csrf = document.querySelector('[name=csrf]').value;
const path = '/owner/retirement';
for (const button of document.querySelectorAll('button[data-retirement]')) {
  button.addEventListener('click', () => review(button));
}

async function review(button) {
  const {retirement: release, revision, action} = button.dataset;
  const retiring = action === 'retire';
  const selected = [...button.closest('li').querySelectorAll('h2, p')].map(el => el.textContent);
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#retirement-review').content);
  const heading = main.querySelector('h1');
  const confirm = main.querySelector('#confirm-retirement');
  const result = main.querySelector('#result');
  document.title = `${button.textContent} · Caskhead`;
  heading.textContent = `${button.textContent}?`;
  main.querySelector('#selected').textContent = selected.join(' · ');
  main.querySelector('#effect').textContent = retiring
    ? 'Stop new purchases and edits to this release until you restore it. Existing bottles stay visible as before.'
    : 'Allow new purchases and edits to this release again. Archived bottles stay archived.';
  confirm.textContent = retiring ? 'Confirm retirement' : 'Confirm release restore';
  heading.focus();
  // Returning to the heading via Skip is deliberate navigation, not an invitation to refocus.
  let leftHeading = false;
  heading.addEventListener('blur', () => { leftHeading = true; }, {once: true});

  const changed = 'Release or purchase count changed. Return to the collection and review again.';
  const expired = 'Session expired. Restart Caskhead to sign in.';
  const options = {mode: 'same-origin', cache: 'no-store'};
  function showImpactError(message) {
    if (!result.isConnected) return;
    result.textContent = message;
    if (!leftHeading && document.hasFocus() && document.activeElement === heading) {
      result.focus({preventScroll: true});
      result.scrollIntoView({block: 'nearest'});
    }
  }
  let purchases;
  try {
    const response = await fetch(path, {...options, redirect: 'error', headers: {
      'X-Caskhead-Csrf': csrf, 'X-Caskhead-Release': release, 'X-Caskhead-Revision': revision,
    }});
    if (response.status !== 200) {
      if (response.status === 401) showImpactError(expired);
      else if ([404, 409].includes(response.status)) showImpactError(changed);
      else throw new Error();
      return;
    }
    const impact = await response.json();
    purchases = impact.purchases;
    if (impact.retired !== (action === 'restore') || typeof purchases !== 'string' || !/^[1-9]\d*$/.test(purchases)) throw new Error();
  } catch {
    showImpactError('Cannot check purchases. Return to the collection to try again.');
    return;
  }
  if (!result.isConnected) return;
  main.querySelector('#impact').textContent = `Linked purchases: ${purchases}, including archived and filtered-out bottles. Their details and histories will not change.`;
  result.textContent = '';
  confirm.disabled = false;
  confirm.addEventListener('click', async () => {
    confirm.disabled = true;
    result.textContent = 'Saving…';
    result.focus();
    const uncertain = 'Save not confirmed. Return to the collection and check the release before trying again.';
    try {
      const response = await fetch(path, {...options, method: 'POST', redirect: 'manual',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, release, revision, purchases, action, confirm: true}),
      });
      if (response.type === 'opaqueredirect') result.textContent = retiring ? 'Release retired.' : 'Release restored.';
      else if ([404, 409].includes(response.status)) result.textContent = changed;
      else if (response.status === 401) result.textContent = expired;
      else result.textContent = uncertain;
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
