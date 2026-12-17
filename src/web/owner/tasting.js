const csrf = document.querySelector('[name=csrf]').value;
let pageLeft = false;
window.addEventListener('pagehide', () => { pageLeft = true; });
for (const button of document.querySelectorAll('button[data-tasting]')) {
  button.addEventListener('click', () => openEditor(button));
}

const encoder = new TextEncoder();
const observationLimit = 16 * 1024;
const tagLimit = 32, tagBytes = 64;
// Match Rust's Unicode White_Space, not JS trim() (e.g. NEL and BOM differ).
const trim = value => value.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '');
function validText(value, max) {
  // Lone surrogates aren't Unicode scalar values and can't round-trip as Rust strings.
  return value.length <= max && trim(value) && !/[\0\uD800-\uDFFF]/u.test(value) && encoder.encode(value).length <= max;
}

function validDate(value) {
  if (value.length !== 10 || !/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(value)) return false;
  const [year, month, day] = value.split('-').map(Number);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const days = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  return year > 0 && day > 0 && day <= days[month - 1];
}

// Remove redundant leading zeroes so an exact decimal never needs a numeric
// conversion or sends arbitrarily many bytes. Keep the fractional digit if present.
const ratingValue = value => value.replace(/^0+(?=[0-9])/, '');
const validRating = value => /^(?:[0-9](?:\.[0-9])?|10(?:\.0)?)(?![\s\S])/.test(ratingValue(value));
const normalizeTag = value => trim(value).replace(/[A-Z]/g, char => char.toLowerCase());

// UTF-8 lexical order used by the domain is code-point order, not UTF-16 order.
function compareTags(a, b) {
  for (let i = 0; i < Math.min(a.length, b.length);) {
    const point = a.codePointAt(i), other = b.codePointAt(i);
    if (point !== other) return point - other;
    i += point > 0xffff ? 2 : 1;
  }
  return a.length - b.length;
}

function describe(list, fields, tags) {
  list.replaceChildren();
  function pair(label, value) {
    const term = document.createElement('dt'), detail = document.createElement('dd');
    term.textContent = label;
    detail.textContent = value;
    list.append(term, detail);
  }
  for (const [label, value] of fields) pair(label, value ?? 'Not specified');
  if (!tags.length) pair('Flavor tags', 'None');
  for (const tag of tags) pair('Flavor tag', tag);
}

// A browser may consider a partially clipped control visible after focus().
function focusVisible(element) {
  element.focus();
  element.scrollIntoView({block: 'nearest'});
}

