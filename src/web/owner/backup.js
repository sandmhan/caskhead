const backup = document.querySelector('#backup');
const confirmed = document.querySelector('#backup-confirm');
const download = document.querySelector('#backup-download');
const result = document.querySelector('#backup-result');
const nativeDesktop = document.documentElement?.hasAttribute?.('data-native-desktop');
const filesUnavailable = document.documentElement?.hasAttribute?.('data-native-files-unavailable');
const localBackupGuidance = 'No backup was downloaded. Keep earlier backups. ' +
  'Try caskhead backup --data-dir PATH --output NEW_ZIP with your collection’s data folder ' +
  'and a new filename in a private folder outside it. Archive limits still apply. ' +
  'If a ZIP is created, verify it with caskhead restore NEW_ZIP --preview.';
const nativeBackupGuidance = 'Keep earlier backups. For a local backup, close the app first if needed. ' +
  'Run caskhead backup --data-dir PATH --output NEW_ZIP with the same data directory as the app ' +
  'and a new filename in a private folder outside it. Archive limits still apply. ' +
  'Verify any completed ZIP with caskhead restore NEW_ZIP --preview before relying on it.';
let releaseFile = () => {};
let active = true;

// Check ZIP framing, not archive integrity. Full verification still requires restore preview.
async function hasZipFraming(file) {
  if (file.size < 22) return false;
  const head = new Uint8Array(await file.slice(0, 4).arrayBuffer());
  if (head[0] !== 0x50 || head[1] !== 0x4b || head[2] !== 3 || head[3] !== 4) return false;
  const tail = new Uint8Array(await file.slice(Math.max(0, file.size - 65557)).arrayBuffer());
  const view = new DataView(tail.buffer, tail.byteOffset, tail.byteLength);
  for (let i = tail.length - 22; i >= 0; i--) {
    if (view.getUint32(i, true) !== 0x06054b50 || i + 22 + view.getUint16(i + 20, true) !== tail.length) continue;
    const entries = view.getUint16(i + 8, true);
    const directorySize = view.getUint32(i + 12, true);
    const directoryOffset = view.getUint32(i + 16, true);
    // A local header is at least 30 bytes and each directory header at least 46.
    if (view.getUint16(i + 4, true) !== 0 || view.getUint16(i + 6, true) !== 0 ||
        entries === 0 || entries !== view.getUint16(i + 10, true) ||
        directoryOffset < 30 || directorySize < entries * 46 ||
        directoryOffset + directorySize !== file.size - tail.length + i) return false;
    const directory = new DataView(await file.slice(directoryOffset, directoryOffset + 4).arrayBuffer());
    return directory.getUint32(0, true) === 0x02014b50;
  }
  return false;
}

window.addEventListener('pagehide', () => {
  active = false;
  releaseFile();
});
confirmed.checked = false;
// The macOS preview refuses downloads; don't stage an archive it cannot save.
if (filesUnavailable) {
  confirmed.disabled = download.disabled = true;
  result.textContent = 'ZIP downloads are unavailable in this macOS preview. ' +
    'Close the Caskhead app, then start the separate browser service with caskhead serve --owner using the same data folder. ' +
    'Sign in and open Owner session to download a full backup.';
}
confirmed.addEventListener('change', () => {
  if (filesUnavailable || backup.disabled || !active) confirmed.checked = false;
  download.disabled = !confirmed.checked;
});

download.addEventListener('click', async () => {
  if (filesUnavailable || !active || !confirmed.checked || backup.disabled) return;
  confirmed.checked = false;
  download.disabled = backup.disabled = true;
  result.textContent = 'Preparing full backup…';
  result.focus();
  try {
    const response = await fetch('/owner/backup.zip', {
      method: 'POST', mode: 'same-origin', redirect: 'error',
      referrer: location.origin + '/', referrerPolicy: 'same-origin',
      headers: {'Content-Type': 'application/x-www-form-urlencoded'},
      body: new URLSearchParams({csrf: document.querySelector('[name=csrf]').value, confirm: 'full'}),
    });
    if (!active) return;
    if (response.status === 401) {
      result.textContent = document.documentElement?.dataset?.nativeRecovery ?? 'Session expired. Restart Caskhead to sign in.';
    } else if (response.status === 408) {
      result.textContent = nativeDesktop
        ? 'Backup preparation timed out (five-second deadline). No new ZIP was offered to save. ' +
          'Preparation may still be running. Wait before trying again in Desktop settings with fresh confirmation ' +
          `or using the command line. ${nativeBackupGuidance}`
        : 'Preparing the backup timed out. Preparation may still be running. ' +
          `Wait before trying again in the browser. ${localBackupGuidance}`;
    } else if (response.status === 413) {
      result.textContent = nativeDesktop
        ? 'A size limit blocked the backup. This could be the 64 MiB download limit in Desktop settings ' +
          'or another request or archive limit. No new ZIP was offered to save. ' +
          `Filters cannot shrink a full backup. ${nativeBackupGuidance}`
        : 'A size limit blocked the backup. This could be the 64 MiB browser download limit ' +
          `or another request or archive limit. ${localBackupGuidance}`;
    } else if (response.status === 429) {
      result.textContent = 'A CSV import, CSV download or backup is still in progress. Wait for it to finish.';
    } else if (response.status === 200 && response.headers.get('Content-Type') === 'application/zip') {
      const file = await response.blob();
      if (!active) return;
      if (!file.size || file.size !== Number(response.headers.get('Content-Length')) || !await hasZipFraming(file)) throw new Error();
      if (!active) return;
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
      result.textContent = nativeDesktop
        ? 'Backup prepared. If a save dialog opens, choose a new filename in a private folder outside the data directory. ' +
          'No new copy is saved if you cancel or no dialog opens. Keep earlier backups. Verify the completed ZIP before relying on it.'
        : 'Check your downloads for caskhead.zip. Keep earlier backups until you verify this one.';
    } else throw new Error();
  } catch {
    if (active) {
      result.textContent = nativeDesktop
        ? 'No new backup was confirmed. Preparation may still be running. ' +
          `Wait before trying again or using the command line. Check free space and original photos. ${nativeBackupGuidance}`
        : 'Cannot download a full backup. Keep previous copies. Check the server, free space and original photos.';
    }
  } finally {
    if (active) {
      confirmed.checked = false;
      download.disabled = true;
      backup.disabled = false;
      // The final message can wrap onto more lines. Reveal it only if the owner is still there.
      if (document.activeElement === result && document.hasFocus()) {
        result.scrollIntoView({block: 'nearest'});
      }
    }
  }
});
