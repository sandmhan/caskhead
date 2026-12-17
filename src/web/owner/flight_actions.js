const form = document.querySelector('#scoring');
if (form) initFlightActions(form);

function focusVisible(element) {
  element.focus();
  element.scrollIntoView({block: 'nearest'});
}

function initFlightActions(form) {
  // Only review buttons and the explicit confirmation can initiate a change.
  form.addEventListener('submit', event => event.preventDefault());
  const {csrf, flight, revision} = form.dataset;
  const nativeRecovery = document.documentElement?.dataset?.nativeRecovery;
  const get = id => document.querySelector('#' + id);
  const actions = ['score', 'clear', 'reveal'];
  const actionButton = action => form.querySelector('#' + action);
  const problem = get('flight-problem');
  const reload = get('flight-reload');
  if (!csrf || !/^[0-9a-f]{32}(?![\s\S])/.test(flight) ||
      !/^[1-9][0-9]{0,18}(?![\s\S])/.test(revision) || BigInt(revision) > 9223372036854775807n) {
    problem.textContent = 'Scoring is unavailable. Reload the flight before making changes.';
    reload.hidden = false;
    for (const action of actions) actionButton(action).disabled = true;
    return;
  }

  const slot = form.querySelector('[name=slot]');
  const rating = form.querySelector('[name=rating]');
  const review = get('flight-review');
  const heading = review.querySelector('h2');
  const summary = review.querySelector('p');
  const edit = review.querySelector('#flight-edit');
  const confirm = review.querySelector('#flight-confirm');
  const progress = get('flight-progress');
  // The session CSS sets display on the form, so hide its wrapper during review.
  const editor = document.createElement('div');
  form.replaceWith(editor);
  editor.append(form);

  let reviewed, trigger, reported;
  let locked = false, pageLeft = false;
  window.addEventListener('pagehide', () => { pageLeft = true; });
  const live = () => !pageLeft && form.isConnected;
  const validSlot = () => /^(?:[1-9]|1[0-9]|2[0-4])(?![\s\S])/.test(slot.value) &&
    Array.from(slot.options).some(option => option.value === slot.value && !option.disabled);
  const ratingValue = () => {
    // Match the domain's exact decimal syntax; avoid floating-point conversion.
    const value = rating.value.replace(/^0+(?=[0-9])/, '');
    if (!/^(?:[0-9](?:\.[0-9])?|10(?:\.0)?)(?![\s\S])/.test(value)) return null;
    return value.includes('.') ? value : `${value}.0`;
  };

  function clearProblem() {
    if (reported) {
      const {field, hint} = reported;
      field.removeAttribute('aria-invalid');
      if (hint === null) field.removeAttribute('aria-describedby');
      else field.setAttribute('aria-describedby', hint);
      reported = undefined;
    }
    problem.textContent = '';
  }

  function fieldProblem(field, message) {
    clearProblem();
    const hint = field.getAttribute('aria-describedby');
    field.setAttribute('aria-invalid', 'true');
    field.setAttribute('aria-describedby', hint ? `${hint} ${problem.id}` : problem.id);
    reported = {field, hint};
    problem.textContent = message;
    focusVisible(field);
  }

  slot.addEventListener('change', () => {
    if (!live() || locked || editor.hidden) return;
    form.dataset.draftState = 'dirty';
    if (reported?.field === slot && validSlot()) clearProblem();
  });
  rating.addEventListener('input', () => {
    if (!live() || locked || editor.hidden) return;
    form.dataset.draftState = 'dirty';
    if (reported?.field === rating && ratingValue() !== null) clearProblem();
  });

  function openReview(action, button) {
    if (!live() || locked || !review.hidden) return;
    if (action !== 'reveal' && !validSlot()) return fieldProblem(slot, 'Choose a slot in this flight.');
    const value = action === 'score' ? ratingValue() : null;
    if (action === 'score' && value === null) {
      return fieldProblem(rating, 'Enter a rating from 0 to 10 with at most one decimal place.');
    }
    clearProblem();
    // Capture exactly what was reviewed, not any control values changed before confirmation.
    reviewed = {action};
    if (action !== 'reveal') reviewed.slot = Number(slot.value);
    if (action === 'score') {
      reviewed.rating = value;
      summary.textContent = `Set the rating for slot ${reviewed.slot} to ${value} out of 10.`;
      confirm.textContent = 'Save score';
    } else if (action === 'clear') {
      summary.textContent = `Clear the rating for slot ${reviewed.slot}. This slot will have no rating.`;
      confirm.textContent = 'Clear score';
    } else {
      summary.textContent = 'Reveal the bottle assignments and scores. This permanently closes scoring.';
      confirm.textContent = 'Reveal flight';
    }
    if (nativeRecovery) summary.textContent += ` Saved Flight ID: ${flight}`;
    trigger = button;
    form.dataset.draftState = 'dirty';
    editor.hidden = true;
    review.hidden = false;
    focusVisible(heading);
  }

  function showEditor() {
    reviewed = undefined;
    review.hidden = true;
    editor.hidden = false;
  }

  for (const action of actions) {
    const button = actionButton(action);
    button.addEventListener('click', () => openReview(action, button));
  }
  edit.addEventListener('click', () => {
    if (!live() || locked || review.hidden) return;
    showEditor();
    focusVisible(trigger);
  });
  confirm.addEventListener('click', async () => {
    if (!live() || locked || review.hidden || !reviewed) return;
    locked = edit.disabled = confirm.disabled = true;
    // Do not reuse leave consent from an earlier rejected attempt.
    delete form.dataset.leaveRequested;
    form.dataset.draftState = 'saving';
    progress.textContent = 'Saving flight change…';
    focusVisible(heading);
    let status;
    try {
      const response = await fetch('/owner/flights/change', {
        method: 'POST', mode: 'same-origin', credentials: 'same-origin', cache: 'no-store', redirect: 'manual',
        // Use the public root so WebKit supplies Origin without a private referrer.
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, confirm: true, flight, revision, ...reviewed}),
      });
      status = response.status;
    } catch {
      // A lost response does not tell us whether the write committed.
    }
    if (!live()) return;
    progress.textContent = '';
    if (status === 204) {
      delete form.dataset.draftState;
      if (form.dataset.leaveRequested !== 'true') location.reload();
      else {
        progress.textContent = 'Flight change saved.';
        reload.hidden = false;
      }
      return;
    }
    // Check before hiding the review on rejection, which removes heading focus.
    const waiting = document.hasFocus() && document.activeElement === heading;
    if (status === 422) {
      form.dataset.draftState = 'dirty';
      showEditor();
      locked = edit.disabled = confirm.disabled = false;
      problem.textContent = 'The change was rejected as invalid. Check your draft and review it again.';
    } else {
      form.dataset.draftState = 'uncertain';
      const disconnected = status === 401 && nativeRecovery;
      if (disconnected) {
        problem.textContent = `${nativeRecovery} Do not resubmit. Note the saved Flight ID before closing. After reopening, check Saved flights for that exact ID in the same collection.`;
      } else {
        let message = 'Save not confirmed. The change may have been saved. Do not resubmit.';
        if (status === 409) message = 'This flight changed or was already revealed.';
        else if (status === 404) message = 'This flight was not found.';
        else if (status === 401) message = 'Your owner session expired.';
        else if (status === 403) message = 'This change was not authorized.';
        problem.textContent = `${message} Reload the flight to check its current state.`;
      }
      reload.hidden = Boolean(disconnected);
    }
    if (waiting) focusVisible(problem);
  });
}
