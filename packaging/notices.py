# SPDX-FileCopyrightText: 2026 YesD3v
# SPDX-License-Identifier: LicenseRef-Yield-1.0
"""Writes THIRD-PARTY-NOTICES.txt (Windows) and THIRD-PARTY-NOTICES-LINUX.txt: what Yield is made with, and under which
licenses. What brings no license file of its own, or isn't a crate, is in licenses/.
"""
import json, os, re, subprocess, sys

root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGETS = {'windows': 'x86_64-pc-windows-msvc', 'linux': 'x86_64-unknown-linux-gnu'}


def cargo(*args): return subprocess.run(['cargo', *args], cwd=root, capture_output=True, check=True).stdout.decode()


def crates(target):
    """What ends up in the program (and what writes its code): not what's only needed for tests or build scripts."""
    # (The tree knows which features each system really uses, metadata knows where everything is.)
    seen = {tuple(l.split()[:2]) for l in cargo('tree', '--target', target, '-e', 'normal', '--prefix', 'none').splitlines() if l}
    every = {(p['name'], p['version']): p for p in json.loads(cargo('metadata', '--format-version', '1', '--filter-platform', target))['packages']}
    return {k: every[k] for n, v in seen if (k := (n, v.lstrip('v'))) in every and n != 'yield-music'}


def texts(p):
    d = os.path.dirname(p['manifest_path'])
    for f in sorted(os.listdir(d)):
        if re.match(r'(?i)(licen[sc]e|copying|unlicense|copyright)', f) and os.path.isfile(os.path.join(d, f)) and not f.endswith(('.rs', '.toml', '.html')):
            yield open(os.path.join(d, f), encoding='utf-8', errors='replace').read()


def read(name): return open(os.path.join(root, 'packaging', 'licenses', name + '.txt'), encoding='utf-8', errors='replace').read()


# Not crates: (what, which license)
MORE = {'windows': [], 'linux': [('Skia', 'BSD-3-Clause'), ('libjpeg-turbo (in Skia)', 'IJG AND BSD-3-Clause AND Zlib'), ('libpng (in Skia)', 'libpng-2.0'), ('zlib (in Skia)', 'Zlib'), ('Wuffs (in Skia)', 'MIT OR Apache-2.0'), ('Expat (in Skia)', 'MIT'),
                                 ('Fluent UI System Icons', 'MIT'), ('Inter', 'OFL-1.1'), ('Noto Emoji', 'OFL-1.1'), ('AppImage runtime (Yield.AppImage)', 'MIT')]}
OWN = {n: f for f in ('lofty, lofty_attr, ogg_pager', 'skia-safe, skia-bindings', 'openh264, openh264-sys2') for n in f.split(', ')}

for system, target in TARGETS.items():
    every = crates(target)
    out = ['THIRD-PARTY NOTICES', '', 'Yield is Copyright (C) 2026 YesD3v, under the Yield License,', 'version 3.0 (see LICENSE and NOTICE.md). Yield for %s also contains the' % system.title(),
           'open-source components below. Each stays under its own license.', '']
    found = {}  # the text without its line breaks: (the text, whose it is)
    def add(name, text):
        text = text.replace('\r\n', '\n').strip('\n')
        key = re.sub(r'\W+', ' ', text).strip().lower()
        if key: found.setdefault(key, (text, []))[1].append(name)
    for (name, version) in sorted(every):
        p = every[name, version]
        license = p['license'] or 'see below'
        out.append('  %-37s%s' % (f'{name} {version}', license if ' ' in license else license.replace('/', ' OR ')))
        own = list(texts(p)) or ([read(OWN[name])] if name in OWN else [])
        if not own: print(system, 'has no license text for', name, license)
        for t in own: add(name, t)
    if MORE[system]: out.append('')
    for name, license in MORE[system]:
        out.append('  %-37s%s' % (name, license)); add(re.sub(r' \(.*', '', name), read(re.sub(r' \(.*', '', name)))
    out.append('')
    for text, who in found.values():
        out += ['', '=' * 78, ', '.join(sorted(set(who), key=str.lower)), '=' * 78, '', text, '']
    file = 'THIRD-PARTY-NOTICES%s.txt' % ('' if system == 'windows' else '-LINUX')
    open(os.path.join(root, file), 'w', encoding='utf-8', newline='\n').write('\n'.join(out))
    print(file, len(every), 'crates,', len(found), 'texts,', os.path.getsize(os.path.join(root, file)) // 1024, 'KB')
