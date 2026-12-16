const csrf = document.querySelector('[name=csrf]').value;
const nativeDesktop = document.documentElement.hasAttribute('data-native-desktop');
const checkNativeBottle = 'In a fresh Caskhead window on the same collection, select Include archived bottles and apply filters. Check the same Bottle ID.';
let pageLeft = false;
window.addEventListener('pagehide', () => { pageLeft = true; }, {once: true});
for (const button of document.querySelectorAll('button[data-archive]')) {
  button.addEventListener('click', () => review(button));
}

function review(button) {
  const {archive: bottle, revision, action} = button.dataset;
  const card = button.closest('li');
  const releaseId = card.querySelector('[id^="release-"] .bottle-id');
  const details = [...card.querySelectorAll('h2, p')].filter(el => el !== releaseId).map(el => el.textContent);
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#archive-review').content);
  const heading = main.querySelector('h1');
  const confirm = main.querySelector('#confirm-archive');
  const result = main.querySelector('#result');
  const purchaseWarning = main.querySelector('#archive-purchase-warning');
  const archive = action === 'archive';
  document.title = `${button.textContent} · Caskhead`;
  heading.textContent = `${button.textContent}?`;
  main.querySelector('#purchase').textContent = details.join(' · ');
  main.querySelector('#archive-release-id').textContent = releaseId?.textContent ?? '';
  main.querySelector('#effect').textContent = archive
    ? 'Hide it from the default collection. Select Include archived bottles and apply filters to find and restore it.'
    : 'Show it in the default collection and allow edits again.';
  confirm.textContent = archive ? 'Confirm archive' : 'Confirm restore';
  heading.focus();

  // The shared guard records an explicit departure before pagehide.
  const reviewIsLive = () => !pageLeft && main.isConnected && result.isConnected && main.dataset.leaveRequested !== 'true';
  confirm.addEventListener('click', async () => {
    if (!reviewIsLive()) return;
    main.dataset.draftState = 'saving';
    confirm.disabled = true;
    result.textContent = 'Saving…';
    result.focus();
    let response;
    try {
      response = await fetch('/owner/archive', {
        method: 'POST', mode: 'same-origin', redirect: 'manual',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, bottle, revision, action, confirm: true}),
      });
    } catch {
      // A lost reply does not establish whether the change committed.
    }
    if (!reviewIsLive()) return;

    let message;
    if (response?.type === 'opaqueredirect') {
      message = archive ? 'Bottle archived.' : 'Bottle restored.';
    } else if (nativeDesktop && response?.status === 409) {
      purchaseWarning.hidden = false;
      message = `${archive ? 'Archive' : 'Restore'} rejected. ${checkNativeBottle}`;
    } else if ([404, 409].includes(response?.status)) {
      message = 'Bottle changed or unavailable. Return to the collection to check the current bottle.';
    } else if (response?.status === 401) {
      message = document.documentElement?.dataset?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.';
    } else if ([400, 403, 413, 415, 422].includes(response?.status)) {
      message = 'Save rejected. Return to the collection before trying again.';
    }
    if (message) {
      delete main.dataset.draftState;
      result.textContent = message;
    } else {
      // A timeout or unexpected reply is not a definitive rejection.
      main.dataset.draftState = 'uncertain';
      if (nativeDesktop) {
        purchaseWarning.hidden = false;
        result.textContent = `Save not confirmed. Don’t retry yet. ${checkNativeBottle}`;
      } else {
        result.textContent = 'Save not confirmed. Return to the collection, select Include archived bottles and apply filters to check before trying again.';
      }
    }
    // A longer message can push the focused return link below the viewport.
    const active = document.activeElement;
    if (document.hasFocus() && active && (active === result || active === result.nextElementSibling)) {
      active.scrollIntoView({block: 'nearest'});
    }
  }, {once: true});
}
