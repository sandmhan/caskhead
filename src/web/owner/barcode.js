const csrf = document.querySelector('[name=csrf]').value;
const formats = new Map([
  ['UPC_A', ['UPC-A', 12]], ['UPC_E', ['UPC-E', 8]],
  ['EAN_8', ['EAN-8', 8]], ['EAN_13', ['EAN-13', 13]],
]);
for (const button of document.querySelectorAll('button[data-barcode]')) {
  button.addEventListener('click', () => editBarcode(button));
}

function editBarcode(button) {
  const {barcode: release, revision} = button.dataset;
  const card = button.closest('li');
  const selected = `${card.querySelector('h2').textContent} · ${card.querySelector('p').textContent} · Release ID: ${release}`;
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#barcode-form').content.cloneNode(true));
  document.title = 'Save barcode · Caskhead';
  main.querySelector('#barcode-release').textContent = selected;
  const form = main.querySelector('form');
  const fields = form.querySelector('fieldset');
  const format = fields.querySelector('#barcode-format');
  const digits = fields.querySelector('#barcode-digits');
  const size = fields.querySelector('#barcode-size');
  const error = form.querySelector('#barcode-error');
  const review = main.querySelector('#barcode-review');
  const conflictNote = review.querySelector('#barcode-conflict-note');
  const unconfirmedNote = review.querySelector('#barcode-unconfirmed-note');
  const edit = review.querySelector('#barcode-edit');
  const save = review.querySelector('#barcode-save');
  const check = review.querySelector('#barcode-check');
  const checkResult = review.querySelector('#barcode-check-result');
  const result = main.querySelector('#barcode-result');
  const page = document.documentElement?.dataset;
  const native = page?.nativeDesktop !== undefined;
  const recovery = page?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.';
  let draft, invalidField, rejectedCode, pendingCheck, pageLeft;
  if (native) {
    checkResult.hidden = false;
    window.addEventListener('pagehide', () => { pageLeft = true; }, {once: true});
  }
  main.querySelector('h1').focus();
  const live = () => form.isConnected && review.isConnected && result.isConnected &&
    (!native || (!pageLeft && form.dataset.leaveRequested !== 'true'));

  function clearError() {
    if (!invalidField) return;
    invalidField.removeAttribute('aria-invalid');
    invalidField.removeAttribute('aria-describedby');
    invalidField = null;
    error.replaceChildren();
    result.textContent = '';
  }
  function revealError(field) {
    field.focus({preventScroll: true});
    error.scrollIntoView({block: 'nearest'});
    // Prioritize the field if the wrapped warning and field don't fit together.
    field.scrollIntoView({block: 'nearest'});
  }
  function showError(field, message, reveal = true) {
    if (field.nextElementSibling !== error) field.after(error);
    const link = document.createElement('a');
    link.href = '#' + field.id;
    link.textContent = message;
    link.addEventListener('click', event => { event.preventDefault(); revealError(field); });
    error.replaceChildren(link);
    invalidField = field;
    field.setAttribute('aria-invalid', 'true');
    field.setAttribute('aria-describedby', error.id);
    if (reveal) revealError(field);
  }
  function validationError(field) {
    const kind = formats.get(format.value);
    if (field === format && !kind) return 'Choose the barcode format shown on the package.';
    if (field === digits && kind) {
      if (digits.value.length !== kind[1] || /[^0-9]/.test(digits.value)) {
        return `${kind[0]} requires ${kind[1]} ASCII digits, including leading zeros.`;
      }
      // The server validates the check digit and normalizes the code.
      if (rejectedCode?.digits === digits.value && rejectedCode.format === format.value) {
        return 'Barcode not accepted. Check the format and all digits, including the check digit. If correct, reload the collection.';
      }
    }
    if (field === size && (!/^[1-9][0-9]{0,9}$/.test(size.value) || Number(size.value) > 4294967295)) {
      return 'Package size: enter 1 to 4294967295 whole mL without leading zeros.';
    }
    return '';
  }
  function onEdit() {
    if (!live() || fields.disabled) return;
    form.dataset.draftState = 'dirty';
    if (!invalidField) return;
    const message = validationError(invalidField);
    if (!message) clearError();
    else if (error.firstElementChild.textContent !== message) error.firstElementChild.textContent = message;
  }
  form.addEventListener('input', onEdit);
  form.addEventListener('change', onEdit);
  form.addEventListener('submit', event => {
    event.preventDefault();
    if (!live() || fields.disabled) return;
    clearError();
    for (const field of [format, digits, size]) {
      const message = validationError(field);
      if (message) return showError(field, message);
    }
    draft = {csrf, confirm: true, release, revision, format: format.value,
      digits: digits.value, package_ml: Number(size.value)};
    // The shared link guard tracks the mounted form even during review.
    form.dataset.draftState = 'dirty';
    const [label] = formats.get(draft.format);
    review.querySelector('#barcode-proposed').textContent =
      `${selected} · ${label} ${draft.digits} · ${draft.package_ml} mL`;
    fields.disabled = fields.hidden = true;
    review.hidden = false;
    if (native) check.hidden = false;
    const heading = review.querySelector('h2');
    heading.focus({preventScroll: true});
    heading.scrollIntoView({block: 'nearest'});
  });

  function postJson(url, body) {
    return fetch(url, {
      method: 'POST', mode: 'same-origin', redirect: 'manual',
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: {'Content-Type': 'application/json'}, body: JSON.stringify(body),
    });
  }

  function resetCheck() {
    pendingCheck = null;
    check.hidden = true;
    check.removeAttribute('aria-disabled');
    checkResult.textContent = '';
  }

  check.addEventListener('click', async () => {
    if (!native || !live() || review.hidden || check.hidden || !draft || pendingCheck) return;
    const {csrf, release, format, digits, package_ml} = draft;
    const request = {csrf, release, format, digits, package_ml};
    pendingCheck = request;
    // Keep keyboard focus on the button without allowing duplicate requests.
    check.setAttribute('aria-disabled', 'true');
    checkResult.textContent = 'Checking saved mapping…';
    const current = () => live() && pendingCheck === request && check.isConnected && checkResult.isConnected;
    let message = 'Could not check the saved mapping.';
    try {
      const response = await postJson('/owner/barcode/check', request);
      if (!current()) return;
      if (response.status === 401) {
        const focused = document.hasFocus() && document.activeElement === check;
        resetCheck();
        edit.disabled = save.disabled = true;
        unconfirmedNote.hidden = true;
        checkResult.textContent = recovery;
        if (focused) {
          checkResult.focus({preventScroll: true});
          checkResult.scrollIntoView({block: 'nearest'});
        }
        return;
      } else if (response.status === 422) {
        message += ' Check the reviewed format, digits and package size.';
      } else if (response.status === 200) {
        const data = await response.json();
        if (typeof data?.matched === 'boolean' && Object.keys(data).length === 1) {
          message = data.matched ? 'This mapping was present when checked.'
            : 'No exact mapping was found when checked. That can change.';
          if (data.matched && form.dataset.draftState === 'uncertain') {
            message += ' That does not confirm this save.';
          }
        }
      }
    } catch {
      // A failed or unreadable reply is not evidence of absence.
    }
    if (!current()) return;
    pendingCheck = null;
    check.removeAttribute('aria-disabled');
    checkResult.textContent = message;
  });

  function returnToEdit() {
    resetCheck();
    review.hidden = true;
    fields.disabled = fields.hidden = false;
    edit.disabled = save.disabled = false;
    draft = null;
    form.dataset.draftState = 'dirty';
  }
  edit.addEventListener('click', () => {
    if (!live() || edit.disabled || review.hidden) return;
    returnToEdit();
    format.focus();
  });
  function showUnconfirmed(status) {
    form.dataset.draftState = 'uncertain';
    if (status === 401) {
      result.textContent = recovery;
    } else if (status === 409) {
      result.textContent = 'Release changed or is unavailable. Return to the collection to check the current release.';
    } else if (native) {
      // Keep the locked proposal available for explicit readback without announcing private values.
      check.hidden = unconfirmedNote.hidden = false;
      result.textContent = 'Save not confirmed. Do not resubmit. See the review for how to check.';
    } else {
      result.textContent = 'Save not confirmed. Return to the collection before deciding whether to try again.';
    }
  }
  save.addEventListener('click', async () => {
    if (!live() || save.disabled || review.hidden || !draft) return;
    resetCheck();
    edit.disabled = save.disabled = true;
    form.dataset.draftState = 'saving';
    result.textContent = 'Saving…';
    result.focus();
    try {
      const response = await postJson(form.action, draft);
      if (!live()) return;
      if (response.type === 'opaqueredirect') {
        delete form.dataset.draftState;
        result.textContent = 'Barcode mapping saved.';
      } else if (response.status === 422) {
        // Reopen the draft, but reveal the field only if the owner is still waiting here.
        const reveal = document.hasFocus() && document.activeElement === result;
        rejectedCode = {format: draft.format, digits: draft.digits};
        returnToEdit();
        result.textContent = reveal ? '' : 'Barcode not accepted. Check the warning beside Barcode digits.';
        showError(digits, validationError(digits), reveal);
        if (reveal) return;
      } else if (response.status === 409 && native) {
        // ReleaseNotActive rejected this write. Keep the proposal locked and guarded.
        form.dataset.draftState = 'dirty';
        conflictNote.hidden = false;
        result.textContent = 'Release changed or is unavailable. Your proposed mapping was not saved. ' +
          'Keep this review open. Check the same Release ID in a fresh Caskhead window on the same collection before leaving.';
      } else {
        showUnconfirmed(response.status);
      }
    } catch {
      if (!live()) return;
      showUnconfirmed();
    }
    // Keep the focused status or adjacent return link visible in the active window.
    const active = document.activeElement;
    if (document.hasFocus() && active && (active === result || active === result.nextElementSibling)) {
      active.scrollIntoView({block: 'nearest'});
    }
  });
}
