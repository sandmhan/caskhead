// The wishlist may replace its contents before dispatching the chosen wish.
const template = document.querySelector('#convert-editor');
const draft = template?.dataset.draft;
const csrf = document.querySelector('[name=csrf]')?.value;
const encoder = new TextEncoder();
const maxI64 = 9223372036854775807n;
const id = /^[0-9a-f]{32}(?![\s\S])/;
const uuid = /^[0-9a-f]{12}4[0-9a-f]{3}[89ab][0-9a-f]{15}(?![\s\S])/;
const validId = value => typeof value === 'string' && id.test(value);
const validMinor = value => typeof value === 'string' &&
  /^(?:0|[1-9][0-9]{0,18})(?![\s\S])/.test(value) && BigInt(value) <= maxI64;
let opened = false;
let pageLeft = false;
window.addEventListener('pagehide', () => { pageLeft = true; });
window.addEventListener('caskhead:convert-wish', ({detail}) => {
  if (pageLeft || opened || !csrf || draft?.length !== 64 ||
      !uuid.test(draft.slice(0, 32)) || !uuid.test(draft.slice(32)) || !detail) return;
  const {id: wish, name, brand, release, revision, retired, bottle} = detail;
  if (retired !== false || bottle !== null || !validId(wish) || !validText(name)) return;
  const catalog = release !== null;
  if (catalog ? !validId(release) || !validMinor(revision) || revision === '0' ||
      (brand !== null && !validText(brand)) : revision !== null || brand !== null) return;
  const main = document.querySelector('main');
  if (!main?.isConnected) return;
  opened = true;
  openEditor(main, {wish, name, brand, release, revision, catalog});
});

function validText(value) {
  // Match Rust's Unicode White_Space rules and count UTF-8, not UTF-16 units.
  return typeof value === 'string' && value.length <= 512 && /\P{White_Space}/u.test(value) &&
    !/[\0\uD800-\uDFFF]/u.test(value) && encoder.encode(value).length <= 512;
}

function validDate(value) {
  if (value.length !== 10 || !/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(value)) return false;
  const [year, month, day] = value.split('-').map(Number);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  return year > 0 && day > 0 && day <= days[month - 1];
}

function focusVisible(element) {
  element.focus();
  element.scrollIntoView({block: 'nearest'});
}

function describe(list, values) {
  list.replaceChildren();
  for (const [label, value] of values) {
    const term = document.createElement('dt'), detail = document.createElement('dd');
    term.textContent = label;
    detail.textContent = value ?? 'Unknown';
    list.append(term, detail);
  }
}

