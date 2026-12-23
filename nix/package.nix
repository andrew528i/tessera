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

  meta = {
    description = "Post-quantum password manager that syncs your devices directly: daemon, command line and TUI";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
    mainProgram = "tessera";
  };
}
