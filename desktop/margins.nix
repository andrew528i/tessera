{
  lib,
  runCommand,
  makeFontsConf,
  dejavu_fonts,
  noto-fonts-cjk-sans,
  qt6,
}:

let
  source = lib.fileset.toSource {
    root = ./.;
    fileset = lib.fileset.unions [
      ./qml
      ./translations
    ];
  };
  languages = [
    "en"
    "de"
    "ru"
    "ja"
  ];
in
runCommand "tessera-desktop-margins"
  {
    nativeBuildInputs = [ qt6.qtdeclarative ];
    dontWrapQtApps = true;
    FONTCONFIG_FILE = makeFontsConf { fontDirectories = [ dejavu_fonts noto-fonts-cjk-sans ]; };
  }
  ''
    export HOME=$TMPDIR
    export XDG_RUNTIME_DIR=$TMPDIR/run
    mkdir -p "$XDG_RUNTIME_DIR"
    chmod 700 "$XDG_RUNTIME_DIR"
    export QT_QPA_PLATFORM=offscreen:configfile=${source}/qml/margins/screen.json
    export QML_XHR_ALLOW_FILE_READ=1
    export QV4_GC_TIMELIMIT=0
    export QML2_IMPORT_PATH=${qt6.qtdeclarative}/${qt6.qtbase.qtQmlPrefix}:${qt6.qtsvg}/${qt6.qtbase.qtQmlPrefix}
    export QT_PLUGIN_PATH=${qt6.qtbase}/${qt6.qtbase.qtPluginPrefix}:${qt6.qtsvg}/${qt6.qtbase.qtPluginPrefix}
    for language in ${lib.concatStringsSep " " languages}; do
      qmltestrunner -input ${source}/qml/margins -translation ${source}/translations/$language.qm
    done
    touch $out
  ''
