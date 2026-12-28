"""Write an offline CycloneDX 1.6 inventory of verified Rust source archives."""
import argparse
import json
from pathlib import Path
import sys
import tarfile
from urllib.parse import quote

# Support isolated execution (-I) without installing either release tool.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_notices as notices


def component(package, declared):
    name, version = package['name'], package['version']
    purl = f'pkg:cargo/{quote(name, safe="")}@{quote(version, safe="")}'
    # Scope applies to the archive file, not code that may be compiled from it.
    item = {'type': 'file', 'scope': 'excluded', 'name': name, 'version': version,
            'bom-ref': purl, 'purl': purl,
            'hashes': [{'alg': 'SHA-256', 'content': package['checksum']}]}
    if not isinstance(declared, str) or not declared.strip():
        raise ValueError('missing license declaration: ' + name)
    if '/' in declared:
        # Legacy Cargo spellings are not SPDX expressions. Do not pick a license.
        item['properties'] = [{'name': 'caskhead:cargo:declared-license', 'value': declared}]
    else:
        item['licenses'] = [{'expression': declared, 'acknowledgement': 'declared'}]
    return item


def export(cache, output):
    # Regenerate from verified archives, never from a supplied manifest or directory.
    data = notices.assemble(cache)['manifest.json']
    manifest = json.loads(data)
    packages = notices.packages()
    records = manifest['crates']
    if records.keys() != packages.keys():
        raise ValueError('notice inventory differs from the locked build inputs')
    items = []
    for key, package in sorted(packages.items()):
        record = records[key]
        if record['archive_sha256'] != package['checksum']:
            raise ValueError('notice digest differs from lock: ' + key)
        items.append(component(package, record['declared']))

    properties = {
        'inventory': 'Caskhead Rust source archives only; not a release or runtime BOM',
        'scope': 'Excluded refers only to .crate inputs; compiled linkage is unknown',
        'omissions': 'OS and image packages, toolchain, native components inside crates, '
                     'frontend, runtime and installation artifacts',
        'cargo-lock-sha256': manifest['cargo_lock_sha256'],
        'cargo-toml-sha256': manifest['cargo_toml_sha256'],
        'notice-manifest-sha256': notices.digest(data),
    }
    document = {
        '$schema': 'http://cyclonedx.org/schema/bom-1.6.schema.json',
        'bomFormat': 'CycloneDX', 'specVersion': '1.6', 'version': 1,
        'metadata': {'lifecycles': [{'phase': 'pre-build'}],
                     'properties': [{'name': 'caskhead:' + k, 'value': v}
                                    for k, v in properties.items()]},
        'components': items,
    }
    encoded = (json.dumps(document, indent=2, sort_keys=True) + '\n').encode()
    with output.open('xb') as stream:
        stream.write(encoded)
    return len(items)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path, help='new JSON file outside the checkout')
    parser.add_argument('--cache', required=True, type=Path, help='directory of cached *.crate archives')
    args = parser.parse_args()
    try:
        print(export(args.cache, args.output), 'source archives')
    except (ValueError, KeyError, OSError, tarfile.TarError) as error:
        parser.error(str(error))
