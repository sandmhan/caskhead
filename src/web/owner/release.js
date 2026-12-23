const csrf = document.querySelector('[name=csrf]').value;
for (const button of document.querySelectorAll('button[data-shared]')) {
  button.addEventListener('click', () => openRelease(button));
}

function display(key, value) {
  if (key !== 'abv_bp' || !value) return value;
  const digits = value.padStart(3, '0');
  return digits.slice(0, -2) + '.' + digits.slice(-2);
}

async function openRelease(button) {
  const {shared: release, revision} = button.dataset;
  const card = button.closest('li');
  const cardText = selector => [...card.querySelectorAll(selector)].map(el => el.textContent).join(' · ');
  const selected = cardText('[id^="release-"] > h2, [id^="release-"] > p');
  const source = cardText('[id^="details-"] > p');
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#release-editor').content);
  document.title = 'Edit shared release · Caskhead';
  const get = id => main.querySelector('#' + id);
  get('selected').textContent = selected;
  get('release-reference').textContent = source;
  const heading = main.querySelector('h1');
  heading.focus();
  // If the owner left the heading, even returning via Skip is deliberate navigation.
  let leftHeading = false;
  heading.addEventListener('blur', () => { leftHeading = true; }, {once: true});
  const form = main.querySelector('form');
  const fields = form.querySelector('fieldset');
  const inputs = [...fields.querySelectorAll('textarea, input')];
  const review = get('review'), save = get('save'), edit = get('edit');
  const result = get('result'), error = get('release-error');
  const live = () => form.isConnected;
  function loadFailed(message) {
    if (!live()) return;
    result.textContent = message;
    if (!leftHeading && document.hasFocus() && document.activeElement === heading) {
      result.focus();
      result.scrollIntoView({block: 'nearest'});
    }
  }
  const nativeDesktop = document.documentElement?.hasAttribute?.('data-native-desktop');
  const expired = document.documentElement?.dataset?.nativeRecovery ??
    'Session expired. Restart Caskhead to sign in.';
  const changed = 'Release or purchase count changed. Return to the collection and review again.';
  const options = {mode: 'same-origin', cache: 'no-store'};
  const initial = {};
  let original;
  try {
    const response = await fetch(form.action, {...options, redirect: 'error', headers: {
      'X-Caskhead-Csrf': csrf, 'X-Caskhead-Release': release, 'X-Caskhead-Revision': revision,
    }});
    if (!live()) return;
    if (response.status !== 200) {
      if (response.status === 401) loadFailed(expired);
      else if ([404, 409].includes(response.status)) loadFailed(changed);
      else throw new Error();
      return;
    }
    original = await response.json();
    if (!live()) return;
    if (typeof original.purchases !== 'string' || !/^[1-9]\d*$/.test(original.purchases)) throw new Error();
    for (const input of inputs) {
      const value = original[input.id];
      if (typeof value !== 'string') throw new Error();
      input.value = display(input.id, value);
      initial[input.id] = input.value;
    }
  } catch {
    loadFailed('Cannot load this release. Return to the collection to try again.');
    return;
  }
  const {purchases} = original;
  const reviewTitle = review.querySelector('h2');
  const impact = get('impact'), confirmImpact = get('confirm-impact');
  impact.textContent = `Purchases affected: ${purchases}. Changes apply to every bottle of this release, including archived and filtered-out bottles.`;
  confirmImpact.textContent = impact.textContent;
  function labelEarlierReview(title, proposalLabel) {
    reviewTitle.textContent = title;
    reviewTitle.setAttribute('aria-describedby', confirmImpact.id);
    impact.hidden = true;
    confirmImpact.textContent = `Purchases when opened: ${purchases} (may be out of date).`;
    get('before-title').textContent = 'When opened (may be out of date)';
    get('after-title').textContent = proposalLabel;
  }
  function describe(list, values) {
    list.replaceChildren();
    for (const input of inputs) {
      const term = document.createElement('dt');
      const description = document.createElement('dd');
      term.textContent = input.labels[0].textContent;
      description.textContent = display(input.id, values[input.id]) || 'Unknown';
      list.append(term, description);
    }
  }
  let errorHint;
  function invalid(input, message) {
    function focusInvalid() {
      input.focus();
      error.scrollIntoView({block: 'nearest'});
      input.scrollIntoView({block: 'nearest'});
    }
    const link = document.createElement('a');
    link.href = '#' + input.id;
    link.textContent = input.labels[0].textContent + ': ' + message;
    link.addEventListener('click', event => { event.preventDefault(); focusInvalid(); });
    input.after(error);
    error.replaceChildren(link);
    errorHint = input.getAttribute('aria-describedby');
    input.setAttribute('aria-invalid', 'true');
    input.setAttribute('aria-describedby', errorHint ? `${errorHint} ${error.id}` : error.id);
    focusInvalid();
  }
  function clearError() {
    const field = fields.querySelector('[aria-invalid]');
    if (field) {
      field.removeAttribute('aria-invalid');
      if (errorHint === null) field.removeAttribute('aria-describedby');
      else field.setAttribute('aria-describedby', errorHint);
    }
    error.replaceChildren();
  }
  function readInput(input) {
    const {id, value} = input;
    if (id === 'abv_bp' && value) {
      // Convert decimal digits directly, without floating-point rounding.
      const parts = /^(0|[1-9]\d{0,2})(?:\.(\d{1,2}))?$/.exec(value);
      const points = parts && Number(parts[1] + (parts[2] || '').padEnd(2, '0'));
      if (!parts || points > 10000) return {message: 'Enter 0 to 100 with up to two decimal places, e.g. 45.25.'};
      return {value: String(points)};
    }
    if ((id === 'age_years' || id === 'release_year') && value) {
      const [min, max] = id === 'age_years' ? [0, 65535] : [1, 9999];
      if (!/^(0|[1-9]\d{0,4})$/.test(value) || Number(value) < min || Number(value) > max) {
        return {message: `Enter a whole number from ${min} to ${max} without leading zeros.`};
      }
      return {value};
    }
    // Preserve stored CRLF on untouched textareas, even after review and re-edit.
    const text = value === initial[id] ? original[id] : value;
    const limit = id === 'notes' ? 16384 : 512;
    // Rust trim uses Unicode White_Space, and TextEncoder would replace lone surrogates.
    if ((text || input.required) && (text.length > limit || !/\P{White_Space}/u.test(text) ||
        /[\0\uD800-\uDFFF]/u.test(text) || new TextEncoder().encode(text).length > limit)) {
      return {message: `Enter valid text up to ${limit} UTF-8 bytes, not just whitespace.`};
    }
    return {value: text};
  }
  let draft;
  function draftChanged({target}) {
    if (!live() || fields.disabled || !inputs.includes(target) || target.disabled) return;
    // The Collection page's delegated guard reads the mounted form's state.
    form.dataset.draftState = 'dirty';
    if (target.hasAttribute('aria-invalid') && !readInput(target).message) clearError();
  }
  get('kind-suggestions')?.addEventListener('click', ({target}) => {
    const value = target.dataset?.category;
    if (!value || !live() || fields.disabled) return;
    const kind = get('kind');
    kind.value = value;
    draftChanged({target: kind});
    kind.focus();
  });
  form.addEventListener('input', draftChanged);
  form.addEventListener('change', draftChanged);
  form.addEventListener('submit', event => {
    event.preventDefault();
    if (!live() || fields.disabled) return;
    clearError();
    const values = {};
    for (const input of inputs) {
      const {value, message} = readInput(input);
      if (message) return invalid(input, message);
      values[input.id] = value;
    }
    draft = values;
    describe(get('before'), original);
    describe(get('after'), draft);
    form.dataset.draftState = 'dirty';
    fields.disabled = fields.hidden = true;
    review.hidden = false;
    reviewTitle.focus({preventScroll: true});
    reviewTitle.scrollIntoView({block: 'nearest'});
  });
  edit.addEventListener('click', () => {
    if (!live() || edit.disabled || review.hidden) return;
    review.hidden = true;
    fields.disabled = fields.hidden = false;
    get('name').focus();
  });
  save.addEventListener('click', async () => {
    if (!live() || save.disabled || review.hidden) return;
    edit.disabled = save.disabled = true;
    form.dataset.draftState = 'saving';
    result.textContent = 'Saving…';
    result.focus();
    let response;
    try {
      response = await fetch(form.action, {...options, method: 'POST', redirect: 'manual',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({...draft, csrf, release, revision, purchases, confirm: true}),
      });
    } catch {
      // A missing response does not prove the write failed.
    }
    // The shared link guard records an explicit departure before pagehide.
    if (!live() || form.dataset.leaveRequested === 'true') return;
    const status = response?.status;
    let message;
    // The owner route redirects only after the release change commits.
    if (response?.type === 'opaqueredirect') {
      delete form.dataset.draftState;
      message = 'Release saved. Return to the collection and clear filters if needed.';
    } else if (status === 409 && nativeDesktop) {
      form.dataset.draftState = 'dirty';
      labelEarlierReview('Stale shared release review', 'Proposed (not saved)');
      message = 'Release or purchase count changed. Your proposal was not saved. Keep this review open. ' +
        'Check the same Release ID and purchase count in a fresh Caskhead window on the same collection.';
    } else {
      form.dataset.draftState = 'uncertain';
      if (status === 401) message = expired;
      else if (status === 404 || status === 409) message = changed;
      else if (nativeDesktop) {
        labelEarlierReview('Shared release save not confirmed', 'Proposed (save not confirmed)');
        message = 'Save not confirmed. It may have succeeded. Keep this review open. Do not resubmit. ' +
          'Check the saved details and purchase count for the same Release ID in a fresh Caskhead window on the same collection.';
      } else {
        message = 'Save not confirmed. Return to the collection, clear filters and check the release before editing again.';
      }
    }
    result.textContent = message;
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
