#!/usr/bin/env python3
"""Fail when any user-facing string is missing in any language or left untranslated."""
import glob, json, pathlib, re, subprocess, sys, xml.etree.ElementTree as ET

ROOT = pathlib.Path(__file__).resolve().parent.parent
HERE = ROOT / 'translations'
LANGUAGES = ['de', 'en', 'es', 'fr', 'it', 'ja', 'pl', 'pt_BR', 'ru']
IGNORE_LITERALS = {'Tessera', 'PIN', 'CVV', 'SMS', 'MM/YY', 'X', '', ' '}
# Strings that read the same in a translation as in English without being untranslated.
IDENTICAL_ALLOWED = {
    '-----BEGIN OPENSSH PRIVATE KEY-----', '1 minute', '15 minutes', '2 minutes', 'App', 'Apps', 'Backup',
    'CVV', 'Code', 'Computer', 'Ctrl', 'Ctrl+L', 'Details', 'General', 'Hotkeys', 'Journal',
    'Journal (Ctrl+Shift+A)', 'KeePassXC', 'Chrome', 'Chromium', 'Firefox', 'LibreWolf', 'Brave', 'Vivaldi', 'Edge', 'Opera',
    'Samsung Internet', 'DuckDuckGo', 'Vanadium', '1Password', 'Bitwarden', 'Login', 'MM/YY', 'Name', 'Note', 'Notes', 'PIN',
    'Passkey', 'Passphrase', 'Password', 'SMS', 'Secret', '%1 s', 'Super+P', 'TOTP', 'Tessera', 'Visible',
    '1 login', '%1 logins', '1 note', '%1 notes', '1 passkey', '%1 passkeys',
    'Website', 'Websites', 'ssh-ed25519 AAAA…', 'tesserad: {error}', '{}: {error}', 'System', 'Wi-Fi', '2FA',
    'Link', 'Options', 'Notifications', 'Image', 'Version %1', 'Markdown', 'File',
}
CYRILLIC_TESSERA = re.compile(r'[Тт][её][сс][её][рp]', re.IGNORECASE)
JAPANESE_TESSERA = re.compile(r'テッセラ|テセラ')
LATIN_WORD = re.compile(r'[A-Za-z\u00C0-\u024F]+')
RELATIVE_TIME_SOURCES = {
    'just now', 'yesterday',
    '%1 min ago', '%1 h ago', '%1 d ago', '%1 days ago',
    '{n} min ago', '{n} h ago', '{n} d ago',
}


def product_problems(lang, src, text):
    problems = []
    # The configuration option and binary name are technical identifiers, not the product name.
    scan = re.sub(r'(?i)services\.tessera\.listen|tessera-desktop|\.tessera\b', '', text)
    if 'Т' in scan or 'т' in scan:
        if CYRILLIC_TESSERA.search(scan):
            problems.append(f'{lang}.ts: transliterated product name in translation of {src!r}: {text!r}')
    if JAPANESE_TESSERA.search(scan):
        problems.append(f'{lang}.ts: transliterated product name in translation of {src!r}: {text!r}')
    for word in LATIN_WORD.findall(scan):
        low = word.lower()
        if word in ('Tessera', 'tesserad'):
            continue
        if low.startswith(('tess', 'tesel', 'teser')) or low in ('tessère', 'tessérade'):
            problems.append(f'{lang}.ts: transliterated or declined product name in {src!r}: {text!r}')
            break
    if 'Tessera' in src and 'Tessera' not in text:
        problems.append(f'{lang}.ts: product name must stay "Tessera" in translation of {src!r}: {text!r}')
    if 'tesserad' in src and 'tesserad' not in text:
        problems.append(f'{lang}.ts: product name must stay "tesserad" in translation of {src!r}: {text!r}')
    return problems

def qml_contexts():
    out = {}
    for f in list(glob.glob(str(ROOT / 'qml' / '*.qml'))) + [str(ROOT / 'qml' / 'Groups.js')]:
        if f.endswith('TesseraPalette.qml'):
            continue
        sources = out.setdefault(pathlib.Path(f).stem, set())
        text = open(f).read()
        for m in re.finditer(r'\bqsTr\("((?:[^"\\]|\\.)*)"\)', text):
            try:
                sources.add(json.loads('"' + m.group(1) + '"'))
            except Exception:
                sources.add(m.group(1))
    return out

def qml_sources():
    return set().union(*qml_contexts().values())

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
        seen_in = {}
        for ctx in root.findall('context'):
            ctx_name = ctx.findtext('name')
            for msg in ctx.findall('message'):
                src = msg.findtext('source')
                if src is None:
                    continue
                seen_in.setdefault(src, set()).add(ctx_name)
                translation = msg.find('translation')
                text = (translation.text if translation is not None else '') or ''
                if translation is not None and msg.get('numerus') == 'yes':
                    forms = translation.findall('numerusform')
                    forms_expected = {'ja': 1, 'pl': 3, 'ru': 3}.get(lang, 2)
                    if len(forms) != forms_expected:
                        problems.append(f'{lang}.ts: {src!r} needs {forms_expected} plural forms, has {len(forms)}')
                    if any(not (form.text or '').strip() for form in forms):
                        problems.append(f'{lang}.ts: no translation for {src!r}')
                    text = ' '.join(form.text or '' for form in forms)
                if translation is not None and translation.attrib.get('type') in ('obsolete', 'unfinished', 'vanished') or not text.strip():
                    problems.append(f'{lang}.ts: no translation for {src!r}')
                else:
                    if lang != 'en' and text.strip() == src.strip() and re.search(r'[A-Za-z]{2,}', src):
                        if src not in IDENTICAL_ALLOWED:
                            problems.append(f'{lang}.ts: left untranslated: {src!r}')
                    if src in RELATIVE_TIME_SOURCES and text[:1].isupper():
                        problems.append(f'{lang}.ts: relative time starts with a capital inside a sentence: {text!r}')
                    problems.extend(product_problems(lang, src, text))
                seen[src] = True
        for src in sorted(expected - set(seen)):
            problems.append(f'{lang}.ts: missing source {src!r}')
        for src in sorted(rust - {src for src, names in seen_in.items() if 'rust' in names}):
            problems.append(f'{lang}.ts: Rust string {src!r} is not in the rust context')
        for ctx_name, sources in sorted(qml_contexts().items()):
            for src in sorted(src for src in sources if ctx_name not in seen_in.get(src, set())):
                problems.append(f'{lang}.ts: {src!r} is not in the {ctx_name} context, so the screen shows it in English')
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
