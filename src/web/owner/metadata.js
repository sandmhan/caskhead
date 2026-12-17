const csrf = document.querySelector('[name=csrf]').value;
for (const button of document.querySelectorAll('button[data-metadata]')) {
  button.addEventListener('click', () => openEditor(button));
}

// Match the domain's Unicode whitespace and ASCII-only tag folding.
const trim = value => value.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '');
function textProblem(value, max, label, limitMessage) {
  if (value.length > max) return limitMessage;
  // TextEncoder replaces lone surrogates; the Unicode regex leaves valid pairs alone.
  if (/[\0\uD800-\uDFFF]/u.test(value)) return `Clear and retype ${label} to remove invalid characters.`;
  if (!trim(value) || new TextEncoder().encode(value).length > max) return limitMessage;
}
const fieldNameProblem = value => textProblem(value, 64, 'the field name', 'Enter a field name up to 64 UTF-8 bytes or remove the row.');
const kinds = ['text', 'integer', 'flag'];

function describe(list, {tags, fields}) {
  list.replaceChildren();
  function pair(term, value) {
    const title = document.createElement('dt'), detail = document.createElement('dd');
    title.textContent = term;
    detail.textContent = value;
    list.append(title, detail);
  }
  if (!tags.length) pair('Tags', 'None');
  for (const tag of tags) pair('Tag', tag);
  if (!fields.length) pair('Custom fields', 'None');
  for (const [name, kind, value] of fields) pair(`${name} (${kind})`, value);
}

