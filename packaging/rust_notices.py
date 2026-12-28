"""Assemble or verify the reviewed Rust build-input notices, offline (Python 3.11+)."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from itertools import islice
from pathlib import Path, PurePosixPath
import stat
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
LOCK_SHA = '3151434361b49e8b056a74f189a38bf3e4932357889c45dae8545b918e059d49'
TOML_SHA = '397e89ef9907edf9752913b3b22a9cd13df093f68d7001a1b73c6677282c354e'
INPUTS_SHA = '666f8b11c76768b73bbfacec9a1367d124b95dec00a8050c1056e606801a1451'
MPL_CRATE = 'option-ext-0.2.0'
# Reviewed one-based inclusive lines in the checksum-pinned archives. Revisit
# even when just updating a patch version. These are not standalone files.
EMBEDDED = {
    'axum-0.8.9/src/extract/ws.rs': (750, 770),
    'futures-channel-0.3.34/src/mpsc/queue.rs': (1, 26),
    'libsqlite3-sys-0.40.0/sqlite3/sqlite3.c': (1, 45),
    'tower-0.5.3/src/load/peak_ewma.rs': (38, 42),
}

# Complement of the reviewed normal/build union in this exact lockfile only.
# Not a license allowlist or a general-purpose Cargo dependency resolver.
OUTSIDE = set('''aho-corasick android_system_properties anstyle-wincon bumpalo chrono
core-foundation-sys dotenvy hex iana-time-zone iana-time-zone-haiku js-sys libredox
num num-bigint num-complex num-integer num-iter num-rational once_cell_polyfill r-efi
redox_syscall redox_users regex regex-automata regex-syntax rxing rxing-one-d-proc-derive
sqlx-macros sqlx-macros-core unicode-segmentation wasi wasm-bindgen wasm-bindgen-macro
wasm-bindgen-macro-support wasm-bindgen-shared windows-core windows-implement
windows-interface windows-link windows-result windows-strings windows-sys zlib-rs'''.split())
LICENSE = ('LICENSE', 'LICENCE', 'UNLICENSE', 'COPYING')
NOTICES = ('NOTICE', 'COPYRIGHT', 'AUTHORS', 'PATENTS', 'THIRD_PARTY', 'THIRD-PARTY')


def digest(data):
    return sha256(data).hexdigest()


def packages():
    lock = (ROOT / 'Cargo.lock').read_bytes()
    if digest(lock) != LOCK_SHA or digest((ROOT / 'Cargo.toml').read_bytes()) != TOML_SHA:
        raise ValueError('Cargo inputs changed; repeat the dependency and license audit')
    result = {}
    for package in tomllib.loads(lock.decode())['package']:
        name = package['name']
        if name == 'caskhead' or name in OUTSIDE:
            continue
        if package.get('source') != 'registry+https://github.com/rust-lang/crates.io-index':
            raise ValueError('unexpected source for ' + name)
        result[name + '-' + package['version']] = package
    if digest(('\n'.join(sorted(result)) + '\n').encode()) != INPUTS_SHA:
        raise ValueError('build input inventory differs from audit')
    return result


def crate_files(cache, key, package):
    path = cache / (key + '.crate')
    if path.is_symlink() or path.stat().st_size > 32 * 1024 * 1024 or not path.is_file():
        raise ValueError('expected a bounded regular archive: ' + key)
    data = path.read_bytes()
    if digest(data) != package['checksum']:
        raise ValueError('archive checksum mismatch: ' + key)

    files = {}
    has_license = False
    manifest = None
    with tarfile.open(fileobj=BytesIO(data), mode='r:gz') as archive:
        for member in archive:
            if member.isdir():
                continue
            parts = member.name.split('/')
            if (not member.isfile() or len(parts) < 2 or parts[0] != key or '\\' in member.name
                    or any(p in ('', '.', '..') for p in parts)):
                raise ValueError('unsafe crate member: ' + key)
            relative = PurePosixPath(*parts[1:])
            name = relative.name.upper()
            license_file = name.startswith(LICENSE) or 'LICENSES' in relative.parts[:-1]
            if str(relative) == 'Cargo.toml':
                manifest = tomllib.loads(archive.extractfile(member).read().decode())['package']
            elif license_file or name.startswith(NOTICES):
                text = archive.extractfile(member).read()
                if not text.strip():
                    raise ValueError('empty notice: ' + member.name)
                files['crates/' + member.name] = text
                has_license |= license_file
            elif member.name in EMBEDDED:
                first, last = EMBEDDED[member.name]
                with archive.extractfile(member) as stream:
                    lines = list(islice(stream, first - 1, last))
                if len(lines) != last - first + 1:
                    raise ValueError('incomplete embedded notice: ' + member.name)
                files['crates/' + member.name + '.notice.txt'] = b''.join(lines)
    if (not has_license or not manifest or not manifest.get('license')
            or any(manifest[k] != package[k] for k in ('name', 'version'))):
        raise ValueError('missing license or mismatched manifest: ' + key)
    if key == MPL_CRATE:
        if manifest['license'] != 'MPL-2.0' or 'crates/' + key + '/LICENSE.txt' not in files:
            raise ValueError('review MPL source access and license text')
        files['source/' + path.name] = data
    return manifest['license'], files


def assemble(cache):
    files, crates = {}, {}
    for key, package in sorted(packages().items()):
        expression, selected = crate_files(cache, key, package)
        files.update(selected)
        crates[key] = dict(declared=expression, archive_sha256=package['checksum'],
                           files={name: digest(text) for name, text in selected.items()})
    for member in EMBEDDED:
        if 'crates/' + member + '.notice.txt' not in files:
            raise ValueError('missing embedded notice: ' + member)
    manifest = dict(cargo_lock_sha256=LOCK_SHA, cargo_toml_sha256=TOML_SHA, crates=crates)
    files['manifest.json'] = (json.dumps(manifest, indent=2, sort_keys=True) + '\n').encode()
    files['README.txt'] = f'''Caskhead third-party Rust build inputs

See manifest.json for versions, upstream declarations and SHA-256 checksums.
See crates/ for original license and notice files. This includes build tools
and multiple targets, not a statement that all inputs are linked. The SQLite
3.54.1 amalgamation header is separate from the libsqlite3-sys wrapper license.

Source access under Mozilla Public License 2.0 sections 3.1 and 3.2:
The complete unmodified option-ext 0.2.0 source is provided alongside these
notices at source/{MPL_CRATE}.crate (gzip-compressed tar).
From this directory, unpack it into a new empty directory with:
  mkdir covered-source
  tar -xzf source/{MPL_CRATE}.crate -C covered-source
Archive SHA-256: {crates[MPL_CRATE]['archive_sha256']}
This source is governed by MPL 2.0. See crates/{MPL_CRATE}/LICENSE.txt.
Your rights in this source are not restricted by the executable's terms.
'''.encode()
    return files


def run(cache, output, verify):
    files = assemble(cache)
    if verify:
        actual = set()
        if output.is_symlink() or not output.is_dir():
            raise ValueError('expected a notice directory')
        # Unlike rglob, iterdir propagates failures to enumerate a subtree.
        pending = [output]
        while pending:
            for path in pending.pop().iterdir():
                mode = path.lstat().st_mode
                if stat.S_ISDIR(mode):
                    pending.append(path)
                elif stat.S_ISREG(mode):
                    actual.add(path.relative_to(output).as_posix())
                else:
                    raise ValueError('unexpected link or special file')
        if actual != files.keys():
            raise ValueError('missing or unexpected notice files')
        for name, content in files.items():
            path = output / name
            if path.stat().st_size != len(content) or path.read_bytes() != content:
                raise ValueError('notice differs: ' + name)
    else:
        output.mkdir()  # Never replace or merge an earlier bundle.
        for name, content in files.items():
            path = output / name
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open('xb') as stream:
                stream.write(content)
    return len(files)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('assemble', 'verify'))
    parser.add_argument('directory', type=Path)
    parser.add_argument('--cache', required=True, type=Path, help='directory of cached *.crate archives')
    args = parser.parse_args()
    try:
        print(args.action, run(args.cache, args.directory, args.action == 'verify'), 'files')
    except (ValueError, KeyError, OSError, tarfile.TarError) as error:
        parser.error(str(error))
