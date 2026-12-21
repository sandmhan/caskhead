const template = document.querySelector('#wishlist-view');
const opener = document.querySelector('button#show-wishlist');
const csrf = document.querySelector('[name=csrf]')?.value;
const main = document.querySelector('main');
if (template && opener && csrf && main) {
  opener.addEventListener('click', () => {
    if (opener.isConnected) openWishlist();
  });
  opener.hidden = false;
}

const unspecified = 'Not specified';
const isId = value => typeof value === 'string' && /^[0-9a-f]{32}$/.test(value);
const isDecimal = value => typeof value === 'string' && /^(0|[1-9][0-9]*)$/.test(value);
const isOptionalText = value => value === null || typeof value === 'string';

function renderWish(wish) {
  if (!wish || !isId(wish.id) || typeof wish.name !== 'string' || typeof wish.priority !== 'string' ||
      typeof wish.retired !== 'boolean' || (wish.bottle !== null && !isId(wish.bottle)) ||
      ![wish.brand, wish.currency, wish.rarity, wish.date, wish.notes].every(isOptionalText) ||
      !Array.isArray(wish.links) || !wish.links.every(link => typeof link === 'string')) throw new Error();
  const draft = wish.release === null;
  if (draft ? wish.revision !== null || wish.retired :
    !isId(wish.release) || !isDecimal(wish.revision) || wish.revision === '0') throw new Error();
  if ((wish.target_minor === null) !== (wish.currency === null) ||
      (wish.target_minor !== null && !isDecimal(wish.target_minor))) throw new Error();

  const item = document.createElement('li');
  const name = document.createElement('h2');
  const facts = document.createElement('dl'), details = document.createElement('dl');
  const record = document.createElement('details'), summary = document.createElement('summary');
  name.className = 'purchase-values';
  name.textContent = wish.name;
  facts.className = 'wish-facts purchase-values';
  details.className = 'wish-details purchase-values';
  record.className = 'release-reference';
  summary.textContent = 'Wish details';
  record.append(summary, details);
  item.append(name, facts);
  function describe(list, label, ...values) {
    const term = document.createElement('dt');
    term.textContent = label;
    list.append(term);
    for (const value of values) {
      const description = document.createElement('dd');
      description.textContent = value ?? unspecified;
      if (label.endsWith(' ID') && value != null) description.className = 'bottle-id';
      list.append(description);
    }
  }
  describe(wish.brand ? facts : details, 'Brand', wish.brand);
  describe(facts, 'Priority', wish.priority.charAt(0).toUpperCase() + wish.priority.slice(1));
  describe(facts, 'Target price', wish.target_minor === null ? null : priceLabel(wish.target_minor, wish.currency));
  describe(facts, 'Conversion', wish.bottle === null ? 'Not converted' : 'Converted');
  describe(wish.retired ? facts : details, 'Release status', draft ? 'Draft name' : wish.retired ? 'Retired' : 'Active');
  describe(details, 'Wish ID', wish.id);
  describe(details, 'Release ID', wish.release);
  describe(details, 'Release revision', wish.revision);
  describe(details, 'Bottle ID', wish.bottle);
  describe(details, 'Rarity', wish.rarity);
  describe(details, 'Date', wish.date);
  describe(details, 'Notes', wish.notes);
  // These are manual references, not navigation targets. Preserve order and duplicates.
  describe(details, 'References', ...(wish.links.length ? wish.links : ['None']));
  if (!wish.retired && wish.bottle === null) {
    const action = document.createElement('button');
    action.type = 'button';
    action.textContent = 'Convert wish to a sealed bottle';
    action.id = `convert-${wish.id}`;
    name.id = `wish-name-${wish.id}`;
    action.setAttribute('aria-labelledby', `${action.id} ${name.id}`);
    action.addEventListener('click', () => {
      if (!action.isConnected) return;
      const {id, name, brand, release, revision, retired, bottle} = wish;
      window.dispatchEvent(new CustomEvent('caskhead:convert-wish', {
        detail: {id, name, brand, release, revision, retired, bottle},
      }));
    });
    item.append(action);
  }
  item.append(record);
  return item;
}

function focusVisible(element) {
  element.focus();
  element.scrollIntoView({block: 'nearest'});
}

function openWishlist() {
  main.className = 'session wishlist-page';
  main.replaceChildren(template.content.cloneNode(true));
  document.title = 'Wishlist · Caskhead';
  const heading = main.querySelector('h1');
  const status = main.querySelector('#wishlist-status');
  const wishes = main.querySelector('#wishes');
  const older = main.querySelector('#older-wishes');
  const lifetime = new AbortController();
  window.addEventListener('pagehide', () => lifetime.abort(), {once: true});
  const isLive = () => status.isConnected && !lifetime.signal.aborted;
  let cursor;
  let loading = false;

  function showPage(message, items, next, focusFrom) {
    wishes.replaceChildren(...items);
    status.textContent = message;
    // An inactive document can still report the heading or paging button as activeElement.
    // Move focus before hiding Older, but only while the owner is still waiting here.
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
    // A disabled button loses keyboard focus; guard repeats without disabling it.
    older.setAttribute('aria-disabled', 'true');
    status.textContent = 'Loading wishes…';
    const focusFrom = before === undefined ? heading : older;
    const cannotLoad = 'Cannot load the wishlist. Return to the collection to try again.';
    const headers = {'X-Caskhead-Csrf': csrf};
    if (before !== undefined) headers['X-Caskhead-Before'] = before;
    try {
      const response = await fetch('/owner/wishlist', {
        method: 'GET', mode: 'same-origin', cache: 'no-store', redirect: 'error', signal: lifetime.signal,
        headers,
      });
      if (!isLive()) return;
      if (response.status !== 200) {
        const message = response.status === 401 ?
          (document.documentElement?.dataset?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.') : cannotLoad;
        showPage(message, [], undefined, focusFrom);
        return;
      }
      const page = await response.json();
      if (!isLive()) return;
      if (!Array.isArray(page?.wishes) || typeof page.more !== 'boolean' ||
          (page.more && !page.wishes.length)) throw new Error();
      const items = page.wishes.map(renderWish);
      const next = page.more ? page.wishes.at(-1).id : undefined;
      const count = items.length;
      const message = count ? `${count} ${count === 1 ? 'wish' : 'wishes'}.` :
        before === undefined ? 'No wishes in the wishlist.' : 'No older wishes.';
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
