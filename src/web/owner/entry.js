// The collection keeps the second form inert until the owner chooses a card.
// No release ID, search term or draft belongs in a URL or browser storage.
const template = document.querySelector('#another');
const root = template?.content ?? document;
const form = root.querySelector('form');
const fields = form.querySelector('fieldset');
const review = root.querySelector('#review');
const edit = root.querySelector('#edit');
const save = root.querySelector('#save');
const saveNext = root.querySelector('#save-next');
const error = root.querySelector('#error');
const result = root.querySelector('#result');
let selected;

if (template) {
  for (const button of document.querySelectorAll('button[data-release]')) {
    button.addEventListener('click', () => {
      const card = button.closest('li');
      selected = {release: button.dataset.release, revision: button.dataset.revision};
      root.querySelector('#selected-name').textContent = card.querySelector('h2').textContent;
      root.querySelector('#selected-brand').textContent = card.querySelector('p').textContent;
      const main = document.querySelector('main');
      main.className = 'session';
      main.replaceChildren(root);
      document.title = 'Add another sealed bottle · Caskhead';
      main.querySelector('h1').focus();
    });
  }
}

let draft;
let pageLeft = false;
// A save may still commit after the owner leaves. Ignore its late UI result.
window.addEventListener('pagehide', () => { pageLeft = true; });

function clearError() {
  const invalid = fields.querySelector('[aria-invalid]');
  invalid?.removeAttribute('aria-invalid');
  invalid?.removeAttribute('aria-describedby');
  error.replaceChildren();
}

function inputError(input) {
  const {value} = input;
  if (input.name === 'capacity_ml') {
    if (input.validity.valid && /^[1-9][0-9]{0,9}$/.test(value) && Number(value) <= 4294967295) return;
    return 'enter whole mL from 1 to 4294967295 without leading zeros.';
  }
  if (input.validity.valid && value.length <= 512 && !/^\p{White_Space}+$/u.test(value)
      && new TextEncoder().encode(value).length <= 512) return;
  return input.required ? 'enter a name up to 512 UTF-8 bytes, not just spaces.'
    : 'enter up to 512 UTF-8 bytes or leave blank. Spaces alone are not valid.';
}

form.addEventListener('input', ({target}) => {
  if (target.hasAttribute('aria-invalid') && !inputError(target)) clearError();
});
form.addEventListener('submit', event => {
  event.preventDefault();
  if (fields.disabled) return;
  clearError();
  for (const input of fields.querySelectorAll('input')) {
    const message = inputError(input);
    if (message) {
      const link = document.createElement('a');
      link.href = '#' + input.id;
      link.textContent = input.labels[0].textContent + ': ' + message;
      link.addEventListener('click', e => { e.preventDefault(); input.focus(); });
      error.append(link);
      input.setAttribute('aria-invalid', 'true');
      input.setAttribute('aria-describedby', 'error');
      input.focus();
      return;
    }
  }
  draft = Object.fromEntries(new FormData(form));
  draft.capacity_ml = Number(draft.capacity_ml);
  if (selected) Object.assign(draft, selected);
  const name = selected ? document.querySelector('#selected-name').textContent : draft.name;
  const brand = selected ? document.querySelector('#selected-brand').textContent : draft.brand;
  const values = [name, brand || 'Unknown', `${draft.capacity_ml} mL`, draft.location || 'Unknown'];
  review.querySelectorAll('dd').forEach((field, i) => { field.textContent = values[i]; });
  fields.disabled = true;
  fields.hidden = true;
  review.hidden = false;
  review.querySelector('h2').focus();
});
// Check native constraints above so empty required fields get the same linked
// summary as other errors instead of a transient browser tooltip.
form.noValidate = true;

edit.addEventListener('click', () => {
  if (edit.disabled || review.hidden) return;
  review.hidden = true;
  fields.disabled = false;
  fields.hidden = false;
  clearError();
  fields.querySelector('input').focus();
});

async function submit(addNext) {
  if (pageLeft || save.disabled || review.hidden) return;
  edit.disabled = save.disabled = saveNext.disabled = true;
  result.textContent = 'Saving…';
  const uncertain = 'Save not confirmed. Check the collection and clear filters before adding another bottle.';
  let saved = false;
  try {
    const response = await fetch(form.action, {
      method: 'POST', mode: 'same-origin', redirect: 'manual',
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: {'Content-Type': 'application/json'}, body: JSON.stringify({...draft, confirm: true}),
    });
    if (pageLeft) return;
    if (response.type === 'opaqueredirect') {
      saved = true;
      review.hidden = true;
      result.textContent = 'Bottle saved. Return to the collection and clear filters if needed.';
    } else if (selected && [404, 409].includes(response.status)) {
      result.textContent = 'The release changed, is unavailable, or this draft was saved already. Return to the collection and check before adding another bottle.';
    } else if (response.status === 422) {
      edit.disabled = save.disabled = saveNext.disabled = false;
      result.textContent = 'Not saved. Edit the bottle and check each field.';
    } else if (response.status === 401) {
      result.textContent = 'Session expired. Restart Caskhead to sign in.';
    } else {
      result.textContent = uncertain;
    }
  } catch {
    if (pageLeft) return;
    result.textContent = uncertain;
  }
  result.focus();
  if (saved && addNext) {
    // Load a fresh draft; a navigation failure cannot undo the confirmed save.
    try { location.replace('/owner/new'); } catch {}
  }
}

save.addEventListener('click', () => submit(false));
saveNext.addEventListener('click', () => submit(true));
