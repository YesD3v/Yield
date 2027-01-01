# SPDX-FileCopyrightText: 2026 YesD3v
# SPDX-License-Identifier: LicenseRef-Yield-1.0
"""Compares the language files with what the code says: python languages/check.py [--unused]

Every text in the code that looks like one for people has to be in all six files, with the same {0} {1} in it. (Russian
writes the forms a word takes after a number: {0:песня|песни|песен}.) What only
looks like one (an address, a color, something for the log) is in NOT_SAID below.
"""
import glob, json, os, re, sys

here = os.path.dirname(os.path.abspath(__file__))
root = os.path.dirname(here)


def literals(src):
    """(start, text) of every string in Rust code, without comments and tests."""
    cut = re.search(r'\n#\[cfg\(test\)\]\nmod tests', src)
    src = src[:cut.start()] if cut else src
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if src.startswith('//', i):
            i = src.find('\n', i)
            if i < 0: return
        elif src.startswith('/*', i): i = src.find('*/', i) + 2
        elif (m := re.compile(r'r(#*)"').match(src, i)) and not (src[i-1].isalnum() or src[i-1] == '_'):
            end = src.find('"' + m.group(1), m.end()); yield i, src[m.end():end]; i = end + 1 + len(m.group(1))
        elif c == '"':
            j = i + 1
            while src[j] != '"': j += 2 if src[j] == '\\' else 1
            yield i, unescape(src[i+1:j]); i = j + 1
        elif c == "'" and (m := re.compile(r"'(\\.[^']*|[^'\\])'").match(src, i)): i = m.end()
        else: i += 1


def unescape(s):
    s = re.sub(r'\\\n\s*', '', s)
    return re.sub(r'\\(u\{[0-9a-fA-F]+\}|.)', lambda m: chr(int(m.group(1)[2:-1], 16)) if m.group(1)[0] == 'u' else {'n': '\n', 't': '\t', 'r': '\r', '0': '\0'}.get(m.group(1), m.group(1)), s)


# Before a string that isn't for people.
SILENT = re.compile(r'(log\(&?|format!\(|log\(&format!\(|expect\(|panic!\(|assert!\(.*|println!\(|w!\(|h!\(|s!\(|include_str!\(|join\(&?|header\(|rename_all = |skip_serializing_if = |name\(|starts_with\(|ends_with\(|contains\(|strip_prefix\(|strip_suffix\(|find\(|split\(|Err\(|Error::Other\(|Error::Down\(|between\(.*|pointer\(|save\(|load\(|env::var(_os)?\(|env!\(|\[|== |=> |split_once\()$')
NOT_SAID = set(filter(None, open(os.path.join(here, 'not-said.txt'), encoding='utf-8').read().split('\n'))) if os.path.exists(os.path.join(here, 'not-said.txt')) else set()


def said():
    out = {}
    for f in sorted([f for f in glob.glob(root + '/src/*.rs') if not f.endswith('shots.rs')] + glob.glob(root + '/src/linux/*.rs')):
        src = open(f, encoding='utf-8').read()
        for at, text in literals(src):
            before = src[max(0, at-40):at]
            sure = re.search(r'\b(t|tf|T|here)\($|\bhere\("[^"]*", $', src[max(0, at-200):at])
            looks = re.match(r'[A-Z“({][^/=<>#\\]*$', text) and re.search(r'[a-z]{2}', text) and not re.match(r'[A-Z][A-Za-z]+/|M ?\d|Oem|Ctrl\+|\(\?i\)|Pictures\x00', text)
            # (What the settings' search also listens to.)
            sure = sure or os.path.basename(f) == 'settings.rs' and 'const FINDS' in src[:at] and at < src.index('];', src.index('const FINDS'))  and re.search(r'", $', before) and ' ' in text
            # (What's new is a list, and all of it is said.)
            sure = sure or os.path.basename(f) == 'news.rs' and looks and text not in NOT_SAID
            # (What's only for Linux talks to the desktop a lot, and that's not for people.)
            if sure or looks and os.sep + 'linux' not in f and '/linux' not in f and not SILENT.search(before) and text not in NOT_SAID:
                out.setdefault(text, '%s:%d' % (os.path.basename(f), src.count('\n', 0, at) + 1))
    return out


if __name__ == '__main__':
    sys.stdout.reconfigure(encoding='utf-8')
    texts, wrong = said(), 0
    parts = lambda s: sorted(set(re.findall(r'\{(\d+)\}', s)))
    for f in sorted(glob.glob(here + '/*.json')):
        have = json.load(open(f, encoding='utf-8'))
        missing = [k for k in texts if k not in have]
        misfit = [k for k, v in have.items() if parts(k) != parts(v) or any(f.count('|') != 2 or n not in parts(k) for n, f in re.findall(r'\{(\d+):([^}]*)\}', v))]
        unused = [k for k in have if k not in texts]
        print(f'{os.path.basename(f)}: {len(have)} texts, {len(missing)} missing, {len(misfit)} with other parts, {len(unused)} perhaps unused')
        if not wrong:
            for k in missing: print(f'   missing: {texts[k]}: {k!r}')
        for k in misfit: print(f'   parts: {k}')
        if '--unused' in sys.argv and f.endswith('de.json'):
            for k in unused: print(f'   unused: {k}')
        wrong += len(missing) + len(misfit)
    sys.exit(1 if wrong else 0)
