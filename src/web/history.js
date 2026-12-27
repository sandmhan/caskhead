// A browser may keep a live document in history despite Cache-Control: no-store.
// Leave no collection text or sign-out field in that document. On return, ask
// the server for a fresh page so logout and session expiry take effect.
window.addEventListener('pagehide', () => document.body?.replaceChildren());
window.addEventListener('pageshow', (event) => {
  if (event.persisted) location.reload();
});

window.addEventListener('DOMContentLoaded', () => {
  const collector = document.querySelector('.collector-header .cellar-skip');
  const skip = collector || document.querySelector('nav a.skip');
  if (!skip) return;
  const content = document.getElementById(collector ? 'collector-content' : skip.hash.slice(1));
  if (!content) return;
  skip.addEventListener('click', (event) => {
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    // Keep the exact native flight host URL. A fragment entry would also
    // let Back restore a stale Collection URL after in-place pagination.
    event.preventDefault();
    content.focus({preventScroll: true});
    content.scrollIntoView({block: 'start'});
  });
});
