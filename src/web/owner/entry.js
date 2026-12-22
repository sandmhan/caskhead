// The collection keeps the second form inert until the owner chooses a card.
// No release ID, search term or draft belongs in a URL or browser storage.
const template = document.querySelector('#another');
const root = template?.content ?? document;
const form = root.querySelector('form');
const fields = form.querySelector('fieldset');
const kind = root.querySelector('#entry-kind');
const date = root.querySelector('#entry-date');
const amount = root.querySelector('#entry-amount');
const currency = root.querySelector('#entry-currency');
const review = root.querySelector('#review');
const edit = root.querySelector('#edit');
const save = root.querySelector('#save');
const saveNext = root.querySelector('#save-next');
const readback = root.querySelector('#entry-readback');
const readbackId = root.querySelector('#entry-readback-id');
const error = root.querySelector('#error');
const result = root.querySelector('#result');
let selected;
const labelGet = id => root.querySelector(`#${id}`);
const labelPanel = labelGet('label-panel');
const photoReview = labelGet('label-photo-review');
const encoder = new TextEncoder();
const csrf = () => form.querySelector('input[name="csrf"]').value;
const labelCheck = labelPanel && typeof bindLabelRead === 'function' ? bindLabelRead(labelGet, async (png, signal) => {
  const response = await fetch('/owner/new/ocr', {
    method: 'POST', mode: 'same-origin', credentials: 'same-origin', cache: 'no-store', redirect: 'error',
    referrer: location.origin + '/', referrerPolicy: 'same-origin', signal,
    headers: {'Content-Type': 'image/png', 'X-Caskhead-Csrf': csrf()}, body: png,
  });
  return response.status === 200 ? {...await response.json(), status: 200} : {status: response.status};
}, undefined, value => typeof value === 'string' && encoder.encode(value).length <= 512
  && !/^\p{White_Space}*$/u.test(value) && !/[\p{Cc}\p{Surrogate}]/u.test(value), encoder, (key, value) => {
  const input = labelGet({names: 'release-name', brands: 'brand', volume_ml: 'capacity'}[key]);
  input.value = String(value);
  draftChanged({target: input});
  input.focus();
}) : null;
if (labelPanel && !labelCheck) labelPanel.hidden = true;

if (template) {
  for (const button of document.querySelectorAll('button[data-release]')) {
    button.addEventListener('click', () => {
      const card = button.closest('li');
      selected = {release: button.dataset.release, revision: button.dataset.revision};
      root.querySelector('#selected-name').textContent = card.querySelector('h2').textContent;
      root.querySelector('#selected-brand').textContent = card.querySelector('p').textContent;
      root.querySelector('#selected-release-id').textContent = selected.release;
      const main = document.querySelector('main');
      main.className = 'session';
      main.replaceChildren(root);
      document.title = 'Add another sealed bottle · Caskhead';
      main.querySelector('h1').focus();
    });
  }
}

const priceCurrencyChanged = priceCurrencyGuard(amount, currency);
let draft, reported, pendingDraftTab;
let pageLeft = false;
// A save may still commit after the owner leaves. Ignore its late UI result.
window.addEventListener('pagehide', () => {
  pageLeft = true;
  cancelDraftTab();
  labelCheck?.reset();
  if (draft?.thumbnail_png) {
    delete draft.thumbnail_png;
    photoReview.textContent = 'Thumbnail discarded when you left this page. Edit the draft to scan again.';
  }
});
window.addEventListener('pageshow', event => {
  // Only an unsent or explicitly rejected review can resume. Never revive
  // a request that was pending when the page was hidden.
  if (event.persisted && !save.disabled) pageLeft = false;
});

function draftIsLive() {
  return !pageLeft && fields.isConnected && !fields.hidden && !fields.disabled;
}

function cancelDraftTab() {
  pendingDraftTab = undefined;
}

