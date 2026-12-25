for (const button of document.querySelectorAll('button[data-copy-bottle-id]')) {
  const reference = button.closest('.bottle-id-reference');
  const status = reference?.querySelector('[data-bottle-id-status]');
  const id = button.dataset.copyBottleId;
  if (!status || !/^[0-9a-f]{32}$/.test(id)) continue;

  button.addEventListener('click', async () => {
    status.textContent = '';
    let copied = false;
    try {
      await navigator.clipboard.writeText(id);
      copied = true;
    } catch {
      // Some native WebViews and browser contexts deny or omit clipboard access.
    }
    if (!reference.isConnected || !reference.open) return;
    if (copied) {
      status.textContent = 'Full Bottle ID copied.';
      return;
    }
    const text = reference.querySelector('p.bottle-id')?.firstChild;
    if (document.activeElement === button && text?.textContent.endsWith(id)) {
      const selection = document.getSelection();
      if (selection) {
        const end = text.textContent.length;
        const range = document.createRange();
        range.setStart(text, end - id.length);
        range.setEnd(text, end);
        selection.removeAllRanges();
        selection.addRange(range);
        status.textContent = 'Full Bottle ID selected. Use your copy shortcut to copy it.';
        return;
      }
    }
    status.textContent = 'Could not copy automatically. Select the full Bottle ID above and copy it manually.';
  });
  button.hidden = false;
}
