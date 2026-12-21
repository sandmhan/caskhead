(() => {
  const strip = document.getElementById('christmas-strip');
  const button = document.getElementById('christmas-toggle');
  const state = document.getElementById('christmas-state');
  const {dataset} = document.documentElement;
  const preference = 'caskhead-christmas';
  let on = false;
  // Keep only the decoration preference across navigation in this tab.
  try { on = sessionStorage.getItem(preference) === 'on'; } catch { /* Storage is optional. */ }

  function render() {
    if (on) dataset.christmas = '';
    else delete dataset.christmas;
    button.setAttribute('aria-pressed', String(on));
    state.textContent = on ? 'On' : 'Off';
  }

  button.addEventListener('click', () => {
    on = !on;
    render();
    try { sessionStorage.setItem(preference, on ? 'on' : 'off'); } catch { /* Still works on this page. */ }
  });
  render();
  strip.hidden = false;
})();
