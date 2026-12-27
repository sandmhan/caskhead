// Only a display preference. Never copy session or collection state to storage.
(() => {
  const key = 'caskhead-appearance';
  const root = document.documentElement;
  function apply(mode) {
    if (mode === 'paper' || mode === 'night') root.dataset.appearance = mode;
    else delete root.dataset.appearance;
  }
  try { apply(sessionStorage.getItem(key)); } catch { /* system default */ }
  document.addEventListener('DOMContentLoaded', () => {
    const select = document.getElementById('appearance-mode');
    if (!select) return;
    select.value = root.dataset.appearance || 'system';
    select.addEventListener('change', () => {
      apply(select.value);
      try { sessionStorage.setItem(key, select.value); } catch {
        document.getElementById('appearance-status').textContent = 'Storage unavailable. This change applies only on this page.';
      }
    });
  }, {once: true});
})();
