const backup = document.querySelector('#backup');
const confirmed = document.querySelector('#backup-confirm');
const download = document.querySelector('#backup-download');
const result = document.querySelector('#backup-result');
let releaseFile = () => {};
let active = true;
window.addEventListener('pagehide', () => {
  active = false;
  releaseFile();
});
confirmed.checked = false;
confirmed.addEventListener('change', () => {
  download.disabled = !confirmed.checked;
});

download.addEventListener('click', async () => {
  if (!confirmed.checked || backup.disabled) return;
  confirmed.checked = false;
  download.disabled = backup.disabled = true;
  result.textContent = 'Preparing full backup…';
  try {
    const response = await fetch('/owner/backup.zip', {
      method: 'POST', mode: 'same-origin', redirect: 'error',
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: {'Content-Type': 'application/x-www-form-urlencoded'},
      body: new URLSearchParams({csrf: document.querySelector('[name=csrf]').value, confirm: 'full'}),
    });
    if (response.status === 401) result.textContent = 'Session expired. Restart Caskhead to sign in.';
    else if (response.status === 408) result.textContent = 'Preparing the backup took too long. Keep previous backups.';
    else if (response.status === 413) result.textContent = 'The full backup exceeds the 64 MiB browser limit. No partial backup was saved.';
    else if (response.status === 429) result.textContent = 'Another download is in progress. Wait for it to finish.';
    else if (response.status === 200 && response.headers.get('Content-Type') === 'application/zip') {
      const file = await response.blob();
      if (!active) return;
      if (!file.size || file.size !== Number(response.headers.get('Content-Length'))) throw new Error();
      releaseFile();
      const link = document.createElement('a');
      link.download = 'caskhead.zip';
      link.href = URL.createObjectURL(file);
      const timer = setTimeout(() => releaseFile(), 30000);
      releaseFile = () => {
        clearTimeout(timer);
        URL.revokeObjectURL(link.href);
        releaseFile = () => {};
      };
      link.click();
      result.textContent = 'Check your downloads for caskhead.zip. Keep earlier backups until you verify this one.';
    } else throw new Error();
  } catch {
    result.textContent = 'Cannot download a full backup. Keep previous copies. Check the server, free space and original photos.';
  } finally {
    backup.disabled = false;
    result.focus();
  }
});
