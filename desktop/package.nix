{
  lib,
  rustPlatform,
  cmake,
  llvmPackages,
  python3,
  qt6,
  libGL,
  libxkbcommon,
  tessera,
  dbus,
  xorg-server,
  xvfb-run,
  at-spi2-core,
  glib,
  gobject-introspection,
  xclip,
  libX11,
  libXtst,
  makeFontsConf,
  dejavu_fonts,
}:

let
  python = python3.withPackages (ps: [ ps.pygobject3 ps.pyatspi ]);
  fonts = makeFontsConf { fontDirectories = [ dejavu_fonts ]; };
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
  version = (lib.importTOML ../Cargo.toml).workspace.package.version;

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
    libxkbcommon
    qt6.qtbase
    qt6.qtdeclarative
    qt6.qtsvg
    qt6.qtwayland
  ];
  nativeCheckInputs = [
    python
    tessera
    qt6.qtdeclarative
    dbus
    xorg-server
    xvfb-run
    at-spi2-core
    glib
    gobject-introspection
    xclip
    dejavu_fonts
    libX11
    libXtst
  ];
  dontUseCmakeConfigure = true;

  preBuild = ''
    export QMAKE=${qt}/bin/qmake
  '';
  preCheck = ''
    export HOME=$TMPDIR
    export TESSERA_ISOLATED=1
    export XDG_RUNTIME_DIR=$TMPDIR/run
    mkdir -p "$XDG_RUNTIME_DIR"
    chmod 700 "$XDG_RUNTIME_DIR"
    bus=$(dbus-daemon --config-file=${dbus}/share/dbus-1/session.conf --fork --print-address=1 --print-pid=1)
    export DBUS_SESSION_BUS_ADDRESS=$(printf '%s\n' "$bus" | sed -n 1p)
    export TESSERAD=${lib.getExe' tessera "tesserad"}
  '';
  postCheck = ''
    desktop_bin=$(find . -type f -path '*/release/tessera-desktop' -perm -u+x | head -n 1)
    test -n "$desktop_bin"
    python3 desktop/translations/check.py
    python3 desktop/tests/smoke.py "$desktop_bin"
    QT_QPA_PLATFORM=offscreen QML_XHR_ALLOW_FILE_READ=1 \
      QML2_IMPORT_PATH=${qt6.qtdeclarative}/${qt6.qtbase.qtQmlPrefix} \
      qmltestrunner -input desktop/qml/tests
    TESSERA_LIBX11=${libX11}/lib/libX11.so.6 \
      TESSERA_LIBXTST=${libXtst}/lib/libXtst.so.6 \
      TESSERA_AT_SPI_LAUNCHER=${at-spi2-core}/libexec/at-spi-bus-launcher \
      TESSERA_AT_SPI_REGISTRYD=${at-spi2-core}/libexec/at-spi2-registryd \
      TESSERA_DBUS_DAEMON=${dbus}/bin/dbus-daemon \
      TESSERA_XCLIP=${xclip}/bin/xclip \
      GI_TYPELIB_PATH=${glib.out}/lib/girepository-1.0:${gobject-introspection}/lib/girepository-1.0:${at-spi2-core}/lib/girepository-1.0 \
      FONTCONFIG_FILE=${fonts} \
      QT_QUICK_BACKEND=software \
      PATH=${lib.makeBinPath [ xorg-server dbus xvfb-run ]}:$PATH \
      ${xvfb-run}/bin/xvfb-run -a -s "-screen 0 1280x800x24" \
      ${dbus}/bin/dbus-run-session --config-file=${dbus}/share/dbus-1/session.conf -- \
      ${python}/bin/python3 desktop/tests/e2e.py "$desktop_bin" ${lib.getExe' tessera "tesserad"} core/tests/fixtures/backup.tessera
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
