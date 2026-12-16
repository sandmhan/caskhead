const csrf = document.querySelector('[name=csrf]')?.value;
const encoder = new TextEncoder();
const maxI64 = 9223372036854775807n;
const linkLimit = 16, linkBytes = 2048;
const validId = value => /^[0-9a-f]{32}(?![\s\S])/.test(value);
const validMinor = value => /^(?:0|[1-9][0-9]{0,18})(?![\s\S])/.test(value) && BigInt(value) <= maxI64;
let pageLeft = false;
window.addEventListener('pagehide', () => { pageLeft = true; });
for (const button of document.querySelectorAll('button[data-wish]')) {
  button.addEventListener('click', () => openEditor(button));
  button.hidden = false;
}

function validText(value, max) {
  // Rust's Unicode White_Space differs from JS trim(); reject unpaired surrogates too.
  return value.length <= max && /\P{White_Space}/u.test(value) &&
    !/[\0\uD800-\uDFFF]/u.test(value) && encoder.encode(value).length <= max;
}

function validDate(value) {
  if (value.length !== 10 || !/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(value)) return false;
  const [year, month, day] = value.split('-').map(Number);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  return year > 0 && day > 0 && day <= days[month - 1];
}

const linkLines = value => value === '' ? [] : value.split('\n');
function validLinks(value) {
  if (value.length > linkLimit * (linkBytes + 1) - 1) return false;
  const links = linkLines(value);
  return links.length <= linkLimit && links.every(link => {
    if (link.length > linkBytes || /[\p{White_Space}\p{Cc}\uD800-\uDFFF]/u.test(link) ||
        encoder.encode(link).length > linkBytes) return false;
    // Inspect only the domain's required text shape; do not parse or normalize a URL.
    const scheme = /^https?:\/\//.exec(link);
    if (!scheme) return false;
    const [authority] = link.slice(scheme[0].length).split(/[/?#]/, 1);
    return authority !== '' && !/[@\\]/.test(authority);
  });
}

function describe(list, fields) {
  list.replaceChildren();
  for (const [label, value] of fields) {
    const term = document.createElement('dt'), detail = document.createElement('dd');
    term.textContent = label;
    detail.textContent = value ?? 'Not specified';
    list.append(term, detail);
  }
}

function focusVisible(element) {
  element.focus();
  element.scrollIntoView({block: 'nearest'});
}

function openEditor(button) {
  if (pageLeft || !button.isConnected) return;
  const {wish: release, revision, draft} = button.dataset;
  const catalog = release !== '';
  const card = catalog ? button.closest('li') : null;
  const title = card?.querySelector('h2'), brand = card?.querySelector('p');
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#wish-editor').content);
  document.title = 'Add a wish · Caskhead';
  const get = id => main.querySelector('#' + id);
  const form = main.querySelector('form');
  form.addEventListener('submit', event => event.preventDefault());
  const result = get('result');
  const validTarget = catalog ? validId(release) && validMinor(revision) && revision !== '0' && title && brand
    : revision === undefined || revision === '';
  if (!csrf || !validId(draft) || !validTarget) {
    result.textContent = 'Cannot start this wish. Return to the collection and choose a wish action again.';
    focusVisible(result);
    return;
  }

  const selected = get('selected');
  (selected.closest('p') ?? selected).hidden = !catalog;
  const summary = catalog ? `${title.textContent} · ${brand.textContent} · Release ID: ${release}` : null;
  selected.textContent = summary ?? '';
  const fields = form.querySelector('fieldset');
  fields.hidden = fields.disabled = false;
  get('name-row').hidden = catalog;
  const name = get('name'), priority = get('priority'), amount = get('amount'), currency = get('currency');
  const priceCurrencyChanged = priceCurrencyGuard(amount, currency);
  let currencyMismatch = false;
  name.disabled = catalog;
  const rarity = get('rarity'), date = get('date'), notes = get('notes'), links = get('links');
  const review = get('review'), edit = get('edit'), save = get('save'), error = get('wish-error');
  // Collection CSS sets display on the form itself; hide its wrapper on review.
  const editor = document.createElement('div');
  form.replaceWith(editor);
  editor.append(form);
  focusVisible(main.querySelector('h1'));
  let reviewed, reported;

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
    } else if (reported.link.textContent !== message) {
      reported.link.textContent = message;
    }
  }

  function checkPrice() {
    if (currencyMismatch) return [amount, 'Clear the amount or restore the original currency.'];
    if (!priceAmountValid(amount.value, currency.value)) {
      return [amount, currency.value === 'USD'
        ? 'For USD, use dollars from 0 to 92233720368547758.07 with up to two decimal places and no leading zeros.'
        : 'Use 0 to 9223372036854775807 whole minor units without leading zeros.'];
    }
    if (amount.value !== '' && (!/^[A-Z]{3}$/.test(currency.value) ||
        !Array.from(currency.options).some(option => option.value === currency.value))) {
      return [currency, 'Choose a supported currency for this amount.'];
    }
    if (amount.value === '' && currency.value !== '') {
      return [amount, 'Enter an amount or choose Unknown for currency.'];
    }
  }

  const textCheck = (input, label, max, optional = true) => () => {
    if (!(optional && input.value === '') && !validText(input.value, max)) {
      return [input, `${label}: enter nonblank text up to ${max} UTF-8 bytes${optional ? ', or leave it blank' : ''}.`];
    }
  };
  const checks = [
    ...(catalog ? [] : [textCheck(name, 'Draft name', 512, false)]),
    () => !['low', 'normal', 'high'].includes(priority.value) && [priority, 'Choose low, normal, or high priority.'],
    checkPrice,
    textCheck(rarity, 'Rarity', 512),
    () => (date.validity.badInput || (date.value !== '' && !validDate(date.value))) &&
      [date, 'Enter a real date as YYYY-MM-DD, or leave it blank.'],
    textCheck(notes, 'Notes', 16 * 1024),
    () => !validLinks(links.value) && [links, 'Use up to 16 references of at most 2048 UTF-8 bytes each. ' +
      'Start each line with http:// or https:// and a host; no credentials, backslashes in the host, spaces, or empty lines.'],
  ];

  function updateDraft({target}) {
    if (editor.hidden || pageLeft) return;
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
  form.addEventListener('submit', () => {
    if (editor.hidden || pageLeft) return;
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
    // Read textarea values directly: form serialization can turn LF into CRLF.
    reviewed = {
      name: catalog ? null : name.value, release: catalog ? release : null, revision: catalog ? revision : null,
      priority: priority.value, target_minor: priceMinor(amount.value, currency.value) || null,
      currency: currency.value || null,
      rarity: rarity.value || null, date: date.value || null, notes: notes.value || null, links: linkLines(links.value),
    };
    describe(get('after'), [
      [catalog ? 'Catalog release' : 'Draft name', summary ?? reviewed.name],
      ['Priority', reviewed.priority],
      ['Target price', reviewed.target_minor === null ? 'Unknown' : priceLabel(reviewed.target_minor, reviewed.currency)],
      ['Rarity', reviewed.rarity], ['Date', reviewed.date], ['Notes', reviewed.notes],
      ...(reviewed.links.length ? reviewed.links.map(link => ['Manual reference', link]) : [['Manual references', 'None']]),
    ]);
    editor.hidden = fields.disabled = true;
    review.hidden = false;
    focusVisible(review.querySelector('h2'));
  });

  edit.addEventListener('click', () => {
    if (pageLeft || review.hidden || edit.disabled) return;
    reviewed = undefined;
    review.hidden = true;
    editor.hidden = fields.disabled = false;
    focusVisible(catalog ? priority : name);
  });
  save.addEventListener('click', async () => {
    if (pageLeft || review.hidden || save.disabled || !reviewed) return;
    edit.disabled = save.disabled = true;
    form.dataset.draftState = 'saving';
    const page = document.documentElement?.dataset;
    const native = page?.nativeDesktop !== undefined;
    if (native) {
      get('wish-id-label').textContent = 'Proposed Wish ID:';
      get('wish-id').textContent = draft;
      get('wish-identity').hidden = false;
    }
    result.textContent = native ? 'Saving…' : `Saving… Wish ID: ${draft}`;
    focusVisible(result);
    let response;
    try {
      response = await fetch(form.action, {
        method: 'POST', mode: 'same-origin', cache: 'no-store', redirect: 'manual',
        // As in tasting entry, use the public root for WebKit's Origin header.
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, confirm: true, draft, ...reviewed}),
      });
    } catch {
      // A missing response does not prove a failed write.
    }
    // The native departure guard can accept Leave page before pagehide.
    if (pageLeft || !result.isConnected || (native && form.dataset.leaveRequested === 'true')) return;
    // The owner endpoint redirects to the collection only after saving.
    const saved = response?.type === 'opaqueredirect';
    const status = response?.status;
    const conflict = status === 404 || status === 409;
    // A rejected proposal can be discarded; only an uncertain write needs Leave page.
    if (saved) delete form.dataset.draftState;
    else form.dataset.draftState = native && (conflict || status === 403) ? 'dirty' : 'uncertain';
    if (native) {
      if (saved) {
        get('wish-id-label').textContent = 'Saved Wish ID:';
        result.textContent = 'Wish saved.';
      } else {
        if (catalog && conflict) get('wish-release-warning').hidden = false;
        get('wish-readback').hidden = false;
        let outcome = 'Save not confirmed.';
        if (status === 401) outcome = page.nativeRecovery ?? 'Desktop disconnected. Close this window and reopen Caskhead.';
        else if (status === 403) outcome = 'Save not authorized.';
        else if (conflict) outcome = 'This submission was rejected.';
        result.textContent = `${outcome} Do not resubmit. See the review.`;
      }
    } else {
      const keepId = `Do not resubmit. Use Return to collection, then View wishlist to check this wish ID: ${draft}`;
      if (saved) result.textContent = `Wish saved. Wish ID: ${draft}`;
      else if (conflict) result.textContent = `The release changed, is unavailable, or this wish was already saved. ${keepId}`;
      else if (status === 401) result.textContent = `Session expired. Restart Caskhead to sign in. ${keepId}`;
      else result.textContent = `Save not confirmed. ${keepId}`;
    }
    // Update the status even in the background, but only reveal it or its return link in the focused document.
    const active = document.activeElement;
    if (document.hasFocus() && active && (active === result || active === result.nextElementSibling)) {
      active.scrollIntoView({block: 'nearest'});
    }
  });
}