async function openEditor(button) {
  const {metadata: bottle, revision} = button.dataset;
  const card = button.closest('li');
  const release = card.querySelector('[id^="release-"] .bottle-id');
  const details = [...card.querySelectorAll('h2, p')].filter(el => el !== release).map(el => el.textContent);
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(document.querySelector('#metadata-editor').content);
  document.title = 'Edit tags and fields · Caskhead';
  const get = id => main.querySelector('#' + id);
  get('selected').textContent = details.join(' · ');
  get('release-reference').textContent = release?.textContent || '';
  const heading = main.querySelector('h1');
  heading.focus();
  // If the owner left the heading, even returning via Skip is deliberate navigation.
  let leftHeading = false;
  heading.addEventListener('blur', () => { leftHeading = true; }, {once: true});
  const form = main.querySelector('form'), editor = form.querySelector('fieldset');
  const editing = () => form.isConnected && !editor.disabled;
  const review = get('review'), edit = get('edit'), save = get('save');
  const error = get('metadata-error'), result = get('result');
  const page = document.documentElement?.dataset;
  const native = page?.nativeDesktop !== undefined;
  const expired = page?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.';
  const changed = 'Bottle changed or unavailable. Return to the collection and check the current bottle.';
  function loadFailed(message) {
    if (!form.isConnected) return;
    result.textContent = message;
    if (!leftHeading && document.hasFocus() && document.activeElement === heading) {
      result.focus();
      result.scrollIntoView({block: 'nearest'});
    }
  }
  const options = {mode: 'same-origin', cache: 'no-store'};
  let original, draft;
  try {
    const response = await fetch(form.action, {...options, redirect: 'error', headers: {
      'X-Caskhead-Csrf': csrf, 'X-Caskhead-Bottle': bottle, 'X-Caskhead-Revision': revision,
    }});
    if (!form.isConnected) return;
    if (response.status !== 200) {
      if (response.status === 401) loadFailed(expired);
      else if ([404, 409].includes(response.status)) loadFailed(changed);
      else throw new Error();
      return;
    }
    original = await response.json();
    if (!form.isConnected) return;
    const {tags, fields} = original;
    if (!Array.isArray(tags) || !Array.isArray(fields) || tags.length > 32 || fields.length > 32 ||
        !tags.every(t => typeof t === 'string') || !fields.every(f => Array.isArray(f) && f.length === 3 &&
          f.every(v => typeof v === 'string') && kinds.includes(f[1]))) throw new Error();
  } catch {
    loadFailed('Cannot load tags and fields. Return to the collection to try again.');
    return;
  }

  let reported;
  function clearError() {
    if (!reported) return;
    reported.removeAttribute('aria-invalid');
    reported.removeAttribute('aria-describedby');
    reported = undefined;
    error.replaceChildren();
  }
  function invalid(input, message) {
    reported = input;
    function focusInvalid() {
      input.focus();
      error.scrollIntoView({block: 'nearest'});
      // WebKit may leave the top of the focused textarea above the viewport.
      input.scrollIntoView({block: 'nearest'});
    }
    const link = document.createElement('a');
    link.href = '#' + input.id;
    link.textContent = message;
    link.addEventListener('click', event => { event.preventDefault(); focusInvalid(); });
    // Move the empty alert first, even if its previous row was removed.
    input.after(error);
    error.replaceChildren(link);
    input.setAttribute('aria-invalid', 'true');
    input.setAttribute('aria-describedby', error.id);
    focusInvalid();
  }
  // Editing a different name or changing a value's type can also resolve the error.
  function refreshError() {
    if (!reported) return;
    for (const [input, message] of problems()) {
      if (input !== reported) continue;
      const link = error.children[0];
      if (link.textContent !== message) link.textContent = message;
      return;
    }
    clearError();
  }
  function markDirty() { form.dataset.draftState = 'dirty'; }
  function onEdit() {
    if (!editing()) return;
    markDirty();
    refreshError();
  }
  form.addEventListener('input', onEdit);
  form.addEventListener('change', onEdit);

  // Keep the exact stored string when a textarea normalizes CR or CRLF to LF.
  const stored = new WeakMap();
  function value(input) {
    const initial = stored.get(input);
    return input.value === initial.display ? initial.raw : input.value;
  }
  let serial = 0;
  function rows(type, initial) {
    const list = get(type + 's'), add = get('add-' + type);
    function append(name = '', kind = 'text', raw = '') {
      const row = document.createElement('fieldset');
      const legend = document.createElement('legend');
      const number = ++serial;
      legend.textContent = `${type === 'tag' ? 'Tag' : 'Field'} ${number}`;
      row.append(legend);
      function control(label, text, select = false) {
        const input = document.createElement(select ? 'select' : 'textarea');
        input.id = `${type}-${number}-${row.childElementCount}`;
        if (select) {
          for (const option of kinds) input.add(new Option(option, option));
        } else input.rows = 2;
        input.value = text;
        stored.set(input, {raw: text, display: input.value});
        const title = document.createElement('label');
        title.htmlFor = input.id;
        title.textContent = label;
        row.append(title, input);
        return input;
      }
      const first = control(type === 'tag' ? legend.textContent : `Name for field ${number}`, name);
      if (type === 'field') {
        control(`Type for field ${number}`, kind, true);
        control(`Value for field ${number}`, raw);
      }
      const remove = document.createElement('button');
      remove.type = 'button';
      remove.textContent = `Remove ${type} ${number}`;
      remove.addEventListener('click', () => {
        if (!editing()) return;
        const next = row.nextElementSibling?.querySelector('textarea');
        row.remove();
        markDirty();
        refreshError();
        add.disabled = false;
        (next || add).focus();
      });
      row.append(remove);
      list.append(row);
      add.disabled = list.childElementCount >= 32;
      return first;
    }
    for (const item of initial) type === 'tag' ? append(item) : append(...item);
    add.addEventListener('click', () => {
      if (!editing()) return;
      markDirty();
      append().focus();
    });
    return list.children;
  }
  const tags = rows('tag', original.tags), fields = rows('field', original.fields);
  // Submit points at the second occurrence. During correction, a conflict can
  // move to a later row without making the reported name unique.
  function conflictsWithAnotherName(input, key) {
    for (const row of fields) {
      const other = row.elements[0];
      if (other === input) continue;
      const candidate = value(other);
      if (!fieldNameProblem(candidate) && trim(candidate) === key) return true;
    }
    return false;
  }
  function* problems() {
    for (const row of tags) {
      const input = row.elements[0];
      const message = textProblem(value(input), 64, 'the tag', 'Enter a tag up to 64 UTF-8 bytes or remove the row.');
      if (message) yield [input, message];
    }
    const names = new Set();
    for (const row of fields) {
      const [name, type, input] = row.elements;
      const key = value(name), raw = value(input);
      const nameError = fieldNameProblem(key);
      if (nameError) yield [name, nameError];
      else if (names.has(trim(key)) || (name === reported && conflictsWithAnotherName(name, trim(key)))) {
        yield [name, 'Use a different name for each field.'];
      } else names.add(trim(key));
      if (type.value === 'text') {
        const message = textProblem(raw, 1024, 'the text value', 'Enter nonblank text up to 1024 UTF-8 bytes.');
        if (message) yield [input, message];
      }
      if (type.value === 'flag' && !['true', 'false'].includes(raw)) yield [input, 'Enter true or false.'];
      if (type.value === 'integer' && (!/^(0|-?[1-9][0-9]{0,18})$/.test(raw) ||
          BigInt(raw) < -9223372036854775808n || BigInt(raw) > 9223372036854775807n)) {
        yield [input, 'Enter an integer from −9223372036854775808 to 9223372036854775807 without leading zeros.'];
      }
    }
  }
  form.addEventListener('submit', event => {
    event.preventDefault();
    if (!editing()) return;
    clearError();
    for (const [input, message] of problems()) return invalid(input, message);
    const unique = new Set();
    for (const row of tags) unique.add(trim(value(row.elements[0])).replace(/[A-Z]/g, c => c.toLowerCase()));
    draft = {tags: [...unique], fields: []};
    for (const row of fields) {
      const [name, type, input] = row.elements;
      draft.fields.push([trim(value(name)), type.value, value(input)]);
    }
    markDirty();
    describe(get('before'), original);
    describe(get('after'), draft);
    editor.disabled = editor.hidden = true;
    review.hidden = false;
    const title = review.querySelector('h2');
    title.focus({preventScroll: true});
    title.scrollIntoView({block: 'nearest'});
  });
  edit.addEventListener('click', () => {
    if (!form.isConnected || edit.disabled || review.hidden) return;
    review.hidden = true;
    editor.disabled = editor.hidden = false;
    editor.querySelector('textarea, #add-tag:not(:disabled)').focus();
  });
  save.addEventListener('click', async () => {
    if (!form.isConnected || save.disabled || review.hidden) return;
    form.dataset.draftState = 'saving';
    save.disabled = edit.disabled = true;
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
    // The shared link guard records an explicit departure before pagehide.
    if (!form.isConnected || (native && form.dataset.leaveRequested === 'true')) return;
    if (response?.type === 'opaqueredirect') {
      delete form.dataset.draftState;
      result.textContent = 'Tags and fields saved. Return to the collection and clear filters if needed.';
    } else if (response?.status === 409 && native) {
      // The server rejected this save. Keep the draft guarded without implying it may have committed.
      form.dataset.draftState = 'dirty';
      get('metadata-before-title').textContent = 'When opened (may be out of date)';
      get('metadata-after-title').textContent = 'Proposed (not saved)';
      result.textContent = 'This bottle changed or was archived. Your changes were not saved. ' +
        'Keep this review open. Check the same Bottle ID in a fresh Caskhead window on the same collection.';
    } else {
      form.dataset.draftState = 'uncertain';
      if ([404, 409].includes(response?.status)) result.textContent = changed;
      else if (response?.status === 401) result.textContent = expired;
      else if (native) {
        get('metadata-before-title').textContent = 'When opened (may be out of date)';
        result.textContent = 'Save not confirmed. Do not resubmit. Keep this review open. ' +
          'In a fresh Caskhead window on the same collection, compare tags and fields for the same Bottle ID.';
      } else {
        result.textContent = 'Save not confirmed. Return to the collection, clear filters and check the bottle before editing again.';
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
  editor.disabled = editor.hidden = false;
}
