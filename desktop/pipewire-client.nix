{
  stdenv,
  meson,
  ninja,
  pkg-config,
  python3,
  pipewire,
}:

stdenv.mkDerivation {
  pname = "pipewire-client";
  inherit (pipewire) version src;

  nativeBuildInputs = [
    meson
    ninja
    pkg-config
    python3
  ];

  mesonAutoFeatures = "disabled";
  mesonFlags = [
    "-Dspa-plugins=enabled"
    "-Dsupport=enabled"
    "-Dsession-managers=[]"
    "-Ddbus=disabled"
    "-Dflatpak=disabled"
    "-Dgsettings=disabled"
    "-Dpipewire-jack=disabled"
    "-Dpipewire-v4l2=disabled"
    "-Dexamples=disabled"
    "-Dtests=disabled"
    "-Dman=disabled"
    "-Ddocs=disabled"
    "-Drlimits-install=false"
    "-Dsysconfdir=/etc"
  ];

  postPatch = ''
    patchShebangs .
  '';
  postInstall = ''
    rm -rf $out/bin $out/share/locale $out/share/pipewire/filter-chain
    find $out/lib/pipewire-0.3 -name '*.so' ! -name 'libpipewire-module-protocol-native.so' ! -name 'libpipewire-module-client-*.so' \
      ! -name 'libpipewire-module-adapter.so' ! -name 'libpipewire-module-metadata.so' ! -name 'libpipewire-module-session-manager.so' -delete
    find $out/lib/spa-0.2 -mindepth 1 -maxdepth 1 ! -name support ! -name videoconvert -exec rm -r {} +
  '';

  meta = {
    description = "Only the client library of PipeWire, enough to read a camera";
    inherit (pipewire.meta) homepage license platforms;
  };
}
