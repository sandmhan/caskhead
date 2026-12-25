"""Check the staged frontend, including in a clean CI checkout."""
from pathlib import Path
import subprocess


def git(*args):
    return subprocess.check_output(['git', *args])


rasters = {'.png', '.apng', '.jpg', '.jpeg', '.gif', '.webp', '.avif', '.bmp', '.tif', '.tiff', '.ico', '.heic', '.jxl'}
for entry in git('ls-files', '--stage', '-z', '--', 'frontend/').split(b'\0'):
    if not entry:
        continue
    meta, name = entry.split(b'\t', 1)
    path = Path(name.decode())
    oid = meta.split()[1]
    size = int(git('cat-file', '-s', oid))
    if path.is_relative_to('frontend/assets/large'):
        if size > 1024 or subprocess.run(
            ['git', 'lfs', 'pointer', '--check', '--strict', '--stdin'],
            input=git('cat-file', 'blob', oid),
        ).returncode:
            raise SystemExit(f'{path}: expected a canonical Git LFS pointer')
    elif path.suffix.lower() in rasters and size >= 1024 * 1024:
        raise SystemExit(f'{path}: move large images to frontend/assets/large/ and stage with LFS')
