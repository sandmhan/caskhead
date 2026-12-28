"""Synthetic archive and corruption tests for the source inventory export."""
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'packaging'))
import rust_sbom as sbom


class SourceBomTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.cache = Path(tmp.name)
        self.output = self.cache / 'bom.json'
        self.key = 'demo-crate-1.0.0+build.3'
        self.archive = self.cache / (self.key + '.crate')
        with tarfile.open(self.archive, 'w:gz') as archive:
            for name, content in [
                ('Cargo.toml', b'[package]\nname="demo-crate"\nversion="1.0.0+build.3"\nlicense="MPL-2.0"\n'),
                ('LICENSE.txt', b'synthetic license')]:
                item = tarfile.TarInfo(self.key + '/' + name)
                item.size = len(content)
                archive.addfile(item, BytesIO(content))
        self.sha = sha256(self.archive.read_bytes()).hexdigest()
        self.packages = {self.key: dict(name='demo-crate', version='1.0.0+build.3', checksum=self.sha)}
        pins = patch.multiple(sbom.notices, packages=lambda: self.packages,
                              EMBEDDED={}, MPL_CRATE=self.key)
        pins.start()
        self.addCleanup(pins.stop)

    def test_exact_archive_identity_scope_and_reproducibility(self):
        sbom.export(self.cache, self.output)
        first = self.output.read_bytes()
        doc = json.loads(first)
        self.assertEqual((doc['bomFormat'], doc['specVersion']), ('CycloneDX', '1.6'))
        self.assertEqual(doc['metadata']['lifecycles'], [{'phase': 'pre-build'}])
        self.assertNotIn('dependencies', doc)
        self.assertNotIn(str(self.cache).encode(), first)
        component, = doc['components']
        self.assertEqual(component['name'], 'demo-crate')
        self.assertEqual(component['version'], '1.0.0+build.3')
        self.assertEqual(component['purl'], 'pkg:cargo/demo-crate@1.0.0%2Bbuild.3')
        self.assertEqual(component['bom-ref'], component['purl'])
        self.assertEqual(component['hashes'], [{'alg': 'SHA-256', 'content': self.sha}])
        self.assertEqual(component['licenses'], [{'expression': 'MPL-2.0', 'acknowledgement': 'declared'}])
        self.assertEqual((component['type'], component['scope']), ('file', 'excluded'))
        with self.assertRaises(FileExistsError):
            sbom.export(self.cache, self.output)
        second = self.cache / 'again.json'
        sbom.export(self.cache, second)
        self.assertEqual(first, second.read_bytes())

    def test_archive_tampering_or_absence_never_emits_a_bom(self):
        self.archive.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'checksum'):
            sbom.export(self.cache, self.output)
        self.assertFalse(self.output.exists())
        self.archive.unlink()
        with self.assertRaises(FileNotFoundError):
            sbom.export(self.cache, self.output)
        self.assertFalse(self.output.exists())

    def test_missing_or_inconsistent_notice_data_is_rejected(self):
        manifest = json.loads(sbom.notices.assemble(self.cache)['manifest.json'])
        for bad in [{}, {self.key: {'declared': '', 'archive_sha256': self.sha}},
                    {self.key: {'declared': 'MIT', 'archive_sha256': '0' * 64}}]:
            manifest['crates'] = bad
            with self.subTest(bad=bad), patch.object(sbom.notices, 'assemble', return_value={
                    'manifest.json': json.dumps(manifest).encode()}), self.assertRaises(ValueError):
                sbom.export(self.cache, self.output)
            self.assertFalse(self.output.exists())

    def test_legacy_spelling_is_not_interpreted_as_spdx(self):
        item = sbom.component(self.packages[self.key], 'MIT/Apache-2.0')
        self.assertNotIn('licenses', item)
        self.assertEqual(item['properties'][0]['value'], 'MIT/Apache-2.0')


if __name__ == '__main__':
    unittest.main()
