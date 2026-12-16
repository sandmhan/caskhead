const form = document.querySelector('#set');
if (form) setup(form);

function setup(form) {
  const {csrf, set, revision} = form.dataset;
  const get = id => document.getElementById(id);
  const problem = get('problem');
  const progress = get('progress');
  const review = get('review');
  const edit = get('edit');
  const confirm = get('confirm');
  const check = get('check');
  const heading = review.querySelector('h2');
  const encoder = new TextEncoder();
  const valid = text => text.trim() && !text.includes('\0') && encoder.encode(text).length <= 512;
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
  function onEdit() {
    if (!live() || !review.hidden) return;
    form.dataset.draftState = 'dirty';
    clear();
  }
  form.addEventListener('input', onEdit);
  form.addEventListener('change', onEdit);
  for (const button of form.querySelectorAll('button')) {
    button.addEventListener('click', () => {
      if (!live() || !review.hidden) return;
      clear();
      const action = button.id;
      let summary;
      if (action === 'create') {
        const field = form.elements.namedItem('name');
        const name = field.value;
        if (!valid(name)) return report(field, 'Enter a name of up to 512 UTF-8 bytes.');
        const lines = form.elements.namedItem('labels');
        const labels = lines.value.split('\n');
        if (labels.length > 128) return report(lines, 'Use at most 128 slots.');
        const bad = labels.findIndex(label => !valid(label));
        if (bad !== -1) return report(lines, `Enter a nonblank label of up to 512 UTF-8 bytes on line ${bad + 1}.`);
        draft = {action, name, labels};
        summary = `Create ${name} with these slots:\n` + labels.map((v,i) => `${i+1}. ${v}`).join('\n');
      } else {
        const slot = form.querySelector('input[name=position]:checked');
        if (!slot) return report(form.querySelector('input[name=position]'), 'Choose a slot.');
        const position = Number(slot.value);
        const current = slot.labels[0].textContent.trim();
        if (action === 'link') {
          const target = form.querySelector('input[name=bottle]:checked');
          if (!target) return report(form.querySelector('input[name=bottle]'), 'Choose an owned bottle.');
          const {bottleRevision, releaseRevision} = target.dataset;
          draft = {action, revision, position, bottle: target.value,
            bottle_revision: bottleRevision, release_revision: releaseRevision};
          summary = `Replace the current slot contents:\n${current}\nWith this bottle:\n${target.labels[0].textContent.trim()}`;
        } else if (action === 'unlink') {
          if (slot.dataset.linked !== 'true') return report(slot, 'Choose a slot that has a linked bottle.');
          draft = {action, revision, position};
          summary = `Clear the link from this slot:\n${current}\nThe bottle will stay in your collection.`;
        } else return;
      }
      trigger = button;
      form.dataset.draftState = 'dirty';
      review.querySelector('p').textContent = summary;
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
      const response = await fetch('/owner/sets', {
        method: 'POST', mode: 'same-origin', credentials: 'same-origin', cache: 'no-store', redirect: 'manual',
        referrer: location.origin + '/', referrerPolicy: 'same-origin',
        headers: {'Content-Type': 'application/json'},
        body: JSON.stringify({csrf, confirm: true, set, ...draft}),
      });
      status = response.status;
    } catch {
      // The transaction might already have committed. Never retry automatically.
    }
    if (!form.isConnected || left) return;
    // Capture focus before a rejection hides the review heading.
    const waiting = document.hasFocus() && document.activeElement === heading;
    progress.textContent = '';
    if (status === (draft.action === 'create' ? 201 : 204)) {
      delete form.dataset.draftState;
      if (form.dataset.leaveRequested !== 'true') {
        location.replace(check.querySelector('a').href);
      } else {
        progress.textContent = 'Set saved.';
        check.hidden = false;
      }
      return;
    }
    if (status === 422) {
      form.dataset.draftState = 'dirty';
      reset();
      locked = edit.disabled = confirm.disabled = false;
      problem.textContent = 'Change rejected. Check the slot and label limits before reviewing again.';
    } else {
      form.dataset.draftState = 'uncertain';
      let message = 'Save not confirmed. The change may have been saved. Do not resubmit.';
      if (status === 409) message = 'The set or bottle changed, or the set already exists.';
      else if (status === 404) message = 'The set was not found.';
      else if (status === 401 || status === 403) {
        message = status === 403 && document.documentElement?.dataset?.nativeRecovery
          ? 'This change was not authorized.' : 'Check your owner session.';
      }
      const disconnected = status === 401 && document.documentElement?.dataset?.nativeRecovery;
      check.hidden = Boolean(disconnected);
      problem.textContent = disconnected
        ? `${disconnected} After reopening, check the saved set first.`
        : `${message} Check the saved set first.`;
    }
    if (waiting) focus(problem);
  });
  form.hidden = false;
}