document.addEventListener('keydown', event => {
  cancelDraftTab();
  // WebKitGTK can report Shift+Tab by physical key code only.
  const tab = event.key === 'Tab' || (event.key === 'Unidentified' && event.code === 'Tab');
  if (!tab || event.defaultPrevented || event.ctrlKey || event.altKey || event.metaKey || !draftIsLive()) return;
  const move = {target: null};
  pendingDraftTab = move;
  // Let native Tab choose focus and finish scrolling before correcting clipping.
  requestAnimationFrame(() => {
    if (pendingDraftTab !== move) return;
    cancelDraftTab();
    const {target} = move;
    if (event.defaultPrevented || !target || document.activeElement !== target || !fields.contains(target) ||
        !draftIsLive() || !document.hasFocus() || document.visibilityState !== 'visible') return;

    const {top, bottom, height} = target.getBoundingClientRect();
    const viewportHeight = document.documentElement.clientHeight;
    const {outlineStyle, outlineWidth, outlineOffset} = getComputedStyle(target);
    const outset = outlineStyle === 'none' ? 0 : Math.max(0, parseFloat(outlineWidth) + parseFloat(outlineOffset));
    if (!height || height + 2 * outset > viewportHeight) return;
    const above = top - outset;
    const below = bottom + outset - viewportHeight;
    const delta = above < 0 ? Math.floor(above) : below > 0 ? Math.ceil(below) : 0;
    if (!delta) return;
    // Leave a spare pixel for fractional WebKit zoom rounding when it fits.
    const extra = height + 2 * outset + 2 <= viewportHeight ? Math.sign(delta) : 0;
    window.scrollBy({top: delta + extra, behavior: 'instant'});
  });
});
document.addEventListener('focusin', ({target}) => {
  if (pendingDraftTab && !pendingDraftTab.target && fields.contains(target)) pendingDraftTab.target = target;
  else cancelDraftTab();
}, true);
document.addEventListener('pointerdown', cancelDraftTab, true);
document.addEventListener('wheel', cancelDraftTab, {capture: true, passive: true});
document.addEventListener('visibilitychange', cancelDraftTab);
window.addEventListener('blur', cancelDraftTab);

function clearError() {
  if (!reported) return;
  const {input, hint} = reported;
  input.removeAttribute('aria-invalid');
  if (hint === null) input.removeAttribute('aria-describedby');
  else input.setAttribute('aria-describedby', hint);
  error.replaceChildren();
  reported = undefined;
}

function revealError(input) {
  cancelDraftTab();
  input.focus({preventScroll: true});
  // If the warning and field cannot both fit at high zoom, prioritize the field.
  error.scrollIntoView({block: 'nearest'});
  input.scrollIntoView({block: 'nearest'});
}

function showError(field, [input, message]) {
  const text = input.labels[0].textContent + ': ' + message;
  if (reported?.input === input) {
    if (reported.link.textContent !== text) reported.link.textContent = text;
    return;
  }
  clearError();
  const link = document.createElement('a');
  link.href = '#' + input.id;
  link.textContent = text;
  link.addEventListener('click', event => { event.preventDefault(); revealError(input); });
  if (input.nextElementSibling !== error) input.after(error);
  error.replaceChildren(link);
  const hint = input.getAttribute('aria-describedby');
  input.setAttribute('aria-invalid', 'true');
  input.setAttribute('aria-describedby', hint ? `${hint} ${error.id}` : error.id);
  reported = {field, input, hint, link};
}

