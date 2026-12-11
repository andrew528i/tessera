{
  lib,
  rustPlatform,
  cmake,
  protobuf,
  openssh,
}:

rustPlatform.buildRustPackage {
  pname = "tessera";
  version = "0.1.0";

  src = lib.cleanSourceWith {
    src = ./.;
    filter =
      path: type:
      lib.cleanSourceFilter path type
      && !(lib.hasInfix "/target" path)
      && !(lib.hasInfix "/fuzz" path)
      && !(lib.hasSuffix ".nix" path);
  };
  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [
    cmake
    protobuf
  ];
  nativeCheckInputs = [ openssh ];
  dontUseCmakeConfigure = true;

  meta = {
    description = "Personal post-quantum password manager: hub daemon, replica and command line";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
    mainProgram = "tessera";
  };
}
