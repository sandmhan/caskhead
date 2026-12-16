const template = document.querySelector('#tasting-history');
const csrf = document.querySelector('[name=csrf]')?.value;
if (template && csrf) {
  for (const button of document.querySelectorAll('button[data-tasting-history]')) {
    button.addEventListener('click', () => {
      if (button.isConnected) openHistory(button);
    });
  }
}

const pageSize = 10;
const fields = [
  ['Date', 'date'], ['ID', 'id'], ['Rating', 'rating'], ['Nose', 'nose'],
  ['Palate', 'palate'], ['Finish', 'finish'], ['Notes', 'notes'],
];

function renderNote(note) {
  if (!note || typeof note.id !== 'string' || !note.id || typeof note.date !== 'string' ||
      !Array.isArray(note.tags) || !note.tags.every(tag => typeof tag === 'string')) throw new Error();
  const item = document.createElement('li');
  const list = document.createElement('dl');
  // Reuse the collection's pre-wrapped summary styling for exact note text.
  list.className = 'purchase-values';
  function describe(label, values) {
    const term = document.createElement('dt');
    term.textContent = label;
    list.append(term);
    for (const value of values) {
      const description = document.createElement('dd');
      description.textContent = value;
      list.append(description);
    }
  }
  for (const [label, key] of fields) {
    const value = note[key];
    if (value != null && typeof value !== 'string') throw new Error();
    describe(label, [value ?? 'Not specified']);
  }
  describe('Tags', note.tags.length ? note.tags : ['None']);
  item.append(list);
  return item;
}

function focusVisible(element) {
  element.focus();
  element.scrollIntoView({block: 'nearest'});
}

function openHistory(button) {
  const {tastingHistory: bottle, revision} = button.dataset;
  const card = button.closest('li');
  const releaseId = card.querySelector('[id^="release-"] .bottle-id');
  const details = [...card.querySelectorAll('h2, p')].filter(el => el !== releaseId).map(el => el.textContent);
  const main = document.querySelector('main');
  main.className = 'session';
  main.replaceChildren(template.content.cloneNode(true));
  document.title = 'Tasting history · Caskhead';
  // The card details already include the full bottle ID before Location.
  main.querySelector('#selected').textContent = details.join(' · ');
  main.querySelector('#release-id').textContent = releaseId?.textContent ?? '';
  const heading = main.querySelector('h1');
  const status = main.querySelector('#history-status');
  const notes = main.querySelector('#history-notes');
  const older = main.querySelector('#older');
  const lifetime = new AbortController();
  window.addEventListener('pagehide', () => lifetime.abort(), {once: true});
  const isLive = () => status.isConnected && !lifetime.signal.aborted;
  const headers = {'X-Caskhead-Csrf': csrf, 'X-Caskhead-Bottle': bottle, 'X-Caskhead-Revision': revision};
  let cursor;
  let loading = false;

  function showPage(message, items, next, focusFrom) {
    notes.replaceChildren(...items);
    status.textContent = message;
    // An inactive window can still report the heading or pagination button as active.
    if (focusFrom && document.activeElement === focusFrom &&
        document.hasFocus() && document.visibilityState === 'visible') {
      focusVisible(status);
    }
    cursor = next;
    older.hidden = cursor === undefined;
  }

  async function load(before) {
    if (!isLive() || loading) return;
    loading = true;
    // Retain keyboard focus on Older while limiting it to one request at a time.
    older.setAttribute('aria-disabled', 'true');
    status.textContent = 'Loading tasting notes…';
    const focusFrom = before === undefined ? heading : older;
    const cannotLoad = 'Cannot load tasting history. Return to the collection to try again.';
    try {
      const response = await fetch('/owner/tastings', {
        method: 'GET', mode: 'same-origin', cache: 'no-store', redirect: 'error', signal: lifetime.signal,
        headers: before === undefined ? headers : {...headers, 'X-Caskhead-Before': before},
      });
      if (!isLive()) return;
      if (response.status === 409 && document.documentElement?.dataset?.nativeDesktop !== undefined) {
        main.querySelector('#history-bottle-label').textContent = 'Earlier bottle details (may be out of date):';
        showPage('Bottle changed. In a fresh Caskhead window on the same collection, ' +
          'apply filters with Include archived bottles selected. Check Tasting history for the same Bottle ID.',
          [], undefined, focusFrom);
        return;
      }
      if (response.status !== 200) {
        const message = response.status === 401 ?
          (document.documentElement?.dataset?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.') :
          [404, 409].includes(response.status) ? 'Bottle changed or unavailable. Return to the collection and check the current bottle.' :
            cannotLoad;
        showPage(message, [], undefined, focusFrom);
        return;
      }
      const page = await response.json();
      if (!isLive()) return;
      if (!Array.isArray(page?.notes) || typeof page.more !== 'boolean') throw new Error();
      const visible = page.notes.slice(0, pageSize);
      const next = page.more || page.notes.length > pageSize ? visible.at(-1)?.id : undefined;
      const items = visible.map(renderNote);
      const count = items.length;
      const message = count ? `${count} tasting ${count === 1 ? 'note' : 'notes'}.` :
        before === undefined ? 'No tasting notes for this bottle.' : 'No older tasting notes.';
      showPage(message, items, next, before === undefined ? null : focusFrom);
    } catch {
      if (isLive()) showPage(cannotLoad, [], undefined, focusFrom);
    } finally {
      if (isLive()) {
        loading = false;
        older.removeAttribute('aria-disabled');
      }
    }
  }

  older.addEventListener('click', () => {
    if (cursor === undefined || loading || !isLive()) return;
    // Pointer activation in WebKit need not give a button focus.
    older.focus();
    load(cursor);
  });
  focusVisible(heading);
  load();
}
