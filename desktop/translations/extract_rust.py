#!/usr/bin/env python3
"""Collect user-facing Rust strings into rust.cpp for lupdate and verify it is current."""
import glob, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
EXCLUDE = {
    'The desktop\'s focus setting cannot be watched: {error}','The KWin script is gone, KWin reads its focus settings again','Auto-Type loses its window, the focus goes to: {kind}','Auto-Type stopped: {reason}','Auto-Type stopped: {reason} (active: {}, focus policy: {})','The quick window closes: {reason}','a QR code is read from the screen','a file is imported in the main window','a value is typed','a value was copied','a website opens','asked to from outside','asked to show it again','follows mouse','its shortcut again','strictly under mouse','the entry opens in the main window','the main window opens','the vault is locked','under mouse',
    'X-Cinnamon','Cinnamon','MATE','Super+','Ctrl+Alt+P','this system installs updates by itself','internet explorer',
    'A browser keeps the entry of the Tessera helper: {error}','A request to the running Tessera failed: {error}','Accessibility','Another Tessera already runs',
    'AppTranslocation','Arc/User Data','Auto-Type','BraveSoftware/Brave-Browser',
    'Browsers cannot find the Tessera helper: {error}','Cannot listen on {}: {error}','Cannot open the lock of Tessera: {error}','Cannot prepare the folder of Tessera: {error}',
    'Cannot start the Tessera service: {error}','Chromium','Google/Chrome','Library/Application Support',
    'LibreWolf','Microsoft Edge','Mozilla','Super+Ctrl+P',
    'The Tessera service did not answer','The Tessera service ended at once: {status}','The Tessera service ended, starting it again','The Tessera service is missing from the application',
    'The Tessera service keeps ending, it is not started again','The key {} is not on this keyboard','The login item stays: {error}','The permission of an earlier Tessera cannot be cleared: {error}','Tessera cannot remember the permissions of this build: {error}','ConsoleWindowClass',
    'Vivaldi','macOS did not register the shortcut','macOS has no shortcut settings for this program','macOS or another program already holds this shortcut',
    'process {owner}','the file dialog','the global shortcut','the login item',
    'the permissions','the running Desktop','the running Tessera refused the request','the screen capture',
    '{owner} holds Secure Input while Tessera types','{part} is refused: run Desktop through make -C desktop test (TESSERA_ISOLATED=1 and a private TESSERA_HOME)',
    'ActiveChanged','Another program already holds this shortcut ({error})','Auto-Type stopped: {} expected={expected:?} current={current:?}',
    'Cannot close the remote input session: {error}','Cannot close the shortcut session: {error}','Cannot load the interface from {url}',
    'Cannot prepare the KWin script: {error}','Cannot remove the screen capture {}: {error}','Cannot save the settings: {error}',
    'Could not import TOTP: {error}','Desktop error: {message}','Exec','F{number}','KWin does not report the active window, so search ignores it and Auto-Type cannot check it: {error}',
    'NameHasOwner','Notify','PrepareForSleep','ReloadConfig','Screenshot failed: {error}','Screen locks and sleep cannot be watched: {error}',"The desktop's animation setting cannot be watched: {error}",
    'Tessera returned {} entries','no such item','requests always serialize','{:.1} KiB','{:.1} MiB','{message} ({error})','{n} d ago','{n} h ago','{n} min ago','{rp}  ·  {name}','{size} B','{} d ago','{} h ago','{} min ago','{head} · {detail}',
    'The camera stopped: {reason}','The camera {name} sent no picture','The camera portal is not available: {error}','the picture format {} is not known','Camera','Video','Capture','Video/Source',
    'Tessera is closing; a desktop event was dropped','OpenGL is not available, so Tessera draws its windows in software','The running Tessera did not open its window: {error}','Another Tessera took the name first, its window is shown instead','Tessera is closing; a background answer was dropped',
    'Rust','RustQt','X-GNOME-Autostart-enabled=true','Cannot bind the global shortcut: {error}','Cannot change autostart: {error}',
    'Cannot keep the icon of {site}: {error}','Cannot open the shortcut settings: {error}','Cannot remember that the entry was used: {failure}',
    'A newer Tessera is installed, handing over to {command}','The newer Tessera did not start, this one stays: {error}','Tessera is closing; the hand-over ended','Another Tessera runs already','{program} ended right after its start',"the desktop's appearance","The desktop's light or dark setting cannot be watched: {error}",'The desktop portal cannot tell Tessera apart from other apps: {error}','Cannot register the {SERVICE} service: {error}',
    '{part} is refused: run Desktop through make -C desktop test (TESSERA_ISOLATED=1 and a private session bus)','the desktop portal registration','the running Desktop service',
    'the tray watcher','the KWin window script','desktop notifications','the screen capture portal','the Desktop service','the X11 shortcut grab',
    'RemoteDesktop','GlobalShortcuts','cargo test for desktop','TESSERA_ISOLATED','XDG_RUNTIME_DIR','DBUS_SESSION_BUS_ADDRESS',
    'Too many wrong passwords. Try again in ',
    'Wi-Fi ','network ','devices to update before the hidden space can change: ',
    'Firefox','LibreWolf','Brave','Chromium','Chrome','Edge','Vivaldi','connecting browsers','looking for browsers','Browsers cannot find the Tessera helper: {error}','Extensions','Local Extension Settings',
    'Tessera (*.tessera)','{} (*.tessera)','The file chooser portal failed, the Qt dialog opens instead: {error}','{uri} is not a local file',
    'disk is full','storage: ','cannot read','holds nothing','newer Tessera','not a Tessera backup','needs a password','needs the key file','needs the password','no entries','not a readable','the file path','is not a','is not a file',
    'X11 {what} failed: {error}','Auto-Type stopped: {message}','Remote input is not available: {error}',
    'Remote input failed: {error}','Remote input was not allowed: {response:?}','Remote input did not answer a key within {KEY_TIMEOUT:?}',
    'Get','GetAddress','GetChildren','GetState','GetNameOwner','GetConnectionUnixProcessID','Introspect','Name',
    'connection','flush','keyboard mapping','key','Super','Super+P','Super+Shift+P','Super+Shift+K','Layout','Model','Options','LevelThree','Mod5',
    'Cannot bind the global shortcut: {}','The global shortcut is not bound: {}','This desktop does not offer shortcut settings',
    'GNOME window tracking cannot reach the accessibility bus','GNOME window tracking cannot read the accessibility tree',
    'Ignored a window report that did not come from KWin','ActivationToken','ActionInvoked','NotificationClosed','The desktop ended the global shortcut session',
    'Cannot remember the remote input permission: {error}',
    'Cannot remember the keyboard layout: {error}','Cannot switch the keyboard layout back to the one in use before Auto-Type',
    'Switched the keyboard layout back after an interrupted Auto-Type','No keyboard layout of this session can type a character of the value',
    'Cannot switch the keyboard layout back after an interrupted Auto-Type yet','Cannot unload the KWin script: {error}','NameOwnerChanged','No keyboard shows its Caps Lock light, so Auto-Type cannot check Caps Lock','Cannot turn Caps Lock back on after Auto-Type','::capslock','brightness','Caps_Lock','The keyboard layouts of this desktop are unknown, so the value is typed as key symbols',
    'KWin restarted, its window reports are followed again','KWin restarts cannot be watched, so window reports stop after one: {error}',
    'Cleared the keys an interrupted Auto-Type left in the keyboard map','X11 has no free keycode to type with',
    'only compiled layouts are tried','No window on the accessibility bus is active','GNOME window tracking cannot read the accessibility tree: {error}','GNOME window tracking got no answer from the accessibility registry within {CALL_TIMEOUT:?}','no answer','The remote input session did not close: {error}','{summary} {body} ({error})','Could not import TOTP',
    'AEIOUaeiou ','AEIOUYaeiouyCcLlNnRrSsZz ','AEIOUaeiouCcGgHhJjSsWwYy ','ANOanoIiUu ','AaEeIiOoUu','AaEeGgIiOoUu','CcEeGgIZz',
    'AEIOUaeiouyY ','AaUu','OoUu','CcDdEeLlNnRrSsTtZz','CcGgKkLlNnRrSsTt','AaEeIiUu',
    'Cannot search the notes: {failure}','{label} ({url})',
    'A request to the running Tessera failed: {error}',
    'Accessibility',
    'Another Tessera already runs',
    'Another Tessera already runs: {error}',
    'Auto-Type',
    'Cache',
    'Cannot listen on {}: {error}',
    'Cannot open the lock of Tessera: {error}',
    'Cannot prepare the folder of Tessera: {error}',
    'Cannot start the Tessera service: {error}',
    'Desktop',
    'Library/Application Support',
    'Software\\Microsoft\\Windows\\CurrentVersion\\Run',
    'Super+Ctrl+P',
    'Tessera (*.tessera)\\0*.tessera\\0\\0',
    'Tessera Desktop',
    'TesseraWatcher',
    'The Tessera daemon did not start: {error}',
    'The Tessera service did not answer',
    'The Tessera service ended at once: {status}',
    'The Tessera service ended, starting it again',
    'The Tessera service is missing from the application',
    'The Tessera service keeps ending, it is not started again',
    'The key {} is not on this keyboard',
    'The permission of an earlier Tessera cannot be cleared: {error}',
    'The running Tessera did not end',
    'Windows did not accept the typed keys: {error}',
    'Windows does not report when it is locked: {}',
    'Windows has no page for this shortcut',
    'Windows refused {shortcut} with code {code}',
    'another program uses {shortcut}',
    'macOS did not register the shortcut',
    'macOS has no shortcut settings for this program',
    'macOS or another program already holds this shortcut',
    'process {owner}',
    'the file dialog',
    'the file dialog failed with code {code}',
    'the global shortcut',
    'the login item',
    'the permissions',
    'the running Desktop',
    'the running Tessera refused the request',
    'the screen capture',
    'the shortcut thread stopped',
    '{PROGRAM} ended with {status}',
    '{owner} holds Secure Input while Tessera types',
    '{part} is refused: a debug build runs only with TESSERA_ISOLATED=1, on a machine without a real vault',
    '{part} is refused: run Desktop through make -C desktop test (TESSERA_ISOLATED=1 and a private TESSERA_HOME)',
    '{shortcut} is not a usable shortcut',
    'The camera {} sent no picture',
    'AppsUseLightTheme','Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize',
    'devices to update before the hidden space can change','every device needs to update before the hidden space can change',
    '<a href=\\"{index}\\" style=\\"color:{};text-decoration:underline\\">{label}</a>','<span style=\\"font-family:monospace;background-color:{}\\">{}</span>',
}
SKIP = {'PageUp','PageDown','Backspace','Delete','Insert','Home','End','Space','Escape','Tab','Return','Print','Up','Down','Left','Right','Meta','Ctrl','Alt','Shift','Tessera','Username','Password','Notes','Expiry','CVV','PIN','Passphrase','Public key','Private key','Card holder','Card number','Website','Network','Passkey','Key ID','Imported TOTP','General','All'}

TRANSLATED_LABELS = ['Username','Password','Notes','Card holder','Card number','Expiry','CVV','PIN','Public key','Private key','Passphrase','Website','Network','Passkey','Username','Key ID','Imported TOTP','Name']

def words():
    out = set(TRANSLATED_LABELS)
    for f in glob.glob(str(ROOT / 'src/**/*.rs'), recursive=True):
        if f.endswith(('testing.rs', 'scenario.rs', 'extension.rs', 'browser_apps.rs')):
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