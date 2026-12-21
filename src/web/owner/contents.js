const csrf = document.querySelector('[name=csrf]').value;
let pageLeft = false;
window.addEventListener('pagehide', () => { pageLeft = true; });
for (const button of document.querySelectorAll('button[data-contents]')) {
  button.addEventListener('click', () => correct(button));
}

// Mirror the server-rendered collection readout. Reserve 0% and 100% for exact endpoints.
function fillPercent(amount, full) {
  const scaled = amount * 100;
  if (amount > 0 && scaled < full) return 'under 1%';
  if (amount < full && scaled > 99 * full) return 'over 99%';
  return `${Math.round(scaled / full)}%`;
}

function remainingText(amount, full) {
  return `${amount} of ${full} mL remaining (${fillPercent(amount, full)})`;
}

function correct(button) {
  const {contents: bottle, revision, status, capacity, remaining} = button.dataset;
  const card = button.closest('li');
  const releaseId = card.querySelector('[id^="release-"]')?.querySelector('.bottle-id');
  const details = [...card.querySelectorAll('h2, p')].filter(el => el !== releaseId).map(el => el.textContent);
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#contents').content);
  document.title = 'Edit contents · Caskhead';
  main.querySelector('#current-bottle').textContent = details.join(' · ');
  main.querySelector('#contents-release-id').textContent = releaseId?.textContent ?? '';
  const form = main.querySelector('form');
  const fields = form.querySelector('fieldset');
  const size = fields.querySelector('#capacity');
  const left = fields.querySelector('#remaining');
  const fill = fields.querySelector('#fill-level');
  const summary = fields.querySelector('#remaining-summary');
  const state = fields.querySelector('#state');
  size.value = capacity;
  left.value = remaining;
  state.value = status;
  const error = form.querySelector('#contents-error');
  const review = main.querySelector('#review');
  const reviewTitle = review.querySelector('#contents-review-title');
  const edit = review.querySelector('#edit');
  const save = review.querySelector('#save');
  const result = main.querySelector('#result');
  syncRemaining();
  main.querySelector('#contents-title').focus();
  let draft;
  const editorIsLive = () => !pageLeft && form.isConnected && result.isConnected;

  function revealError(input) {
    input.focus({preventScroll: true});
    error.scrollIntoView({block: 'nearest'});
    // Keep the focused field visible if the wrapped warning and field don't fit together.
    input.scrollIntoView({block: 'nearest'});
  }

  function invalid(input, message) {
    if (input.nextElementSibling !== error) input.after(error);
    const link = document.createElement('a');
    link.href = '#' + input.id;
    link.textContent = message;
    link.addEventListener('click', event => { event.preventDefault(); revealError(input); });
    error.replaceChildren(link);
    input.setAttribute('aria-invalid', 'true');
    input.setAttribute('aria-describedby', error.id);
    revealError(input);
  }

  function clearError() {
    const field = fields.querySelector('[aria-invalid]');
    field?.removeAttribute('aria-invalid');
    field?.removeAttribute('aria-describedby');
    error.replaceChildren();
  }
  function capacityValue() {
    const full = Number(size.value);
    return /^[1-9][0-9]{0,9}$/.test(size.value) && full <= 4294967295 ? full : null;
  }
  function remainingValue(full) {
    const amount = Number(left.value);
    return /^(0|[1-9][0-9]{0,9})$/.test(left.value) && amount <= full ? amount : null;
  }
  function syncRemaining(fromSlider = false) {
    const full = capacityValue();
    fill.disabled = full === null;
    if (full === null) {
      fill.removeAttribute('aria-valuetext');
      summary.textContent = 'Enter a valid capacity to use the slider.';
      return;
    }
    if (fromSlider) left.value = String(Math.round(full * Number(fill.value) / 100));
    const amount = remainingValue(full);
    if (amount === null) {
      fill.removeAttribute('aria-valuetext');
      summary.textContent = `Enter 0 to ${full} whole mL or use the slider.`;
      return;
    }
    if (!fromSlider) {
      // Do not snap back after a slider edit: with small capacities several steps can round to the same mL.
      fill.value = String(amount === full ? 100 : amount === 0 ? 0 :
        Math.min(99, Math.max(1, Math.round(amount * 100 / full))));
    }
    const percent = fillPercent(amount, full);
    const choice = `${fill.value}%`;
    const estimate = fromSlider && percent !== choice ? `${choice} estimate; actual fill: ` : '';
    fill.setAttribute('aria-valuetext', `${estimate}${percent}, ${amount} mL remaining`);
    summary.textContent = remainingText(amount, full);
  }
  function validationError(input) {
    const full = capacityValue();
    if (input === size) return full === null ? 'Capacity: enter 1 to 4294967295 whole mL without leading zeros.' : '';
    if (full === null) return 'Remaining: enter a valid capacity to check remaining.';
    const amount = remainingValue(full);
    if (amount === null) return `Remaining: enter 0 to ${full} whole mL without leading zeros.`;
    if (state.value === 'sealed' && amount !== full) return 'Remaining must equal capacity for a sealed bottle.';
    if (state.value === 'finished' && amount !== 0) return 'Remaining must be 0 for a finished bottle.';
    if (state.value === 'opened' && !amount) return 'Remaining must be at least 1 mL for an opened bottle.';
    return '';
  }
  function draftChanged(event) {
    if (!editorIsLive() || fields.disabled) return;
    form.dataset.draftState = 'dirty';
    if (event.target === fill || event.target === size || event.target === left) {
      syncRemaining(event.target === fill);
    }
    const field = fields.querySelector('[aria-invalid]');
    if (!field) return;
    const message = validationError(field);
    if (!message) clearError();
    else if (error.firstElementChild.textContent !== message) error.firstElementChild.textContent = message;
  }
  form.addEventListener('input', draftChanged);
  form.addEventListener('change', draftChanged);
  form.addEventListener('submit', event => {
    event.preventDefault();
    if (!editorIsLive() || fields.disabled) return;
    clearError();
    for (const field of [size, left]) {
      const message = validationError(field);
      if (message) return invalid(field, message);
    }
    const full = Number(size.value);
    const amount = Number(left.value);
    draft = {csrf, bottle, revision, capacity_ml: full, remaining_ml: amount, status: state.value};
    form.dataset.draftState = 'dirty';
    review.querySelector('#proposed').textContent = `Change to: ${state.selectedOptions[0].textContent} · ${remainingText(amount, full)}`;
    fields.disabled = fields.hidden = true;
    review.hidden = false;
    reviewTitle.focus({preventScroll: true});
    reviewTitle.scrollIntoView({block: 'nearest'});
  });
  edit.addEventListener('click', () => {
    if (!editorIsLive() || edit.disabled || review.hidden) return;
    review.hidden = true;
    fields.disabled = fields.hidden = false;
    size.focus();
  });
  save.addEventListener('click', async () => {
    if (!editorIsLive() || save.disabled || review.hidden) return;
    form.dataset.draftState = 'saving';
    edit.disabled = save.disabled = true;
    result.textContent = 'Saving…';
    result.focus();
    let response;
    try {
      response = await fetch(form.action, {
        method: 'POST', mode: 'same-origin', redirect: 'manual',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'}, body: JSON.stringify({...draft, confirm: true}),
      });
    } catch {
      // A lost reply does not establish whether the correction committed.
    }
    // The shared link guard records an explicit departure before pagehide.
    if (!editorIsLive() || form.dataset.leaveRequested === 'true') return;
    if (response?.type === 'opaqueredirect') {
      delete form.dataset.draftState;
      result.textContent = 'Changes saved. Return to the collection and clear filters if needed.';
    } else if (response?.status === 409 && document.documentElement?.dataset?.nativeDesktop !== undefined) {
      // The correction was rejected. Keep the review protected as an unsaved draft.
      form.dataset.draftState = 'dirty';
      main.querySelector('#contents-bottle-label').textContent = 'When opened (may be out of date):';
      reviewTitle.textContent = 'Proposed contents (not saved)';
      result.textContent = result.dataset.staleMessage;
    } else {
      form.dataset.draftState = 'uncertain';
      if ([404, 409].includes(response?.status)) {
        result.textContent = 'Bottle changed or unavailable. Return to the collection to check the current bottle.';
      } else if (response?.status === 401) {
        result.textContent = document.documentElement?.dataset?.nativeRecovery ??
          'Session expired. Restart Caskhead to sign in.';
      } else if (document.documentElement?.dataset?.nativeDesktop !== undefined) {
        main.querySelector('#contents-bottle-label').textContent = 'When opened (may be out of date):';
        result.textContent = 'Save not confirmed. Do not resubmit. Keep this review open and compare the same Bottle ID in a fresh Caskhead window on the same collection.';
      } else {
        result.textContent = 'Save not confirmed. Return to the collection and clear filters to check before editing again.';
      }
    }
    // A longer message can push the focused return link below the viewport.
    const active = document.activeElement;
    if (document.hasFocus() && active && (active === result || active === result.nextElementSibling)) {
      active.scrollIntoView({block: 'nearest'});
    }
  });
}
