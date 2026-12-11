{
  lib,
  stdenv,
  python3,
  makeWrapper,
  kdePackages,
  tessera,
  util-linux,
  spectacle ? kdePackages.spectacle,
  zbar,
  libnotify,
}:

let
  python = python3.buildEnv.override {
    extraLibs = with python3.pkgs; [ pyqt6 ];
  };
in
stdenv.mkDerivation {
  pname = "tessera-overlay";
  version = "0.3.0";

  src = lib.cleanSource ./.;
  nativeBuildInputs = [
    makeWrapper
    kdePackages.wrapQtAppsHook
    util-linux
  ];
  buildInputs = with kdePackages; [
    qtbase
    qtdeclarative
    qtsvg
  ];

  dontConfigure = true;
  dontBuild = true;

  installPhase = ''
    runHook preInstall
    mkdir -p $out/share/tessera-overlay $out/share/applications $out/share/dbus-1/services
    install -m644 overlay.py tessera.py typer.py qr_import.py icons.py Overlay.qml OverlayButton.qml ChipStrip.qml EntryForm.qml EntryDetails.qml EntryIcon.qml GeneratedPasswords.qml GroupManager.qml Mark.qml TesseraPalette.qml TotpBadge.qml Search.js kwin-target.js qr-code.png $out/share/tessera-overlay/
    makeWrapper ${python}/bin/python3 $out/bin/tessera-import-qr \
      --add-flags "$out/share/tessera-overlay/qr_import.py" \
      --prefix PATH : ${
        lib.makeBinPath [
          spectacle
          zbar
          libnotify
        ]
      }
    makeWrapper ${python}/bin/python3 $out/bin/tessera-overlay \
      --add-flags "$out/share/tessera-overlay/overlay.py" \
      --set QT_STYLE_OVERRIDE Fusion \
      --set QQUICK_CONTROLS_STYLE Basic \
      --prefix PATH : ${
        lib.makeBinPath [
          spectacle
          zbar
        ]
      }
    substitute ${./overlay.desktop} $out/share/applications/dev.panzer.tessera.Overlay.desktop \
      --replace-fail '@out@' "$out"
    substitute ${./dbus.service} $out/share/dbus-1/services/dev.panzer.tessera.Overlay.service \
      --replace-fail '@out@' "$out"
    runHook postInstall
  '';

  doCheck = true;
  checkPhase = ''
    export QML2_IMPORT_PATH=${kdePackages.qtdeclarative}/lib/qt-6/qml
    export PATH=${lib.makeBinPath [ tessera ]}:$PATH
    QT_QPA_PLATFORM=offscreen PYTHONPATH=. ${python}/bin/python3 tests.py
  '';

  meta = {
    description = "Compact Tessera password picker for KDE Wayland";
    license = lib.licenses.gpl3Plus;
    mainProgram = "tessera-overlay";
    platforms = lib.platforms.linux;
  };
}