function openEditor(main, {wish, name, brand, release, revision, catalog}) {
  main.className = 'session';
  main.replaceChildren(template.content.cloneNode(true));
  document.title = 'Convert wish · Caskhead';
  const get = id => main.querySelector('#' + id);
  const target = catalog ? 'Catalog release' : 'New release from draft name';
  get('selected').textContent = `${target}: ${name}${brand === null ? '' : `\nBrand: ${brand}`}\nWish ID: ${wish}`;
  const form = main.querySelector('form'), fields = form.querySelector('fieldset');
  const capacity = get('capacity'), shelf = get('location'), date = get('date');
  const amount = get('amount'), currency = get('currency');
  const review = get('review'), edit = get('edit'), save = get('save');
  const bottleId = get('convert-bottle-id'), stale = get('convert-stale');
  const error = get('error'), result = get('result');
  const nativeDesktop = document.documentElement?.dataset?.nativeDesktop !== undefined;
  // The bottle UUID is last even when the draft also contains a release UUID.
  const bottle = draft.slice(32);
  if (nativeDesktop) {
    bottleId.textContent = `Proposed Bottle ID: ${bottle}`;
    bottleId.hidden = false;
  }
  const live = () => !pageLeft && result.isConnected &&
    (!nativeDesktop || form.dataset.leaveRequested !== 'true');
  form.noValidate = true;
  for (const field of [capacity, shelf, date, amount, currency]) field.value = '';
  const priceCurrencyChanged = priceCurrencyGuard(amount, currency);
  let currencyMismatch = false;
  fields.hidden = fields.disabled = false;
  // The session CSS sets display on the form itself, so hide its wrapper.
  const editor = document.createElement('div');
  form.replaceWith(editor);
  editor.append(form);
  let reported, reviewed;
  let submitted = false;

  function clearError() {
    if (!reported) return;
    const {input, hint} = reported;
    input.removeAttribute('aria-invalid');
    if (hint === null) input.removeAttribute('aria-describedby');
    else input.setAttribute('aria-describedby', hint);
    error.replaceChildren();
    reported = undefined;
  }

  function showError(check, input, message) {
    if (reported?.input !== input) {
      clearError();
      const hint = input.getAttribute('aria-describedby');
      const link = document.createElement('a');
      link.href = '#' + input.id;
      link.addEventListener('click', event => { event.preventDefault(); focusVisible(input); });
      input.setAttribute('aria-invalid', 'true');
      input.setAttribute('aria-describedby', hint ? `${hint} ${error.id}` : error.id);
      link.textContent = message;
      error.replaceChildren(link);
      reported = {check, input, hint, link};
    } else if (reported.link.textContent !== message) reported.link.textContent = message;
  }

  function checkPrice() {
    if (currencyMismatch) return [amount, 'Clear the amount or restore the original currency.'];
    if (!amount.validity.valid || !priceAmountValid(amount.value, currency.value)) {
      return [amount, currency.value === 'USD'
        ? 'For USD, use dollars from 0 to 92233720368547758.07 with up to two decimal places and no leading zeros.'
        : 'Use 0 to 9223372036854775807 whole minor units without leading zeros.'];
    }
    if (amount.value !== '' && (!/^[A-Z]{3}(?![\s\S])/.test(currency.value) ||
        !Array.from(currency.options).some(option => option.value === currency.value))) {
      return [currency, 'Choose a supported currency for this price.'];
    }
    if (amount.value === '' && currency.value !== '') return [amount, 'Enter an amount or choose Unknown for currency.'];
  }

  const checks = [
    () => (!capacity.validity.valid || !/^[1-9][0-9]{0,9}(?![\s\S])/.test(capacity.value) ||
      Number(capacity.value) > 4294967295) && [capacity, 'Capacity: enter whole mL from 1 to 4294967295 without leading zeros.'],
    () => (!shelf.validity.valid || (shelf.value !== '' && (!validText(shelf.value) || /[\r\n]/.test(shelf.value)))) &&
      [shelf, 'Location: enter nonblank text on one line, up to 512 UTF-8 bytes, or leave it blank.'],
    () => (!date.validity.valid || (date.value !== '' && !validDate(date.value))) &&
      [date, 'Purchase date: enter a real date as YYYY-MM-DD or leave it blank.'],
    checkPrice,
  ];

  function updateDraft({target}) {
    if (editor.hidden || !live()) return;
    form.dataset.draftState = 'dirty';
    const priceEdited = target === amount || target === currency;
    if (priceEdited) currencyMismatch = priceCurrencyChanged();
    if (!reported) return;
    const {check, input} = reported;
    if (target !== input && !(check === checkPrice && priceEdited)) return;
    const problem = check();
    if (problem) showError(check, ...problem);
    else clearError();
  }
  form.addEventListener('input', updateDraft);
  form.addEventListener('change', updateDraft);
  form.addEventListener('submit', event => {
    event.preventDefault();
    if (editor.hidden || !live()) return;
    currencyMismatch = priceCurrencyChanged();
    for (const check of checks) {
      const problem = check();
      if (problem) {
        showError(check, ...problem);
        focusVisible(problem[0]);
        return;
      }
    }
    clearError();
    form.dataset.draftState = 'dirty';
    reviewed = {capacity_ml: Number(capacity.value), location: shelf.value, purchase_date: date.value || null,
      cost_minor: priceMinor(amount.value, currency.value) || null, currency: currency.value || null};
    describe(get('after'), [
      [target, name], ['Brand', brand], ['Wish ID', wish],
      ...(catalog ? [['Release ID', release], ['Release revision', revision]] : []),
      ['Bottle status', 'Sealed'], ['Capacity', `${reviewed.capacity_ml} mL`], ['Location', reviewed.location || null],
      ['Purchase date', reviewed.purchase_date],
      ['Actual price', reviewed.cost_minor === null ? null : priceLabel(reviewed.cost_minor, reviewed.currency)],
    ]);
    editor.hidden = fields.disabled = true;
    review.hidden = false;
    focusVisible(review.querySelector('h2'));
  });

  edit.addEventListener('click', () => {
    if (!live() || review.hidden || submitted) return;
    reviewed = undefined;
    review.hidden = true;
    editor.hidden = fields.disabled = false;
    focusVisible(capacity);
  });
  save.addEventListener('click', async () => {
    if (!live() || review.hidden || submitted || !reviewed) return;
    submitted = edit.disabled = save.disabled = true;
    form.dataset.draftState = 'saving';
    result.textContent = nativeDesktop ? 'Saving…' : `Saving… Wish ID: ${wish}`;
    focusVisible(result);
    let message = 'Save not confirmed.';
    let check = 'Use Return to collection, then View wishlist';
    let saved = false, rejected = false;
    try {
      const response = await fetch('/owner/wishlist/convert', {
        method: 'POST', mode: 'same-origin', cache: 'no-store', redirect: 'manual',
        // Use the public root so WebKit supplies Origin without a private referrer.
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, confirm: true, wish, draft: catalog ? bottle : draft,
          release, revision, ...reviewed}),
      });
      // The owner route redirects to the collection only after the transaction commits.
      saved = response.type === 'opaqueredirect';
      rejected = nativeDesktop && [403, 404, 409].includes(response.status);
      const recovery = document.documentElement?.dataset?.nativeRecovery;
      if (response.status === 401) {
        message = recovery ?? 'Session expired. Restart Caskhead to sign in.';
        if (recovery != null) check = 'After reopening, use View wishlist';
      } else if (response.status === 403) {
        message = recovery == null ? 'Save not authorized. Check your owner session.' : 'Save not authorized.';
      } else if (nativeDesktop && response.status === 404) {
        message = 'This submission was rejected. The wish or release is unavailable.';
      } else if (nativeDesktop && response.status === 409) {
        message = 'This submission was rejected. The wish may already be converted or the release changed.';
      } else if ([404, 409].includes(response.status)) {
        message = 'The wish or release changed, is unavailable, or was already converted.';
      }
    } catch {
      // A missing response does not prove that the write failed.
    }
    if (!live()) return;
    if (saved) {
      delete form.dataset.draftState;
      if (nativeDesktop) bottleId.textContent = `Saved Bottle ID: ${bottle}`;
      result.textContent = nativeDesktop ? 'Bottle saved.' : `Bottle saved. Wish ID: ${wish}`;
    } else {
      form.dataset.draftState = rejected ? 'dirty' : 'uncertain';
      if (nativeDesktop) {
        stale.hidden = false;
        result.textContent = `${message} Do not resubmit. See the review.`;
      } else {
        result.textContent = `${message} Do not resubmit. ${check} to check this wish ID: ${wish}`;
      }
    }
    // Update the status even in the background, but only reveal it or its return link in the focused document.
    const active = document.activeElement;
    if (document.hasFocus() && active && (active === result || active === result.nextElementSibling)) {
      active.scrollIntoView({block: 'nearest'});
    }
  });
  focusVisible(main.querySelector('h1'));
}
