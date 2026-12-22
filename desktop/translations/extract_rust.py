#!/usr/bin/env python3
"""Collect user-facing Rust strings into rust.cpp for lupdate and verify it is current."""
import glob, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
EXCLUDE = {
    'ActiveChanged','Another program already holds this shortcut ({error})','Auto-Type stopped: {} expected={expected:?} current={current:?}',
    'Cannot close the remote input session: {error}','Cannot close the shortcut session: {error}','Cannot load the interface from {url}',
    'Cannot prepare the KWin script: {error}','Cannot remove the screen capture {}: {error}','Cannot save the settings: {error}',
    'Could not import TOTP: {error}','Desktop error: {message}','Exec','F{number}','KWin does not report the active window, so search ignores it and Auto-Type cannot check it: {error}',
    'NameHasOwner','Notify','PrepareForSleep','ReloadConfig','Screenshot failed: {error}','Screen locks and sleep cannot be watched: {error}',
    'Tessera returned {} entries','no such item','requests always serialize','{:.1} KiB','{:.1} MiB','{message} ({error})','{n} d ago','{n} h ago','{n} min ago','{rp}  ·  {name}','{size} B','{} d ago','{} h ago','{} min ago','{head} · {detail}',
    'Tessera is closing; a desktop event was dropped','OpenGL is not available, so Tessera draws its windows in software','The running Tessera did not open its window: {error}','Another Tessera took the name first, its window is shown instead','Tessera is closing; a background answer was dropped',
    'Rust','RustQt','X-GNOME-Autostart-enabled=true','Cannot bind the global shortcut: {error}','Cannot change autostart: {error}',
    'Cannot keep the icon of {site}: {error}','Cannot open the shortcut settings: {error}','Cannot remember that the entry was used: {failure}',
    'A newer Tessera is installed, handing over to {command}','Cannot ask D-Bus to reload its services: {error}','The desktop portal cannot tell Tessera apart from other apps: {error}','Cannot register the {SERVICE} service: {error}',
    '{part} is refused: run Desktop through make -C desktop test (TESSERA_ISOLATED=1 and a private session bus)','the desktop portal registration','the running Desktop service',
    'the tray watcher','the KWin window script','desktop notifications','the screen capture portal','the Desktop service','the X11 shortcut grab',
    'RemoteDesktop','GlobalShortcuts','cargo test for desktop','TESSERA_ISOLATED','XDG_RUNTIME_DIR','DBUS_SESSION_BUS_ADDRESS',
    'Too many wrong passwords. Try again in ',
    'Tessera (*.tessera)','The file chooser portal failed, the Qt dialog opens instead: {error}','{uri} is not a local file',
    'cannot read','holds nothing','needs the key file','needs the password','no entries','not a readable','the file path','is not a','is not a file',
}
SKIP = {'PageUp','PageDown','Backspace','Delete','Insert','Home','End','Space','Escape','Tab','Return','Print','Up','Down','Left','Right','Meta','Ctrl','Alt','Shift','Tessera','Username','Password','Notes','Expiry','CVV','PIN','Passphrase','Public key','Private key','Card holder','Card number','Website','Network','Passkey','Key ID','Imported TOTP','General','All'}

TRANSLATED_LABELS = ['Username','Password','Notes','Card holder','Card number','Expiry','CVV','PIN','Public key','Private key','Passphrase','Website','Network','Passkey','Username','Key ID','Imported TOTP']

def words():
    out = set(TRANSLATED_LABELS)
    for f in glob.glob(str(ROOT / 'src/**/*.rs'), recursive=True):
        if f.endswith('testing.rs') or f.endswith('scenario.rs'):
            continue
        s = open(f).read()
        i = s.find('#[cfg(test)]\nmod tests')
        body = s[:i] if i > 0 else s
        for m in re.finditer(r'\btr(?:n)?\("((?:[^"\\]|\\.)*)"', body):
            out.add(m.group(1))
        for m in re.finditer(r'"((?:[^"\\]|\\.)*)"', body):
            lit = m.group(1)
            if lit in SKIP or lit in EXCLUDE or len(lit) < 3: continue
            if '\\n' in lit or ('%' in lit and '{' in lit): continue
            if not re.search(r'[A-Za-z]{2,}', lit): continue
            if not (' ' in lit or (lit[0].isupper() and any(c.islower() for c in lit))): continue
            if any(x in lit for x in ['://','.ini','application/','text/plain','org.','dev.panzer','tessera-desktop','.qm','@out@','{SERVICE}','Desktop Entry','Name=','Exec=','Type=','Comment=','--service','Usage:','http','X11','D-Bus']): continue
            out.add(lit)
    return sorted(x for x in out if x.strip())

def esc(s): return s.replace('\\','\\\\').replace('"','\\"')

def render():
    return '// Generated list of user-facing strings from Rust for lupdate. Regenerate with translations/extract_rust.py\n' + ''.join(f'QT_TRANSLATE_NOOP("rust", "{esc(x)}")\n' for x in words())

if __name__ == '__main__':
    target = pathlib.Path(__file__).resolve().parent / 'rust.cpp'
    generated = render()
    if '--write' in sys.argv:
        target.write_text(generated)
    elif target.read_text() != generated:
        sys.exit('rust.cpp is out of date; run desktop/translations/extract_rust.py --write')