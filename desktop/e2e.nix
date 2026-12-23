{
  lib,
  runCommand,
  python3,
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
  tessera,
  tessera-desktop,
}:

let
  python = python3.withPackages (ps: [ ps.pygobject3 ps.pyatspi ]);
  fonts = makeFontsConf { fontDirectories = [ dejavu_fonts ]; };
  source = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ./tests
      ../core/tests/fixtures/backup.tessera
    ];
  };
in
runCommand "tessera-desktop-e2e"
  {
    nativeBuildInputs = [
      dbus
      xorg-server
      xvfb-run
    ];
  }
  ''
    export HOME=$TMPDIR
    export TESSERA_ISOLATED=1
    export XDG_RUNTIME_DIR=$TMPDIR/run
    mkdir -p "$XDG_RUNTIME_DIR"
    chmod 700 "$XDG_RUNTIME_DIR"
    TESSERA_LIBX11=${libX11}/lib/libX11.so.6 \
      TESSERA_LIBXTST=${libXtst}/lib/libXtst.so.6 \
      TESSERA_AT_SPI_LAUNCHER=${at-spi2-core}/libexec/at-spi-bus-launcher \
      TESSERA_AT_SPI_REGISTRYD=${at-spi2-core}/libexec/at-spi2-registryd \
      TESSERA_DBUS_DAEMON=${dbus}/bin/dbus-daemon \
      TESSERA_XCLIP=${xclip}/bin/xclip \
      GI_TYPELIB_PATH=${glib.out}/lib/girepository-1.0:${gobject-introspection}/lib/girepository-1.0:${at-spi2-core}/lib/girepository-1.0 \
      FONTCONFIG_FILE=${fonts} \
      QT_QUICK_BACKEND=software \
      ${xvfb-run}/bin/xvfb-run -a -s "-screen 0 1280x800x24" \
      ${dbus}/bin/dbus-run-session --config-file=${dbus}/share/dbus-1/session.conf -- \
      ${python}/bin/python3 ${source}/desktop/tests/e2e.py ${lib.getExe tessera-desktop} ${lib.getExe' tessera "tesserad"} ${source}/core/tests/fixtures/backup.tessera
    touch $out
  ''
