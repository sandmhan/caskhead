(() => {
  'use strict';

  const get = id => document.getElementById(`import-${id}`);
  const {dataset} = document.getElementById('csv-import');
  const {csrf} = dataset;
  const picker = get('file'), preview = get('preview'), confirm = get('confirm');
  const review = get('review'), policy = get('policy'), issues = get('issues');
  const reject = get('reject'), skip = get('skip');
  const status = get('status'), error = get('error'), unconfirmed = get('unconfirmed');
  const nativeDesktop = document.documentElement.hasAttribute('data-native-desktop');
  const pickerHelp = picker.getAttribute('aria-describedby');
  const maxSize = 64 * 1024 * 1024;
  const maxRecords = 10000;
  const fields = new Set([
    'bottle_id', 'release_id', 'brand', 'name', 'type', 'distillery', 'country', 'region',
    'age_years', 'abv_percent', 'batch', 'capacity_ml', 'remaining_ml', 'status',
    'purchase_date', 'cost_minor', 'currency', 'location', 'tags', 'notes',
  ]);
  const reasons = new Map([
    ['repeated_bottle_id', 'repeated bottle ID in CSV'],
    ['conflicting_release_rows', 'conflicting CSV rows for the same release'],
    ['existing_bottle', 'bottle ID already exists'],
    ['retired_release', 'release is retired'],
    ['changed_release', 'release details differ from the current collection'],
  ]);

  let active = true, busy, selection = 0, reviewed, choice;
  const live = () => active && dataset.leaveRequested !== 'true';
  const selectedFile = () => picker.files[0];
  const chosenPolicy = () => reject.checked === skip.checked ? undefined : reject.checked ? 'reject' : 'skip';
  const count = n => Number.isSafeInteger(n) && n >= 0 && n <= maxRecords;

  function controls() {
    const file = selectedFile();
    picker.disabled = !active || Boolean(busy);
    preview.disabled = picker.disabled || !file || file.size > maxSize;
    policy.hidden = !reviewed?.token;
    policy.disabled = picker.disabled || policy.hidden || reviewed?.file !== file;
    confirm.disabled = policy.disabled || !choice || choice !== chosenPolicy();
  }

  function clearReview() {
    reviewed = choice = undefined;
    reject.checked = skip.checked = false;
    review.hidden = get('issue-details').hidden = true;
    for (const id of ['total', 'eligible', 'issue-count']) get(id).textContent = '';
    issues.replaceChildren();
  }

  function feedback(message, failure = false) {
    status.textContent = failure ? '' : message;
    error.textContent = failure ? message : '';
    return failure ? error : status;
  }

  function updateDraft() {
    // Selection and read-only preview cannot resolve an unconfirmed commit.
    if (dataset.draftState === 'saving' || dataset.draftState === 'uncertain') return;
    if (selectedFile()) dataset.draftState = 'dirty';
    else delete dataset.draftState;
  }

  function changeFile() {
    selection++;
    clearReview();
    updateDraft();
    const tooLarge = selectedFile()?.size > maxSize;
    const messages = [];
    if (busy === 'commit') messages.push('An import was submitted for the previous file. Check the collection before importing again.');
    if (tooLarge) {
      messages.push('Choose a CSV file no larger than 64 MiB.');
      picker.setAttribute('aria-invalid', 'true');
      picker.setAttribute('aria-describedby', `${pickerHelp} ${error.id}`);
    } else {
      picker.removeAttribute('aria-invalid');
      picker.setAttribute('aria-describedby', pickerHelp);
    }
    feedback(messages.join(' '), messages.length > 0);
    controls();
  }

  function showPreview(body, file) {
    if (!body || !count(body.data_records) || !Array.isArray(body.issues) || body.issues.length > body.data_records) {
      throw new Error();
    }
    let previousRecord = 1, blocking = false;
    const entries = body.issues.map(issue => {
      if (!issue || !Number.isSafeInteger(issue.record) || issue.record <= previousRecord ||
          issue.record > body.data_records + 1) throw new Error();
      previousRecord = issue.record;
      const reason = issue.kind === 'invalid_field' && fields.has(issue.field)
        ? `invalid field: ${issue.field}`
        : issue.field === undefined ? reasons.get(issue.kind) : undefined;
      if (!reason) throw new Error();
      blocking ||= issue.kind !== 'existing_bottle';
      const item = document.createElement('li');
      item.textContent = `Record ${issue.record}: ${reason}`;
      return item;
    });
    const canImport = body.data_records > 0 && !blocking;
    const token = body.token;
    if (canImport ? typeof token !== 'string' || token.length !== 64 || !/^[0-9a-f]+$/.test(token) : token !== null) {
      throw new Error();
    }
    reviewed = {file, token, total: body.data_records};
    get('total').textContent = String(body.data_records);
    get('eligible').textContent = String(body.data_records - entries.length);
    get('issue-count').textContent = String(entries.length);
    issues.replaceChildren(...entries);
    get('issue-details').hidden = entries.length === 0;
    review.hidden = false;
    if (!body.data_records) {
      feedback('No data records to import.');
    } else if (blocking) {
      feedback('Correct the listed issues in the CSV file before importing.');
    } else if (entries.length === body.data_records) {
      feedback('All bottle IDs already exist in the collection. ' +
        'This does not prove that an earlier import succeeded or that the stored fields match this file. ' +
        'You can return to the collection without confirming another import.');
    } else if (nativeDesktop && dataset.draftState === 'uncertain') {
      feedback('Preview ready. Check saved details before importing again.');
    } else {
      feedback('Preview ready. Choose a duplicate policy to continue.');
    }
    return get('review-title');
  }

  function post(action, file, extra) {
    return fetch(`/owner/import/${action}`, {
      method: 'POST', mode: 'same-origin', credentials: 'same-origin', cache: 'no-store', redirect: 'error',
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: {'Content-Type': 'text/csv', 'X-Caskhead-Csrf': csrf, ...extra},
      body: file,
    });
  }

  async function submit(action) {
    if (!live() || busy) return;
    const file = selectedFile();
    if (!file || file.size > maxSize) return;
    const committing = action === 'commit';
    const duplicates = choice;
    let headers, total;
    if (committing) {
      if (reviewed?.file !== file) {
        if (reviewed) changeFile();
        return;
      }
      if (confirm.disabled || !reviewed.token || !duplicates || duplicates !== chosenPolicy()) return;
      total = reviewed.total;
      headers = {'X-Caskhead-Preview': reviewed.token, 'X-Caskhead-Duplicates': duplicates, 'X-Caskhead-Confirm': 'import'};
    }

    const startingSelection = selection;
    const earlierUnconfirmed = dataset.draftState === 'uncertain';
    const current = () => live() && selection === startingSelection && file === selectedFile();
    busy = action;
    if (committing) dataset.draftState = 'saving';
    else updateDraft();
    clearReview(); // Confirmation consumes this review, even if the reply is lost.
    controls();
    feedback(committing ? 'Importing…' : 'Preparing preview…').focus();
    let focus, commitState = 'uncertain';
    try {
      const response = await post(action, file, headers);
      if (!current()) return;
      if (response.status === 401) {
        // Session validation can fail even after the server commits the import.
        const recovery = document.documentElement?.dataset?.nativeRecovery;
        const expired = committing
          ? 'Session expired. Restart Caskhead to sign in, then check the collection before trying again.'
          : 'Session expired. Restart Caskhead to sign in.';
        focus = feedback(recovery ? recovery + (committing ? ' Check the collection before trying again.' : '') : expired, true);
      } else if (response.status === 409) {
        commitState = 'dirty';
        focus = feedback('CSV import conflict. Preview again and review the duplicate policy.', true);
      } else if (response.status === 429) {
        commitState = 'dirty';
        focus = feedback('Caskhead is busy with another CSV preview, import, export, or backup. ' +
          'Caskhead did not read the CSV or change the collection for this request. ' +
          'Wait for the transfer to finish, then choose Preview again.', true);
      } else if (committing && [400, 403, 413, 415, 422].includes(response.status)) {
        commitState = 'dirty';
        focus = feedback('Import rejected. Check the CSV file and choose Preview again.', true);
      } else if (!committing && [400, 413, 422].includes(response.status)) {
        focus = feedback('Cannot preview this CSV. Check the raw Caskhead CSV format and file limits.', true);
      } else {
        if (response.status !== 200 ||
            response.headers.get('Content-Type')?.split(';', 1)[0].trim().toLowerCase() !== 'application/json') throw new Error();
        const body = await response.json();
        if (!current()) return;
        if (committing) {
          if (!body || !count(body.inserted) || !count(body.skipped) || body.inserted + body.skipped !== total ||
              (duplicates === 'reject' && body.skipped !== 0)) throw new Error();
          commitState = undefined;
          focus = feedback(`Import complete. Inserted ${body.inserted}. Skipped ${body.skipped}.`);
        } else {
          focus = showPreview(body, file);
        }
      }
    } catch {
      if (current()) focus = feedback(committing
        ? 'Import not confirmed. Check the collection before trying again. The request may still finish. ' +
          'Choose Preview with the unchanged CSV file to check its IDs without changing the collection.'
        : 'Cannot preview this CSV. Check the file and server, then choose Preview again.', true);
    } finally {
      // A delayed reply cannot unlock a newer review or focus an old result.
      if (live() && selection === startingSelection && file !== selectedFile()) changeFile();
      busy = undefined;
      if (live()) {
        if (committing) {
          // This reply cannot establish the outcome of an earlier submission.
          const state = current() && !earlierUnconfirmed ? commitState : 'uncertain';
          if (state) dataset.draftState = state;
          else delete dataset.draftState;
          // Keep this warning separate from feedback about the current request.
          if (nativeDesktop && state === 'uncertain' && unconfirmed.hidden) {
            unconfirmed.hidden = false;
            get('review-title').setAttribute('aria-describedby', unconfirmed.id);
            confirm.setAttribute('aria-describedby', unconfirmed.id);
          }
        }
        controls();
      }
      if (current() && focus && document.hasFocus()) {
        if (document.activeElement === status) focus.focus();
        // A long issue list can push the focused Return link several screens down.
        const activeElement = document.activeElement;
        if (activeElement === focus || activeElement === review.nextElementSibling) {
          activeElement.scrollIntoView({block: 'nearest'});
        }
      }
    }
  }

  if (document.documentElement.hasAttribute('data-native-files-unavailable')) {
    // This preview has no native file chooser; never start a draft or request.
    picker.disabled = preview.disabled = policy.disabled = confirm.disabled = true;
    get('selection').hidden = true;
    feedback('CSV import is not available in the macOS desktop preview.');
    return;
  }

  window.addEventListener('pagehide', () => {
    active = false;
    reviewed = choice = undefined;
  });
  picker.addEventListener('change', () => { if (live()) changeFile(); });
  preview.addEventListener('click', () => submit('preview'));
  confirm.addEventListener('click', () => submit('commit'));
  for (const radio of [reject, skip]) {
    radio.addEventListener('change', () => {
      if (!live()) return;
      if (busy || policy.disabled) {
        reject.checked = skip.checked = false;
      } else {
        choice = chosenPolicy();
        if (choice) updateDraft();
      }
      controls();
    });
  }
  changeFile();
})();