function check(field, currencyChanged) {
  const {value, validity} = field;
  if (field === date) {
    if (!validity.valid || (value && (!/^\d{4}-\d{2}-\d{2}$/.test(value) || value.startsWith('0000') ||
        !Number.isFinite(Date.parse(value)) || new Date(value).toISOString().slice(0, 10) !== value))) {
      return [field, 'enter a real date as YYYY-MM-DD or leave it blank.'];
    }
    return;
  }
  if (field === amount) {
    if (currencyChanged) return [amount, 'clear the price or restore its original currency.'];
    const code = currency.value;
    if (!validity.valid || !priceAmountValid(value, code)) {
      if (code === 'USD') {
        return [amount, 'enter dollars with up to two decimal places, from 0 to 92233720368547758.07, without leading zeros.'];
      }
      if (!code) {
        return [amount, 'enter USD dollars (up to two decimal places) or whole minor units for other currencies, within range and without leading zeros.'];
      }
      return [amount, 'use 0 to 9223372036854775807 whole minor units without leading zeros.'];
    }
    if (value && !code) return [currency, 'choose a currency for this price.'];
    if (!value && code) return [amount, 'enter a price or choose Unknown for currency.'];
    return;
  }
  if (field.name === 'capacity_ml') {
    if (validity.valid && /^[1-9][0-9]{0,9}$/.test(value) && Number(value) <= 4294967295) return;
    return [field, 'enter whole mL from 1 to 4294967295 without leading zeros.'];
  }
  if (field === kind && /\p{Cc}/u.test(value)) {
    return [field, 'enter a single line without control characters or leave it blank.'];
  }
  if (validity.valid && value.length <= 512 && !/^\p{White_Space}+$/u.test(value)) {
    // FormData and TextEncoder replace lone surrogates. Unicode mode skips intact pairs.
    if (/[\0\uD800-\uDFFF]/u.test(value)) {
      return [field, 'this text contains a null or incomplete character. Clear and retype this field.'];
    }
    if (new TextEncoder().encode(value).length <= 512) return;
  }
  return [field, field.required ? 'enter a name up to 512 UTF-8 bytes, not just spaces.'
    : 'enter up to 512 UTF-8 bytes or leave blank. Spaces alone are not valid.'];
}

function draftChanged({target}) {
  if (fields.disabled) return;
  labelCheck?.cancelRead();
  // The delegated navigation guard reads the state of the mounted form.
  form.dataset.draftState = 'dirty';
  const currencyChanged = (target === amount || target === currency) && priceCurrencyChanged();
  // Recheck only the reported field. Editing either side of the price pair
  // can clear the warning or move its link, not focus.
  if (!reported) return;
  const {field} = reported;
  if (target !== field && !(field === amount && target === currency)) return;
  const problem = check(field, currencyChanged);
  if (problem) showError(field, problem);
  else clearError();
}
root.querySelector('#entry-kind-suggestions')?.addEventListener('click', ({target}) => {
  const value = target.dataset?.category;
  if (!value || !draftIsLive()) return;
  kind.value = value;
  draftChanged({target: kind});
  kind.focus();
});
form.addEventListener('input', draftChanged);
form.addEventListener('change', draftChanged);
form.addEventListener('submit', event => {
  event.preventDefault();
  if (fields.disabled) return;
  const currencyChanged = priceCurrencyChanged();
  for (const field of fields.querySelectorAll('input')) {
    const problem = check(field, currencyChanged);
    if (problem) {
      showError(field, problem);
      revealError(problem[0]);
      return;
    }
  }
  clearError();
  draft = Object.fromEntries(new FormData(form));
  draft.capacity_ml = Number(draft.capacity_ml);
  // Only the reviewed draft uses wire units; Edit keeps the original input.
  draft.cost_minor = priceMinor(draft.cost_minor, draft.currency);
  for (const key of ['kind', 'purchase_date', 'cost_minor', 'currency']) {
    if (draft[key] === '') delete draft[key];
  }
  if (selected) Object.assign(draft, selected);
  if (labelCheck) {
    const thumbnail = labelCheck.attachment();
    if (thumbnail) draft.thumbnail_png = thumbnail;
    photoReview.hidden = false;
    photoReview.textContent = thumbnail ? 'The previewed thumbnail will be saved with this bottle.' : 'No label photo will be attached.';
    labelCheck.clearResults();
    labelCheck.show(false);
  }
  const name = selected ? document.querySelector('#selected-name').textContent : draft.name;
  const brand = selected ? document.querySelector('#selected-brand').textContent : draft.brand;
  const price = draft.cost_minor === undefined ? 'Unknown' : priceLabel(draft.cost_minor, draft.currency);
  const values = [name, brand || 'Unknown', ...(selected ? [selected.release] : []),
    `${draft.capacity_ml} mL`, draft.purchase_date || 'Unknown', price, draft.location || 'Unknown'];
  let index = 0;
  review.querySelectorAll('dd').forEach(field => {
    field.textContent = field.id === 'entry-kind-review' ? draft.kind || 'Unknown' : values[index++];
  });
  form.dataset.draftState = 'dirty';
  fields.disabled = true;
  fields.hidden = true;
  review.hidden = false;
  review.querySelector('h2').focus();
});
// Check native constraints above so empty required fields get the same linked
// warning as other errors instead of a transient browser tooltip.
form.noValidate = true;

