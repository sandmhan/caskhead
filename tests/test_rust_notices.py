"""Offline tests with small synthetic crate archives (no Cargo required)."""
import hashlib
import io
import os
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'packaging'))
import rust_notices as notices


def digest(data):
    return hashlib.sha256(data).hexdigest()


class NoticesTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.out = self.root / 'output'
        self.cache = self.root / 'cache'
        self.cache.mkdir()
        self.key = 'sample-1.0.0'
        self.path = self.cache / (self.key + '.crate')
        self.files = {'Cargo.toml': b'[package]\nname="sample"\nversion="1.0.0"\nlicense="MIT"\n',
                      'LICENSE': b'example text\r\n', 'src/sub/NOTICE.txt': b'credit',
                      'COPYRIGHT': b'authors', 'LICENSES/data.txt': b'additional terms',
                      'src/lib.rs': b'not a notice'}

    def archive(self):
        with tarfile.open(self.path, 'w:gz') as archive:
            for name, data in self.files.items():
                info = tarfile.TarInfo(self.key + '/' + name)
                info.size = len(data)
                archive.addfile(info, io.BytesIO(data))
        return dict(name='sample', version='1.0.0', checksum=digest(self.path.read_bytes()))

    def test_assemble_verify_detects_tampering_and_refuses_overwrite(self):
        self.files['Cargo.toml'] = self.files['Cargo.toml'].replace(b'MIT', b'MPL-2.0')
        self.files['LICENSE.txt'] = self.files.pop('LICENSE')
        package = self.archive()
        with patch.object(notices, 'packages', return_value={self.key: package}), \
                patch.object(notices, 'EMBEDDED', {}), patch.object(notices, 'MPL_CRATE', self.key):
            notices.run(self.cache, self.out, verify=False)
            notices.run(self.cache, self.out, verify=True)
            folder = self.out / 'crates' / self.key
            for name in ('LICENSE.txt', 'COPYRIGHT', 'LICENSES/data.txt', 'src/sub/NOTICE.txt'):
                self.assertEqual((folder / name).read_bytes(), self.files[name])
            self.assertFalse((folder / 'src/lib.rs').exists())
            self.assertEqual((self.out / 'source' / self.path.name).read_bytes(), self.path.read_bytes())
            self.assertNotIn(str(self.root), (self.out / 'manifest.json').read_text())
            with self.assertRaises(FileExistsError):
                notices.run(self.cache, self.out, verify=False)
            extra = self.out / 'extra'
            extra.write_text('extra')
            with self.assertRaises(ValueError):
                notices.run(self.cache, self.out, verify=True)
            extra.unlink()
            license_file = folder / 'LICENSE.txt'
            license_file.write_text('tampered')
            with self.assertRaises(ValueError):
                notices.run(self.cache, self.out, verify=True)
            license_file.unlink()
            license_file.symlink_to(self.path)
            with self.assertRaises(ValueError):
                notices.run(self.cache, self.out, verify=True)
            license_file.unlink()
            with self.assertRaises(ValueError):
                notices.run(self.cache, self.out, verify=True)

    def test_inaccessible_subtree_cannot_hide_unexpected_files(self):
        hidden = self.out / 'extra'
        hidden.mkdir(parents=True)
        (hidden / 'unexpected').write_bytes(b'unexpected')
        (self.out / 'expected').write_bytes(b'ok')

        def guard(enumerate_directory):
            def checked(path):
                if Path(path) == hidden:
                    raise PermissionError('unreadable subtree')
                return enumerate_directory(path)
            return checked

        # Cover both listdir and scandir implementations, even as root.
        with patch.object(notices, 'assemble', return_value={'expected': b'ok'}), \
                patch.object(os, 'scandir', guard(os.scandir)), \
                patch.object(os, 'listdir', guard(os.listdir)):
            with self.assertRaisesRegex(PermissionError, 'unreadable subtree'):
                notices.run(self.cache, self.out, verify=True)

    def test_corrupt_or_missing_archive_fails_without_output(self):
        package = self.archive()
        with patch.object(notices, 'packages', return_value={self.key: package}):
            self.path.write_bytes(b'modified')
            with self.assertRaisesRegex(ValueError, 'checksum'):
                notices.run(self.cache, self.out, verify=False)
            self.path.unlink()
            with self.assertRaises(OSError):
                notices.run(self.cache, self.out, verify=False)
        self.assertFalse(self.out.exists())

    def test_embedded_notice_is_preserved_verbatim(self):
        self.files['src/lib.rs'] = b'code\n// credit\r\n// conditions\ncode\n'
        package = self.archive()
        with patch.object(notices, 'EMBEDDED', {self.key + '/src/lib.rs': (2, 3)}):
            _, files = notices.crate_files(self.cache, self.key, package)
            self.assertEqual(files['crates/' + self.key + '/src/lib.rs.notice.txt'],
                             b'// credit\r\n// conditions\n')

    def test_invalid_source(self):
        for scenario in ('missing license', 'manifest mismatch', 'unsafe path'):
            with self.subTest(scenario=scenario):
                before = self.files.copy()
                if scenario == 'missing license':
                    self.files = {'Cargo.toml': self.files['Cargo.toml'], 'NOTICE': b'alone'}
                elif scenario == 'manifest mismatch':
                    self.files['Cargo.toml'] = self.files['Cargo.toml'].replace(b'sample', b'other')
                else:
                    self.files['../LICENSE'] = b'escape'
                package = self.archive()
                with self.assertRaises(ValueError):
                    notices.crate_files(self.cache, self.key, package)
                self.files = before

    def test_scope_is_pinned(self):
        packages = notices.packages()
        self.assertEqual(len(packages), 165)
        self.assertIn('option-ext-0.2.0', packages)
        self.assertNotIn('rxing-0.9.4', packages)
        for pin in ('LOCK_SHA', 'TOML_SHA', 'INPUTS_SHA'):
            with self.subTest(pin=pin), patch.object(notices, pin, '0' * 64):
                with self.assertRaises(ValueError):
                    notices.packages()


if __name__ == '__main__':
    unittest.main()
