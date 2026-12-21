const csrf = document.querySelector('[name=csrf]').value;
for (const button of document.querySelectorAll('button[data-purchase]')) {
  button.addEventListener('click', () => purchase(button));
}

function describe(list, details) {
  list.replaceChildren();
  const price = details.cost_minor && priceLabel(details.cost_minor, details.currency);
  for (const [name, value] of [['Purchase date', details.purchase_date], ['Price', price], ['Location', details.location]]) {
    const term = document.createElement('dt');
    const description = document.createElement('dd');
    term.textContent = name;
    description.textContent = value || 'Unknown';
    list.append(term, description);
  }
}

async function purchase(button) {
  const {purchase: bottle, revision} = button.dataset;
  const card = button.closest('li');
  const releaseId = card.querySelector('[id^="release-"] .bottle-id');
  const [name, brand, contents, bottleId, shelfLabel] = [...card.querySelectorAll('h2, p')]
    .filter(el => el !== releaseId).map(el => el.textContent);
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#purchase-editor').content);
  document.title = 'Edit purchase · Caskhead';
  const get = id => main.querySelector('#' + id);
  get('selected').textContent = name;
  get('purchase-context').textContent = `${brand} · ${contents}`;
  get('purchase-location').textContent = shelfLabel;
  get('purchase-bottle-id').textContent = bottleId;
  get('purchase-release-id').textContent = releaseId?.textContent ?? '';
  const heading = get('purchase-title');
  heading.focus();
  // If the owner left the heading, even returning via Skip is deliberate navigation.
  let leftHeading = false;
  heading.addEventListener('blur', () => { leftHeading = true; }, {once: true});
  const form = main.querySelector('form');
  const fields = form.querySelector('fieldset');
  const date = get('purchased'), amount = get('amount'), currency = get('currency'), shelf = get('shelf');
  const review = get('review'), save = get('save'), edit = get('edit');
  const result = get('result'), error = get('purchase-error');
  const page = document.documentElement?.dataset;
  const nativeDesktop = page?.nativeDesktop !== undefined;
  const expired = page?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.';
  const changed = 'Bottle changed or unavailable. Return to the collection and check the current bottle.';
  const options = {mode: 'same-origin', cache: 'no-store'};
  function loadFailed(message) {
    if (!form.isConnected) return;
    result.textContent = message;
    if (!leftHeading && document.hasFocus() && document.activeElement === heading) {
      result.focus();
      result.scrollIntoView({block: 'nearest'});
    }
  }
  let original;
  try {
    const response = await fetch(form.action, {...options, redirect: 'error', headers: {
      'X-Caskhead-Csrf': csrf, 'X-Caskhead-Bottle': bottle, 'X-Caskhead-Revision': revision,
    }});
    // history.js detaches the editor on page exit, including while reading the body.
    if (!form.isConnected) return;
    if (response.status !== 200) {
      if (response.status === 401) loadFailed(expired);
      else if ([404, 409].includes(response.status)) loadFailed(changed);
      else throw new Error();
      return;
    }
    original = await response.json();
    if (!form.isConnected) return;
    if (![original.purchase_date, original.cost_minor, original.currency, original.location].every(v => typeof v === 'string')) throw new Error();
    date.value = original.purchase_date;
    amount.value = priceInput(original.cost_minor, original.currency);
    currency.value = original.currency;
    shelf.value = original.location;
    if (currency.value !== original.currency) throw new Error();
  } catch {
    loadFailed('Cannot load this purchase. Return to the collection to try again.');
    return;
  }
  // Textareas normalize line endings. Preserve the stored bytes on unrelated edits.
  const initialShelf = shelf.value;
  let draft, reported;
  function focusInvalid(input) {
    input.focus();
    error.scrollIntoView({block: 'nearest'});
    input.scrollIntoView({block: 'nearest'});
  }
  function showError(check, input, message) {
    if (reported?.input === input) {
      if (reported.link.textContent !== message) reported.link.textContent = message;
      return;
    }
    clearError();
    input.after(error);
    const link = document.createElement('a');
    link.href = '#' + input.id;
    link.textContent = message;
    link.addEventListener('click', event => { event.preventDefault(); focusInvalid(input); });
    error.replaceChildren(link);
    input.setAttribute('aria-invalid', 'true');
    input.setAttribute('aria-describedby', input === amount ? `price-help ${error.id}` : error.id);
    reported = {check, input, link};
  }
  function clearError() {
    if (!reported) return;
    const {input} = reported;
    input.removeAttribute('aria-invalid');
    if (input === amount) input.setAttribute('aria-describedby', 'price-help');
    else input.removeAttribute('aria-describedby');
    error.replaceChildren();
    reported = undefined;
  }
  function checkDate() {
    const day = date.value;
    if (day && (!/^\d{4}-\d{2}-\d{2}$/.test(day) || day.startsWith('0000') ||
        !Number.isFinite(Date.parse(day)) || new Date(day).toISOString().slice(0, 10) !== day)) {
      return [date, 'Enter a real date as YYYY-MM-DD or leave it blank.'];
    }
  }
  const currencyMismatch = priceCurrencyGuard(amount, currency);
  function checkPrice() {
    const price = amount.value;
    const mismatch = currencyMismatch();
    if (mismatch && currency.value) return [currency, 'Clear the amount or restore the original currency.'];
    if (!priceAmountValid(price, currency.value)) {
      return [amount, currency.value === 'USD'
        ? 'Enter dollars with up to two decimal places, from 0 to 92233720368547758.07, without leading zeros.'
        : 'Use 0 to 9223372036854775807 whole minor units without leading zeros.'];
    }
    if (price && !currency.value) return [currency, 'Choose a currency for this price.'];
    if (!price && currency.value) return [amount, 'Enter a price or choose Unknown for currency.'];
  }
  const shelfValue = () => shelf.value === initialShelf ? original.location : shelf.value;
  function checkShelf() {
    const location = shelfValue();
    if (!location) return;
    // Rust trim() uses Unicode White_Space: NEL counts as whitespace, BOM does not.
    if (location.length > 512 || !/\P{White_Space}/u.test(location) || new TextEncoder().encode(location).length > 512) {
      return [shelf, 'Enter a location up to 512 UTF-8 bytes, not just whitespace, or leave it blank.'];
    }
    // TextEncoder replaces lone surrogates, which cannot be represented in a Rust string.
    if (/[\0\uD800-\uDFFF]/u.test(location)) {
      return [shelf, 'Retype the location to remove invalid characters, or leave it blank.'];
    }
  }
  function onEdit({target}) {
    if (!form.isConnected || fields.disabled) return;
    form.dataset.draftState = 'dirty';
    if (target === amount || target === currency) currencyMismatch();
    // Only recheck what was reported. Price and currency can correct each other.
    if (!reported) return;
    const {check, input} = reported;
    if (target !== input && !(check === checkPrice && (target === amount || target === currency))) return;
    const problem = check();
    if (problem) showError(check, ...problem);
    else clearError();
  }
  form.addEventListener('input', onEdit);
  form.addEventListener('change', onEdit);
  form.addEventListener('submit', event => {
    event.preventDefault();
    if (!form.isConnected || fields.disabled) return;
    for (const check of [checkDate, checkPrice, checkShelf]) {
      const problem = check();
      if (problem) {
        const [input, message] = problem;
        showError(check, input, message);
        focusInvalid(input);
        return;
      }
    }
    clearError();
    draft = {purchase_date: date.value, cost_minor: priceMinor(amount.value, currency.value),
      currency: currency.value, location: shelfValue()};
    form.dataset.draftState = 'dirty';
    describe(get('before'), original);
    describe(get('after'), draft);
    fields.disabled = fields.hidden = true;
    review.hidden = false;
    const title = get('purchase-review-title');
    title.focus({preventScroll: true});
    title.scrollIntoView({block: 'nearest'});
  });
  edit.addEventListener('click', () => {
    if (!form.isConnected || edit.disabled) return;
    review.hidden = true;
    fields.disabled = fields.hidden = false;
    date.focus();
  });
  save.addEventListener('click', async () => {
    if (!form.isConnected || save.disabled || review.hidden) return;
    form.dataset.draftState = 'saving';
    edit.disabled = save.disabled = true;
    result.textContent = 'Saving…';
    result.focus();
    let response;
    try {
      response = await fetch(form.action, {...options, method: 'POST', redirect: 'manual',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({...draft, csrf, bottle, revision, confirm: true}),
      });
    } catch {
      // Without a reply we cannot tell whether the write committed.
    }
    // The native departure guard can accept Leave page before pagehide detaches the editor.
    if (!form.isConnected || (nativeDesktop && form.dataset.leaveRequested === 'true')) return;
    if (response?.type === 'opaqueredirect') {
      delete form.dataset.draftState;
      result.textContent = 'Purchase saved. Return to the collection and clear filters if needed.';
    } else if (response?.status === 409 && nativeDesktop) {
      // A conflict rejected the write, but the proposed values still need departure protection.
      form.dataset.draftState = 'dirty';
      get('purchase-current-title').textContent = 'When opened (may be out of date)';
      get('purchase-proposed-title').textContent = 'Proposed (not saved)';
      result.textContent = 'This bottle changed or was archived. Your changes were not saved. ' +
        'Keep this review open. Check the same Bottle ID in a fresh Caskhead window on the same collection.';
    } else {
      form.dataset.draftState = 'uncertain';
      if ([404, 409].includes(response?.status)) result.textContent = changed;
      else if (response?.status === 401) result.textContent = expired;
      else if (nativeDesktop) {
        get('purchase-current-title').textContent = 'When opened (may be out of date)';
        result.textContent = 'Save not confirmed. It may have succeeded. Do not resubmit. Keep this review open. ' +
          'Compare purchase details for the same Bottle ID in a fresh Caskhead window on the same collection.';
      } else {
        result.textContent = 'Save not confirmed. Return to the collection, clear filters and check the purchase before editing again.';
      }
    }
    // A longer message can push the focused return link below the viewport.
    const active = document.activeElement;
    if (result.isConnected && document.hasFocus() && active &&
        (active === result || active === result.nextElementSibling)) {
      active.scrollIntoView({block: 'nearest'});
    }
  });
  result.textContent = '';
  fields.disabled = fields.hidden = false;
}