edit.addEventListener('click', () => {
  if (edit.disabled || review.hidden) return;
  review.hidden = true;
  fields.disabled = false;
  fields.hidden = false;
  labelCheck?.show(true);
  draft = undefined;
  clearError();
  fields.querySelector('input').focus();
});

function proposedBottleId() {
  if (document.documentElement?.dataset.nativeDesktop === undefined) return;
  // entry.rs emits lowercase UUIDv4 hex: release then bottle for a new
  // release, or just bottle for an existing one. Show only the Bottle ID.
  const token = draft.draft;
  if (token?.length !== (selected ? 32 : 64)) return;
  const bottle = token.slice(-32);
  const uuid = /^[0-9a-f]{12}4[0-9a-f]{3}[89ab][0-9a-f]{15}$/;
  if (uuid.test(bottle) && (selected || uuid.test(token.slice(0, 32)))) return bottle;
}

function setReadback(id = '') {
  readbackId.textContent = id;
  readback.hidden = !id;
}

function unconfirmed(status) {
  form.dataset.draftState = 'uncertain';
  const page = document.documentElement?.dataset;
  if (status === 401) {
    result.textContent = page?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.';
  } else if (!readback.hidden) {
    result.textContent = 'Save not confirmed. See the review for the proposed Bottle ID. Do not resubmit.';
  } else if (selected && [404, 409].includes(status)) {
    result.textContent = 'The release changed, is unavailable, or this draft was saved already. Return to the collection and check before adding another bottle.';
  } else {
    result.textContent = 'Save not confirmed. Check the collection and clear filters before adding another bottle.';
  }
}

async function submit(addNext) {
  if (pageLeft || save.disabled || review.hidden) return;
  edit.disabled = save.disabled = saveNext.disabled = true;
  // A previous rejected save may have outlived a blocked departure.
  delete form.dataset.leaveRequested;
  form.dataset.draftState = 'saving';
  setReadback(proposedBottleId());
  result.textContent = 'Saving…';
  result.focus();
  let saved = false;
  try {
    const withPhoto = Boolean(draft.thumbnail_png);
    const headers = {'Content-Type': 'application/json'};
    if (withPhoto) headers['X-Caskhead-Csrf'] = csrf();
    const response = await fetch(withPhoto ? '/owner/new/label' : form.action, {
      method: 'POST', mode: 'same-origin', redirect: 'manual',
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers, body: JSON.stringify({...draft, confirm: true}),
    });
    if (pageLeft) return;
    if (response.type === 'opaqueredirect') {
      saved = true;
      labelCheck?.reset();
      draft = undefined;
      setReadback();
      delete form.dataset.draftState;
      review.hidden = true;
      result.textContent = 'Bottle saved. Return to the collection and clear filters if needed.';
    } else if (response.status === 422) {
      setReadback();
      form.dataset.draftState = 'dirty';
      edit.disabled = save.disabled = saveNext.disabled = false;
      result.textContent = 'Not saved. Edit the bottle and check each field.';
    } else {
      unconfirmed(response.status);
    }
  } catch {
    if (pageLeft) return;
    unconfirmed();
  }
  // Review removal or a longer status can shift the focused status or Return
  // link. Keep it visible without taking focus back from the owner.
  const active = document.activeElement;
  if (result.isConnected && document.hasFocus() && active &&
      (active === result || active === result.nextElementSibling)) {
    active.scrollIntoView({block: 'nearest'});
  }
  if (saved && addNext && form.dataset.leaveRequested !== 'true') {
    // Load a fresh draft; a navigation failure cannot undo the confirmed save.
    try { location.replace('/owner/new'); } catch {}
  }
}

save.addEventListener('click', () => submit(false));
saveNext.addEventListener('click', () => submit(true));
