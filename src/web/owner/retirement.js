const csrf = document.querySelector('[name=csrf]').value;
const path = '/owner/retirement';
let pageLeft = false;
window.addEventListener('pagehide', () => { pageLeft = true; });
for (const button of document.querySelectorAll('button[data-retirement]')) {
  button.addEventListener('click', () => review(button));
}

async function review(button) {
  const {retirement: release, revision, action} = button.dataset;
  const retiring = action === 'retire';
  const card = button.closest('li');
  const groupText = (group, selector) => [...card.querySelector(group).querySelectorAll(selector)]
    .map(el => el.textContent).join(' · ');
  const selected = groupText('[id^="release-"]', 'h2, p');
  const source = groupText('[id^="details-"]', 'p');
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#retirement-review').content);
  const heading = main.querySelector('h1');
  const confirm = main.querySelector('#confirm-retirement');
  const impactText = main.querySelector('#impact');
  const result = main.querySelector('#result');
  document.title = `${button.textContent} · Caskhead`;
  heading.textContent = `${button.textContent}?`;
  main.querySelector('#selected').textContent = selected;
  main.querySelector('#retirement-source').textContent = source;
  main.querySelector('#effect').textContent = retiring
    ? 'Stop new purchases and edits to this release until you restore it. Existing bottles stay visible as before.'
    : 'Allow new purchases and edits to this release again. Archived bottles stay archived.';
  confirm.textContent = retiring ? 'Confirm retirement' : 'Confirm release restore';
  heading.focus();
  // Returning to the heading via Skip is deliberate navigation, not an invitation to refocus.
  let leftHeading = false;
  heading.addEventListener('blur', () => { leftHeading = true; }, {once: true});

  const changed = 'Release or purchase count changed. Return to the collection and review again.';
  const nativeDesktop = document.documentElement?.hasAttribute?.('data-native-desktop');
  const expired = document.documentElement?.dataset?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.';
  const options = {mode: 'same-origin', cache: 'no-store'};
  const live = () => !pageLeft && main.isConnected && result.isConnected && main.dataset.leaveRequested !== 'true';
  function showImpactError(message) {
    if (!live()) return;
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
  if (!live()) return;
  impactText.textContent = `Linked purchases: ${purchases}, including archived and filtered-out bottles. Their details and histories will not change.`;
  function showNativeReadback(outcome) {
    main.querySelector('#retirement-earlier-details').hidden = false;
    impactText.textContent = `Linked purchases when reviewed: ${purchases} (may be out of date).`;
    result.textContent = `${outcome} Check the same Release ID’s status and purchase count ` +
      'in a fresh Caskhead window on the same collection. Include archived bottles if needed.';
  }
  function showUnconfirmedSave() {
    main.dataset.draftState = 'uncertain';
    if (nativeDesktop) showNativeReadback('Save not confirmed. It may have succeeded.');
    else result.textContent = 'Save not confirmed. Return to the collection and check the release before trying again.';
  }
  result.textContent = '';
  confirm.disabled = false;
  confirm.addEventListener('click', async () => {
    if (!live()) return;
    confirm.disabled = true;
    main.dataset.draftState = 'saving';
    result.textContent = 'Saving…';
    result.focus();
    try {
      const response = await fetch(path, {...options, method: 'POST', redirect: 'manual',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, release, revision, purchases, action, confirm: true}),
      });
      if (!live()) return;
      if (response.type === 'opaqueredirect') {
        delete main.dataset.draftState;
        result.textContent = retiring ? 'Release retired.' : 'Release restored.';
      } else if (response.status === 409 && nativeDesktop) {
        delete main.dataset.draftState;
        showNativeReadback(retiring ? 'Retirement rejected.' : 'Restoration rejected.');
      } else if ([404, 409, 401].includes(response.status)) {
        delete main.dataset.draftState;
        result.textContent = response.status === 401 ? expired : changed;
      } else if ([400, 403, 413, 415, 422].includes(response.status)) {
        delete main.dataset.draftState;
        result.textContent = 'Save rejected. Return to the collection before trying again.';
      } else {
        showUnconfirmedSave();
      }
    } catch {
      if (!live()) return;
      showUnconfirmedSave();
    }
    // A longer message can push the focused return link below the viewport.
    const active = document.activeElement;
    if (result.isConnected && document.hasFocus() && active && (active === result || active === result.nextElementSibling)) {
      active.scrollIntoView({block: 'nearest'});
    }
  }, {once: true});
}
