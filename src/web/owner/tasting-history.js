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
const observations = [['Nose', 'nose'], ['Palate', 'palate'], ['Finish', 'finish'], ['Notes', 'notes']];

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

export function tastingChip(tag) {
  const chip = element('li', 'tasting-chip');
  chip.append(element('span', '', tag));
  return chip;
}

// One read-only presentation for the proposed note and saved entries.
export function renderTasting(note) {
  const summary = element('div', 'tasting-summary');
  const meta = element('div', 'tasting-meta');
  const date = element('time', 'tasting-date', note.date);
  date.dateTime = note.date;
  meta.append(date, element('span', 'tasting-rating', note.rating == null ? 'Unrated' : `Rating: ${note.rating} / 10`));
  summary.append(meta);

  const list = element('dl', 'tasting-observations');
  for (const [label, key] of observations) {
    const group = element('div', key === 'notes' ? 'tasting-notes' : '');
    const value = note[key];
    group.append(element('dt', '', label), element('dd', value == null ? 'tasting-muted' : '', value ?? 'Not specified'));
    list.append(group);
  }
  summary.append(list, element('h3', 'tasting-tag-title', 'Flavor tags'));
  if (note.tags.length) {
    const chips = element('ul', 'tasting-chips');
    chips.setAttribute('role', 'list');
    chips.setAttribute('aria-label', 'Flavor tags');
    chips.append(...note.tags.map(tastingChip));
    summary.append(chips);
  } else {
    summary.append(element('p', 'tasting-muted', 'None'));
  }
  if (note.id) summary.append(element('p', 'bottle-id', `Tasting ID: ${note.id}`));
  return summary;
}

export function tastingBottle(button, bottle) {
  const card = button.closest('li');
  const releaseId = card.querySelector('[id^="release-"] .bottle-id');
  // Card order is name, brand, release ID, contents, bottle ID, location.
  const [name, brand, contents, , location] = [...card.querySelectorAll('h2, p')].filter(node => node !== releaseId);
  return {
    selected: name.textContent,
    'tasting-bottle-context': `${brand.textContent} · ${contents.textContent}`,
    'tasting-bottle-id': bottle,
    'release-id': releaseId?.textContent ?? '',
    'tasting-location': location.textContent,
  };
}

function renderNote(note) {
  if (!note || typeof note.id !== 'string' || !note.id || typeof note.date !== 'string' ||
      !Array.isArray(note.tags) || !note.tags.every(tag => typeof tag === 'string') ||
      [note.rating, ...observations.map(([, key]) => note[key])].some(value => value != null && typeof value !== 'string')) {
    throw new Error();
  }
  const item = element('li', 'tasting-panel');
  item.append(renderTasting(note));
  return item;
}

function renderPurchase(date) {
  const item = element('li', 'tasting-panel');
  const time = element('time', 'tasting-date', date);
  time.dateTime = date;
  item.append(element('strong', '', 'Purchase · '), time);
  return item;
}

function focusVisible(element) {
  element.focus();
  element.scrollIntoView({block: 'nearest'});
}

function openHistory(button) {
  const {tastingHistory: bottle, revision} = button.dataset;
  const details = tastingBottle(button, bottle);
  const main = document.querySelector('main');
  main.className = 'session tasting-page';
  main.replaceChildren(template.content.cloneNode(true));
  document.title = 'Tasting history · Caskhead';
  for (const [id, value] of Object.entries(details)) main.querySelector('#' + id).textContent = value;
  const heading = main.querySelector('h1');
  const status = main.querySelector('#history-status');
  const notes = main.querySelector('#history-notes');
  const older = main.querySelector('#older');
  const lifetime = new AbortController();
  window.addEventListener('pagehide', () => lifetime.abort(), {once: true});
  const isLive = () => status.isConnected && !lifetime.signal.aborted;
  const headers = {'X-Caskhead-Csrf': csrf, 'X-Caskhead-Bottle': bottle, 'X-Caskhead-Revision': revision};
  let cursor;
  let pendingPurchase;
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
    if (older.hidden) pendingPurchase = undefined;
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
      let message = count ? `${count} tasting ${count === 1 ? 'note' : 'notes'}.` :
        before === undefined ? 'No tasting notes for this bottle.' : 'No older tasting notes.';
      if (before === undefined && typeof page.purchase_date === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(page.purchase_date)) {
        pendingPurchase = page.purchase_date;
      }
      if (pendingPurchase !== undefined) {
        // Stored YYYY-MM-DD strings sort by calendar date without a timezone.
        // The purchase is not a tasting, so it never consumes a slot or cursor.
        const index = visible.findIndex(note => note.date <= pendingPurchase);
        if (index !== -1 || next === undefined) {
          items.splice(index === -1 ? count : index, 0, renderPurchase(pendingPurchase));
          pendingPurchase = undefined;
          message += ' Purchase date shown.';
        }
      }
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
