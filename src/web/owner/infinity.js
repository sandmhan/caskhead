const form = document.querySelector('#blend');
if (form) setup(form);

function setup(form) {
  const {csrf, infinity, revision} = form.dataset;
  const get = id => document.getElementById(id);
  const problem = get('problem');
  const progress = get('progress');
  const review = get('review');
  const edit = get('edit');
  const confirm = get('confirm');
  const check = get('check');
  const heading = review.querySelector('h2');
  const summary = review.querySelector('p');
  const page = document.documentElement?.dataset;
  const native = page?.nativeDesktop !== undefined;
  let draft, trigger, invalid;
  let locked = false;
  let left = false;
  window.addEventListener('pagehide', () => { left = true; });
  const live = () => form.isConnected && !left && !locked;
  function focus(el) {
    el.focus();
    el.scrollIntoView({block: 'nearest'});
  }
  function clear() {
    if (invalid) {
      invalid.removeAttribute('aria-invalid');
      invalid.removeAttribute('aria-describedby');
      invalid = undefined;
    }
    problem.textContent = '';
  }
  function report(input, message) {
    invalid = input;
    invalid.setAttribute('aria-invalid', 'true');
    invalid.setAttribute('aria-describedby', 'problem');
    problem.textContent = message;
    focus(input);
  }
  form.addEventListener('submit', event => event.preventDefault());
  function changed() {
    if (!live() || !review.hidden) return;
    form.dataset.draftState = 'dirty';
    clear();
  }
  form.addEventListener('input', changed);
  form.addEventListener('change', changed);
  for (const button of form.querySelectorAll('button')) {
    const action = button.id;
    if (!['create', 'add', 'withdraw'].includes(action)) continue;
    button.addEventListener('click', () => {
      if (!live() || !review.hidden) return;
      clear();
      const creating = action === 'create';
      const input = form.elements.namedItem(creating ? 'capacity_ml' : 'volume_ml');
      const ml = Number(input.value);
      if (!/^[0-9]+$/.test(input.value) || ml < 1 || ml > 4294967295) {
        return report(input, 'Enter a whole number of milliliters between 1 and 4294967295.');
      }
      let description;
      if (creating) {
        const field = form.elements.namedItem('name');
        const name = field.value;
        if (!name.trim() || new TextEncoder().encode(name).length > 512) {
          return report(field, 'Enter a name of up to 512 UTF-8 bytes.');
        }
        draft = {action, name, capacity_ml: ml};
        description = `Create an empty infinity bottle named ${name} with capacity ${ml} mL.`;
      } else if (action === 'add') {
        const source = form.querySelector('input[name=source]:checked');
        if (!source) return report(form.querySelector('input[name=source]'), 'Choose an opened bottle.');
        const {bottleRevision, releaseRevision, remaining} = source.dataset;
        if (ml > Number(remaining) || ml > Number(form.dataset.space)) {
          return report(input, 'Check the liquid left in the source and the space in the blend.');
        }
        draft = {action, revision, volume_ml: ml, source: source.value,
          bottle_revision: bottleRevision, release_revision: releaseRevision};
        description = `Deduct ${ml} mL from this bottle and add it to the blend: ${source.labels[0].textContent.trim()} · Bottle ID: ${source.value}`;
        if (form.dataset.previewVolume !== undefined) {
          description += `\nSource after: ${Number(remaining) - ml} mL · Blend after: ${Number(form.dataset.volume) + ml} mL. This entry cannot be undone.`;
        }
      } else if (action === 'withdraw') {
        if (ml > Number(form.dataset.volume)) return report(input, 'Withdrawal exceeds the volume in the blend.');
        draft = {action, revision, volume_ml: ml};
        description = `Withdraw ${ml} mL from this blend. No source bottle will be credited.`;
        if (form.dataset.previewVolume !== undefined) {
          description += `\nEach contribution decreases proportionally. Blend after: ${Number(form.dataset.volume) - ml} mL. This entry cannot be undone.`;
        }
      } else return;
      trigger = button;
      form.dataset.draftState = 'dirty';
      // Keep the exact POST target in the review, not in the live feedback.
      summary.textContent = native
        ? `${description}\n${creating ? 'Proposed' : 'Saved'} Infinity ID: ${infinity}`
        : description;
      form.hidden = true;
      review.hidden = false;
      focus(heading);
    });
  }
  function reset() {
    draft = undefined;
    review.hidden = true;
    form.hidden = false;
  }
  edit.addEventListener('click', () => {
    if (!live() || !draft) return;
    reset();
    focus(trigger);
  });
  confirm.addEventListener('click', async () => {
    if (!live() || !draft) return;
    locked = edit.disabled = confirm.disabled = true;
    // Leave consent for a previous rejected save does not apply to this confirmation.
    delete form.dataset.leaveRequested;
    form.dataset.draftState = 'saving';
    progress.textContent = 'Saving…';
    focus(heading);
    let status;
    try {
      const response = await fetch('/owner/infinity', {
        method: 'POST', mode: 'same-origin', credentials: 'same-origin', cache: 'no-store', redirect: 'manual',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, confirm: true, infinity, ...draft}),
      });
      status = response.status;
    } catch {
      // A lost response does not imply a rolled-back transfer.
    }
    if (!form.isConnected || left) return;
    const waiting = document.hasFocus() && document.activeElement === heading;
    progress.textContent = '';
    if (status === (draft.action === 'create' ? 201 : 204)) {
      delete form.dataset.draftState;
      if (form.dataset.leaveRequested !== 'true') {
        location.replace(check.querySelector('a').href);
      } else {
        progress.textContent = 'Blend saved.';
        check.hidden = false;
      }
      return;
    }
    if (status === 422) {
      form.dataset.draftState = 'dirty';
      reset();
      locked = edit.disabled = confirm.disabled = false;
      problem.textContent = 'Change rejected. Check the draft and blend limits before reviewing again.';
    } else {
      form.dataset.draftState = 'uncertain';
      let message = native ? 'Save not confirmed.' : 'Save not confirmed. The change may have been saved. Do not resubmit.';
      if (status === 409) message = 'The blend or source changed, or the bottle was already created.';
      else if (status === 404) message = 'The blend or source was not found.';
      else if (status === 401 || status === 403) {
        message = status === 403 && page?.nativeRecovery
          ? 'This change was not authorized.' : 'Check your owner session.';
      }
      const disconnected = status === 401 && page?.nativeRecovery;
      check.hidden = Boolean(disconnected);
      if (native) {
        summary.textContent += '\n\nNote the ID before leaving. If you reopen Caskhead, use the same collection. In Infinity bottles, match the ID, not the name, and check the saved ledger.';
        if (draft.action === 'add') summary.textContent += ' Also check the source bottle.';
        summary.textContent += ' A missing blend or ledger entry does not prove the save failed.';
      }
      const feedback = disconnected
        ? `${disconnected} After reopening, check the saved ledger first.`
        : native ? message : `${message} Check the saved ledger first.`;
      problem.textContent = native ? `${feedback} Do not resubmit. See the review.` : feedback;
    }
    if (waiting) focus(problem);
  });
  form.hidden = false;
}
