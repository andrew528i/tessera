{
  lib,
  rustPlatform,
  cmake,
  protobuf,
  openssh,
}:

rustPlatform.buildRustPackage {
  pname = "tessera";
  version = (lib.importTOML ../Cargo.toml).workspace.package.version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.difference (lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../api
      ../cli
      ../core
      ../daemon
      ../extension
      ../ffi
      ../icons
      ../net
    ]) ../core/fuzz;
  };
  cargoLock.lockFile = ../Cargo.lock;

  nativeBuildInputs = [
    cmake
    protobuf
  ];
  nativeCheckInputs = [ openssh ];
  dontUseCmakeConfigure = true;

  postInstall = ''
    host=$out/bin/tessera-browser-host
    install -Dm644 extension/host/firefox.json $out/lib/mozilla/native-messaging-hosts/dev.panzer.tessera.json
    install -Dm644 extension/host/chromium.json $out/etc/chromium/native-messaging-hosts/dev.panzer.tessera.json
    substituteInPlace $out/lib/mozilla/native-messaging-hosts/dev.panzer.tessera.json $out/etc/chromium/native-messaging-hosts/dev.panzer.tessera.json \
      --replace-fail @HOST@ $host
    make -C extension build BUILD=$out/share/tessera/browser
  '';

  meta = {
    description = "Post-quantum password manager that syncs your devices directly: daemon, command line, TUI and the browser helper";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
    mainProgram = "tessera";
  };
}
