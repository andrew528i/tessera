{
  lib,
  callPackage,
  rustPlatform,
  cmake,
  llvmPackages,
  python3,
  qt6,
  libGL,
  libxkbcommon,
  tessera,
  dbus,
  pkg-config,
}:

let
  pipewire-client = callPackage ./pipewire-client.nix { };
  qt = qt6.env "qt-tessera-desktop" (
    with qt6;
    [
      qtdeclarative
      qtsvg
    ]
  );
in
rustPlatform.buildRustPackage (finalAttrs: {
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
      ../extension/browser
      ../extension/signed
      ../extension/host/chromium.json
      ../extension/host/firefox.json
      ../extension/tests/signed.py
      ./.
    ]) (lib.fileset.unions [
      ../core/fuzz
      ./package.nix
      ./pipewire-client.nix
      ./e2e.nix
      ./margins.nix
      ./tests/e2e.py
      ./qml/margins
    ]);
  };
  buildAndTestSubdir = "desktop";
  cargoRoot = "desktop";
  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [
    cmake
    llvmPackages.bintools
    pkg-config
    rustPlatform.bindgenHook
    qt
    qt6.wrapQtAppsHook
  ];
  buildInputs = [
    libGL
    libxkbcommon
    pipewire-client
    qt6.qtbase
    qt6.qtdeclarative
    qt6.qtsvg
    qt6.qtwayland
  ];
  nativeCheckInputs = [
    python3
    tessera
    qt6.qtdeclarative
    dbus
  ];
  dontUseCmakeConfigure = true;
  qtWrapperArgs = [ "--suffix PATH : ${lib.makeBinPath [ tessera ]}" ];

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
    export QT_QPA_PLATFORM=offscreen
    export TESSERAD=${lib.getExe' tessera "tesserad"}
  '';
  postCheck = ''
    desktop_bin=$(find . -type f -path '*/release/tessera-desktop' -perm -u+x | head -n 1)
    test -n "$desktop_bin"
    python3 desktop/translations/check.py
    python3 extension/tests/signed.py --release
    python3 desktop/tests/smoke.py "$desktop_bin"
    python3 desktop/tests/twice.py "$desktop_bin"
    QV4_GC_TIMELIMIT=0 QML_XHR_ALLOW_FILE_READ=1 \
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
    install -Dm644 extension/signed/tessera-firefox.xpi $out/share/tessera-desktop/tessera-firefox.xpi
    install -d $out/share/tessera-desktop/translations
    install -m644 desktop/translations/*.qm $out/share/tessera-desktop/translations/
  '';

  meta = {
    description = "Tessera on the Linux desktop: a compact window that types and copies passwords and one-time codes";
    license = lib.licenses.gpl3Plus;
    mainProgram = "tessera-desktop";
    platforms = lib.platforms.linux;
  };

  passthru.tests = {
    e2e = callPackage ./e2e.nix {
      inherit tessera;
      tessera-desktop = finalAttrs.finalPackage;
    };
    margins = callPackage ./margins.nix { };
  };
})
