{
  lib,
  rustPlatform,
  cmake,
  llvmPackages,
  python3,
  qt6,
  libGL,
  tessera,
}:

let
  qt = qt6.env "qt-tessera-desktop" (
    with qt6;
    [
      qtdeclarative
      qtsvg
    ]
  );
in
rustPlatform.buildRustPackage {
  pname = "tessera-desktop";
  version = "0.4.0";

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.difference (lib.fileset.unions [
      ../Cargo.toml
      ../api
      ../core
      ../icons
      ../docs/logo.svg
      ./.
    ]) (lib.fileset.unions [
      ../core/fuzz
      ./package.nix
    ]);
  };
  buildAndTestSubdir = "desktop";
  cargoRoot = "desktop";
  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [
    cmake
    llvmPackages.bintools
    qt
    qt6.wrapQtAppsHook
  ];
  buildInputs = [
    libGL
    qt6.qtbase
    qt6.qtdeclarative
    qt6.qtsvg
    qt6.qtwayland
  ];
  nativeCheckInputs = [
    python3
    tessera
    qt6.qtdeclarative
  ];
  dontUseCmakeConfigure = true;

  preBuild = ''
    export QMAKE=${qt}/bin/qmake
  '';
  preCheck = ''
    export HOME=$TMPDIR
    export TESSERAD=${lib.getExe' tessera "tesserad"}
  '';
  postCheck = ''
    python3 desktop/translations/check.py
    QT_QPA_PLATFORM=offscreen QML_XHR_ALLOW_FILE_READ=1 \
      QML2_IMPORT_PATH=${qt6.qtdeclarative}/${qt6.qtbase.qtQmlPrefix} \
      qmltestrunner -input desktop/qml/tests
  '';

  postInstall = ''
    install -Dm644 docs/logo.svg $out/share/icons/hicolor/scalable/apps/dev.panzer.tessera.Desktop.svg
    install -Dm644 desktop/data/dev.panzer.tessera.Desktop.xml $out/share/mime/packages/dev.panzer.tessera.Desktop.xml
    mkdir -p $out/share/applications $out/share/dbus-1/services
    substitute desktop/data/dev.panzer.tessera.Desktop.desktop $out/share/applications/dev.panzer.tessera.Desktop.desktop \
      --replace-fail '@out@' "$out"
    substitute desktop/data/dev.panzer.tessera.Desktop.service $out/share/dbus-1/services/dev.panzer.tessera.Desktop.service \
      --replace-fail '@out@' "$out"
    install -d $out/share/tessera-desktop/translations
    install -m644 desktop/translations/*.qm $out/share/tessera-desktop/translations/
  '';

  meta = {
    description = "Tessera on the Linux desktop: a compact window that types and copies passwords and one-time codes";
    license = lib.licenses.gpl3Plus;
    mainProgram = "tessera-desktop";
    platforms = lib.platforms.linux;
  };
}