function openEditor(button) {
  if (pageLeft || !button.isConnected) return;
  const {tasting: bottle, revision, draft} = button.dataset;
  const card = button.closest('li');
  const releaseId = card.querySelector('[id^="release-"] .bottle-id');
  const details = [...card.querySelectorAll('h2, p')].filter(el => el !== releaseId).map(el => el.textContent);
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#tasting-editor').content);
  document.title = 'Add a tasting · Caskhead';
  const get = id => main.querySelector('#' + id);
  get('selected').textContent = details.join(' · ');
  get('release-id').textContent = releaseId?.textContent ?? '';
  focusVisible(main.querySelector('h1'));

  const form = main.querySelector('form');
  const fields = form.querySelector('fieldset');
  fields.hidden = fields.disabled = false;
  // Collection CSS sets display on the form itself; hide its wrapper on review.
  const editor = document.createElement('div');
  form.replaceWith(editor);
  editor.append(form);
  const date = get('date'), rating = get('rating');
  const observations = [['Nose', get('nose')], ['Palate', get('palate')], ['Finish', get('finish')], ['Notes', get('notes')]];
  const tags = get('tags'), add = get('add-tag');
  const review = get('review'), edit = get('edit'), save = get('save');
  const error = get('tasting-error'), result = get('result');
  let reviewed, reported, serial = 0;

  function clearError() {
    if (!reported) return;
    const {input, hint} = reported;
    input.removeAttribute('aria-invalid');
    if (hint === null) input.removeAttribute('aria-describedby');
    else input.setAttribute('aria-describedby', hint);
    error.replaceChildren();
    reported = undefined;
  }
  function showError(input, invalid, message) {
    if (reported?.input !== input) {
      clearError();
      const hint = input.getAttribute('aria-describedby');
      const link = document.createElement('a');
      link.href = '#' + input.id;
      link.textContent = message;
      link.addEventListener('click', event => { event.preventDefault(); focusVisible(input); });
      error.replaceChildren(link);
      input.setAttribute('aria-invalid', 'true');
      input.setAttribute('aria-describedby', hint ? `${hint} ${error.id}` : error.id);
      reported = {input, hint, invalid};
    }
    focusVisible(input);
  }
  const markDirty = () => { if (!editor.hidden && !pageLeft) form.dataset.draftState = 'dirty'; };
  form.addEventListener('input', ({target}) => {
    markDirty();
    if (reported?.input === target && !reported.invalid(target.value)) clearError();
  });
  form.addEventListener('change', markDirty);

  add.addEventListener('click', () => {
    if (editor.hidden || pageLeft || tags.childElementCount >= tagLimit) return;
    markDirty();
    const number = ++serial;
    const row = document.createElement('div');
    const label = document.createElement('label'), input = document.createElement('textarea');
    input.id = `tasting-tag-${number}`;
    input.rows = 2;
    label.htmlFor = input.id;
    label.textContent = `Flavor tag ${number}`;
    const remove = document.createElement('button');
    remove.type = 'button';
    remove.textContent = `Remove flavor tag ${number}`;
    remove.addEventListener('click', () => {
      if (editor.hidden) return;
      const next = row.nextElementSibling?.querySelector('textarea');
      if (reported?.input === input) clearError();
      row.remove();
      add.disabled = false;
      focusVisible(next || add);
    });
    row.append(label, input, remove);
    tags.append(row);
    add.disabled = tags.childElementCount >= tagLimit;
    focusVisible(input);
  });

  form.addEventListener('submit', event => {
    event.preventDefault();
    if (editor.hidden || pageLeft) return;
    const tagInputs = [...tags.querySelectorAll('textarea')];
    const checks = [
      [date, value => !validDate(value), 'Enter a real tasting date as YYYY-MM-DD.'],
      [rating, value => value !== '' && !validRating(value), 'Enter a rating from 0 to 10 with at most one decimal place, or leave it blank.'],
      ...observations.map(([label, input]) => [input, value => value !== '' && !validText(value, observationLimit),
        `${label}: enter nonblank text up to 16 KiB (16,384 UTF-8 bytes), or leave it blank.`]),
      ...tagInputs.map(input => [input, value => !validText(value, tagBytes), 'Enter a flavor tag up to 64 UTF-8 bytes or remove the row.']),
    ];
    for (const [input, invalid, message] of checks) {
      if (invalid(input.value)) return showError(input, invalid, message);
    }
    clearError();
    form.dataset.draftState = 'dirty';
    reviewed = {
      date: date.value, rating: ratingValue(rating.value) || null,
      tags: [...new Set(tagInputs.map(input => normalizeTag(input.value)))].sort(compareTags),
    };
    // Read textarea values directly: form serialization may turn LF into CRLF.
    for (const [, input] of observations) reviewed[input.id] = input.value || null;
    describe(get('after'), [
      ['Date', reviewed.date], ['Rating', reviewed.rating],
      ...observations.map(([label, input]) => [label, reviewed[input.id]]),
    ], reviewed.tags);
    editor.hidden = true;
    review.hidden = false;
    focusVisible(review.querySelector('h2'));
  });

  edit.addEventListener('click', () => {
    if (pageLeft || review.hidden || edit.disabled) return;
    reviewed = undefined;
    review.hidden = true;
    editor.hidden = false;
    focusVisible(date);
  });
  save.addEventListener('click', async () => {
    if (pageLeft || review.hidden || save.disabled || !reviewed) return;
    save.disabled = edit.disabled = true;
    form.dataset.draftState = 'saving';
    const page = document.documentElement?.dataset;
    const native = page?.nativeDesktop !== undefined;
    const readback = get('tasting-readback');
    const bottleId = get('tasting-readback-bottle'), tastingId = get('tasting-readback-id');
    if (native) {
      // Show the exact submitted IDs in the locked review, not in the live status.
      bottleId.textContent = bottle;
      tastingId.textContent = draft;
      readback.hidden = false;
    }
    result.textContent = 'Saving…';
    focusVisible(result);
    const checkHistory = native
      ? 'Do not resubmit. See the review for how to check Tasting history.'
      : `Do not resubmit. Keep this tasting ID and check Tasting history on the bottle card: ${draft}`;
    let message = `Save not confirmed. ${checkHistory}`;
    let saved = false;
    try {
      const response = await fetch(form.action, {
        method: 'POST', mode: 'same-origin', cache: 'no-store', redirect: 'manual',
        // Use only the public root so WebKit sends Origin without exposing the private URL.
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, confirm: true, draft, bottle, revision, ...reviewed}),
      });
      if (response.type === 'opaqueredirect') {
        saved = true;
        message = 'Tasting saved.';
      } else if ([404, 409].includes(response.status)) {
        message = `The bottle changed, is unavailable, or this tasting was already saved. ${checkHistory}`;
      } else if (response.status === 401) {
        message = page?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.';
        if (native) message += ` ${checkHistory}`;
      }
    } catch {
      // A lost response does not establish that the write failed. Never retry it here.
    }
    // The departure guard sets leaveRequested before navigation can fire pagehide.
    if (pageLeft || form.dataset.leaveRequested === 'true' || !result.isConnected) return;
    if (saved) {
      delete form.dataset.draftState;
      if (native) {
        readback.hidden = true;
        bottleId.textContent = tastingId.textContent = '';
      }
    } else {
      form.dataset.draftState = 'uncertain';
      if (native) {
        get('selected-label').textContent = 'Bottle when opened (may be out of date):';
        get('tasting-readback-help').hidden = false;
      }
    }
    result.textContent = message;
    // Recovery details and status can shift focus targets; never scroll an inactive page.
    const active = document.activeElement;
    if (document.hasFocus() && document.visibilityState === 'visible' && active &&
        (active === result || active === result.nextElementSibling)) {
      active.scrollIntoView({block: 'nearest'});
    }
  });
}
