// A browser may keep a live document in history despite Cache-Control: no-store.
// Leave no collection text or sign-out field in that document. On return, ask
// the server for a fresh page so logout and session expiry take effect.
window.addEventListener('pagehide', () => document.body?.replaceChildren());
window.addEventListener('pageshow', (event) => {
  if (event.persisted) location.reload();
});

window.addEventListener('DOMContentLoaded', () => {
  const skip = document.querySelector('.collector-header .cellar-skip');
  const content = document.getElementById('collector-content');
  if (!skip || !content) return;
  skip.addEventListener('click', (event) => {
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    // The native flight display's Back action requires the exact host URL.
    event.preventDefault();
    content.focus({preventScroll: true});
    content.scrollIntoView({block: 'start'});
  });
});
