// A browser may keep a live document in history despite Cache-Control: no-store.
// Leave no collection text or sign-out field in that document. On return, ask
// the server for a fresh page so logout and session expiry take effect.
window.addEventListener('pagehide', () => document.body?.replaceChildren());
window.addEventListener('pageshow', (event) => {
  if (event.persisted) location.reload();
});
