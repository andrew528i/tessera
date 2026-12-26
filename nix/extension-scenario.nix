{
  tessera,
  importNpmLock,
  nodejs,
}:

let
  modules = importNpmLock.buildNodeModules {
    npmRoot = ../extension/tests/scenario;
    inherit nodejs;
  };
in
tessera.overrideAttrs (old: {
  pname = "tessera-extension-scenario";
  nativeCheckInputs = old.nativeCheckInputs ++ [ nodejs ];
  cargoTestFlags = [
    "--package"
    "tessera-browser-host"
    "scenario"
  ];
  checkFlags = [ "--ignored" ];
  preCheck = ''
    ln -s ${modules}/node_modules extension/tests/scenario/node_modules
    export TESSERAD=$(find $PWD/target -path '*release/tesserad' -type f | head -1)
  '';
  installPhase = "touch $out";
  postInstall = "";
})
