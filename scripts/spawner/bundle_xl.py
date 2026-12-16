"""Bundle only original XL art and the installer's hashes in a local HTML builder."""
import base64
import gzip
import hashlib
import json
from pathlib import Path
import sys
from zipfile import ZipFile

source, dest = map(Path, sys.argv[1:])
if hashlib.sha256(source.read_bytes()).hexdigest() != '4c46056ce844fa1d8a39963de0a97f576ce26d057e6ff070681027bb148abf81':
    raise SystemExit('Expected Boneyard-XL-0.1.1.zip')
with ZipFile(source) as z:
    files = {name: z.read(name) for name in ('XL.geometry', 'XL.jpg', 'XL.walk.toml', 'XL.toml')}
assert not any(files['XL.geometry'][24:21528])
edits = [
    ['dozer_xl', 'dozer_boneyardxl'],
    ['# Dozer XL six-speed tuning. Only the XL configuration is overridden.', '# Boneyard XL | local six-speed configuration'],
    ['[-1.35, -0.405, 4.545]', '[-1.24, -0.403, 4.456]']
]
for sign in ('', '-'):
    edits.extend([
        [f'-2.031, {sign}0.615, 4.5525', f'-2.009, {sign}0.719, 4.611'],
        [f'-5.6115, {sign}0.855, 4.44', f'-5.389, {sign}0.931, 4.58'],
        [f'-5.3055, {sign}1.245, 2.67', f'-5.449, {sign}0.754, 2.422'],
    ])


def enc(data):
    return base64.b64encode(data).decode('ascii')


rig = '9e0366f6ab450c53cfb0f316ff7a824ca93b19d5fb614e5d522e0e3154b81278'
art = dict(
    base='699521b1dbca96c051c42d328341198a5bd2c3590e3ccbaaecd7420676c35f3a',
    rig=rig, tune='a4eb849e31d2679a40001e31af5433c0f9eb05903fe0f35efe5dcde5f6f1f43c',
    payload=enc(gzip.compress(files['XL.geometry'], mtime=0)),
    card=enc(files['XL.toml']), walk=enc(files['XL.walk.toml']), image=enc(files['XL.jpg']),
    edits=edits, outputs=[
        ['mod.toml', '6026b2101175a2f5a4de137af82946c9ac0c24ac1a7c898858e91f73c47fc584'],
        ['machines/dozer_boneyardxl.mesh', '0a230ffbf157e95df77f525e066ccd076dc5343ec8c2f829e536a525257d6907'],
        ['machines/dozer_boneyardxl.toml', 'c84cb38d9b385949842e09dbf9788d4ba28d6531135816e8cdbf09aefa1f10cf'],
        ['machines/dozer_boneyardxl_rig.toml', rig],
        ['machines/dozer_boneyardxl.walk.toml', 'cb746705cca12e69659d930d99cecc53f159dbbec343ecc01aee9eece8d38dcf'],
        ['ui/spawner/dozer_boneyardxl.jpg', '486688e887602dca30f0af8867cb2e2e6b479c99d1f1f0c07f6c119aa86694f3']
    ])
template = Path(__file__).with_name('BoneyardXL.template.html').read_text(encoding='utf8')
dest.write_text(template.replace('/* BUNDLE */ null', json.dumps(art)), encoding='utf8', newline='\n')
