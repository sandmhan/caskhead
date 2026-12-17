const form = document.querySelector('#flight');
const review = document.querySelector('#review');
const reviewTitle = document.querySelector('#flight-review-title');
const edit = document.querySelector('#edit');
const save = document.querySelector('#confirm');
const problem = document.querySelector('#problem');
const progress = document.querySelector('#progress');
const check = document.querySelector('#check');
const nativeRecovery = document.documentElement?.dataset?.nativeRecovery;
const filters = { search: 'Name or brand contains', kind: 'Type', location: 'Location', tag: 'Tag' };
let pending = null;
let locked = false;
let pageLeft = false;
window.addEventListener('pagehide', () => { pageLeft = true; });
const live = () => !pageLeft && form.isConnected;

function markDirty() {
  if (live() && !locked && !form.hidden) form.dataset.draftState = 'dirty';
}
form.addEventListener('input', markDirty);
form.addEventListener('change', markDirty);

function editing(message, field = 'count', focus = true) {
  pending = null;
  review.hidden = true;
  form.hidden = false;
  problem.textContent = message;
  if (focus) form.elements.namedItem(field).focus();
}

form.addEventListener('submit', event => {
  event.preventDefault();
  if (!live() || locked || pending) return;
  const count = form.elements.namedItem('count').valueAsNumber;
  // UI-only draft markers are not part of the save contract.
  const {csrf, draft: id} = form.dataset;
  const draft = { count, csrf, draft: id };
  const lines = [`Glasses: ${count}`];
  for (const [key, label] of Object.entries(filters)) {
    const value = form.elements.namedItem(key).value;
    const limit = key === 'tag' ? 64 : 512;
    if (value && (!value.trim() || new TextEncoder().encode(value).length > limit)) {
      editing(`${label}: leave empty or enter text up to ${limit} UTF-8 bytes.`, key);
      return;
    }
    draft[key] = value || (key === 'search' ? '' : null);
    lines.push(`${label}: ${value ? JSON.stringify(value) : 'Any'}`);
  }
  // The review shows the exact POST ID without putting it in a live message.
  if (nativeRecovery) lines.push(`Proposed Flight ID: ${id}`);
  pending = draft;
  form.dataset.draftState = 'dirty';
  problem.textContent = '';
  form.hidden = true;
  review.querySelector('p').textContent = lines.join('\n');
  review.hidden = false;
  // Align the new focus after hiding the form changes the page layout.
  reviewTitle.focus({preventScroll: true});
  reviewTitle.scrollIntoView({block: 'start'});
});

edit.addEventListener('click', () => { if (live() && !locked) editing(''); });
save.addEventListener('click', async () => {
  if (!live() || locked || !pending) return;
  locked = save.disabled = edit.disabled = true;
  // Do not reuse leave consent from an earlier rejected attempt.
  delete form.dataset.leaveRequested;
  form.dataset.draftState = 'saving';
  progress.textContent = 'Saving flight…';
  // The disabled button cannot retain focus; keep waiting users on the review.
  reviewTitle.focus();
  let status;
  try {
    const response = await fetch('/owner/flights', {
      method: 'POST', mode: 'same-origin', redirect: 'error', cache: 'no-store',
      // WebKit needs a same-origin referrer to send Origin. Never send a private path.
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ...pending, confirm: true }),
    });
    status = response.status;
  } catch {
    // Never retry a write or issue another draft after an uncertain result.
  }
  if (!live()) return;
  const waiting = document.hasFocus() && document.activeElement === reviewTitle;
  progress.textContent = '';
  if (status === 201) {
    delete form.dataset.draftState;
    if (form.dataset.leaveRequested !== 'true') location.replace(check.querySelector('a').href);
    else {
      progress.textContent = 'Flight saved.';
      check.hidden = false;
    }
    return;
  }
  if (status === 422) {
    form.dataset.draftState = 'dirty';
    locked = save.disabled = edit.disabled = false;
    editing('Check your filters and glass count. Match at least as many opened bottles as glasses and no more than 10,000 bottles.', 'count', waiting);
    return;
  }
  form.dataset.draftState = 'uncertain';
  review.hidden = !nativeRecovery;
  check.hidden = status === 401 && Boolean(nativeRecovery);
  if (nativeRecovery) {
    const reason = status === 401 ? nativeRecovery
      : status === 403 ? 'This change was not authorized.' : 'Save not confirmed.';
    const guidance = status === 401
      ? 'Note the proposed Flight ID before closing. After reopening, check Saved flights'
      : 'Note the proposed Flight ID. Check Saved flights';
    problem.textContent = `${reason} Do not resubmit. ${guidance} for that exact ID in the same collection. No match does not prove the save failed.`;
  } else if (status === 401 || status === 403) {
    problem.textContent = 'Session no longer valid. Sign in again before checking this flight.';
  } else {
    problem.textContent = 'Save not confirmed. Check for this flight before starting another draw.';
  }
  if (waiting) problem.focus();
});
form.hidden = false;
