#!/usr/bin/env python3
"""Fail when any user-facing string is missing in any language or left untranslated."""
import glob, json, pathlib, re, subprocess, sys, xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parent.parent
HERE = ROOT / 'translations'
LANGUAGES = ['de', 'en', 'es', 'fr', 'it', 'ja', 'pl', 'pt_BR', 'ru']
IGNORE_LITERALS = {'Tessera', 'PIN', 'CVV', 'SMS', 'MM/YY', 'X', '', ' '}

def qml_sources():
    out = set()
    for f in list(glob.glob(str(ROOT / 'qml' / '*.qml'))) + [str(ROOT / 'qml' / 'Groups.js')]:
        if f.endswith('TesseraPalette.qml'):
            continue
        text = open(f).read()
        for m in re.finditer(r'\bqsTr\("((?:[^"\\]|\\.)*)"\)', text):
            try:
                out.add(json.loads('"' + m.group(1) + '"'))
            except Exception:
                out.add(m.group(1))
    return out

def check_current():
    generated = subprocess.run([sys.executable, str(HERE / 'extract_rust.py')], capture_output=True, text=True)
    if generated.returncode != 0:
        return ['rust.cpp is stale: ' + (generated.stdout + generated.stderr).strip()]
    rust = set()
    for name in ['rust.cpp', 'daemon.cpp']:
        if (HERE / name).exists():
            rust |= set(re.findall(r'QT_TRANSLATE_NOOP\("rust", "((?:[^"\\]|\\.)*)"\)', (HERE / name).read_text()))
    expected = qml_sources() | rust
    problems = []
    for lang in LANGUAGES:
        path = HERE / f'{lang}.ts'
        if not path.exists():
            problems.append(f'missing catalogue {path.name}')
            continue
        root = ET.parse(path).getroot()
        seen = {}
        for ctx in root.findall('context'):
            for msg in ctx.findall('message'):
                src = msg.findtext('source')
                if src is None:
                    continue
                translation = msg.find('translation')
                text = (translation.text if translation is not None else '') or ''
                if translation is not None and translation.attrib.get('type') in ('obsolete', 'unfinished', 'vanished') or not text.strip():
                    problems.append(f'{lang}.ts: no translation for {src!r}')
                seen[src] = True
        for src in sorted(expected - set(seen)):
            problems.append(f'{lang}.ts: missing source {src!r}')
    return problems

def unwrapped_literals():
    pattern = re.compile(r'(?:(?:^|[{;]\s*)(?:text|label|title|placeholderText|placeholder|ToolTip\.text|Accessible\.name|extra)\s*:\s*)([^,\n}]*)')
    problems = []
    for f in glob.glob(str(ROOT / 'qml' / '*.qml')):
        if f.endswith('TesseraPalette.qml'):
            continue
        for number, line in enumerate(open(f), 1):
            if 'qsTr(' in line or 'property ' in line or 'objectName' in line or 'import ' in line:
                continue
            m = pattern.search(line)
            if not m:
                continue
            body = m.group(1)
            for lit in re.findall(r'"((?:[^"\\]|\\.)*)"', body):
                if lit in IGNORE_LITERALS or not re.search(r'[A-Za-z]{2,}', lit):
                    continue
                if re.fullmatch(r'[a-z0-9_.:#/\-]+', lit) or any(x in lit for x in ['://', '*.', '.qml', '.js', '.png', 'text/plain', 'application/']):
                    continue
                problems.append(f'{pathlib.Path(f).name}:{number}: not wrapped in qsTr: {lit!r}')
    return problems

if __name__ == '__main__':
    problems = check_current() + unwrapped_literals()
    if problems:
        print('\n'.join(problems))
        sys.exit(1)
    print(f'all {len(LANGUAGES)} languages cover every user-facing string')
