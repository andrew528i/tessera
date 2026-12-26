{
  description = "Tessera, a post-quantum password manager that keeps your vault on your own devices";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
  inputs.rust-overlay = {
    url = "github:oxalica/rust-overlay";
    inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs =
    { self, nixpkgs, rust-overlay }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      each = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = each (pkgs: rec {
        tessera = pkgs.callPackage ./nix/package.nix { };
        tessera-desktop = pkgs.callPackage ./desktop/package.nix { inherit tessera; };
        default = tessera;
      });

      nixosModules.default = ./nix/module.nix;
      homeModules.default = ./nix/home.nix;

      checks = each (
        pkgs:
        {
          inherit (self.packages.${pkgs.stdenv.hostPlatform.system}) tessera tessera-desktop;
          extension-scenario = pkgs.callPackage ./nix/extension-scenario.nix {
            inherit (self.packages.${pkgs.stdenv.hostPlatform.system}) tessera;
          };
        }
        // nixpkgs.lib.optionalAttrs (pkgs.stdenv.hostPlatform.system == "x86_64-linux") {
          integration = import ./nix/vm-check.nix { inherit (pkgs) testers; };
          desktop-e2e = self.packages.${pkgs.stdenv.hostPlatform.system}.tessera-desktop.passthru.tests.e2e;
          desktop-margins = self.packages.${pkgs.stdenv.hostPlatform.system}.tessera-desktop.passthru.tests.margins;
        }
      );

      devShells = each (pkgs: {
        default = pkgs.mkShell {
          inputsFrom = [ self.packages.${pkgs.stdenv.hostPlatform.system}.tessera ];
          packages = with pkgs; [
            clippy
            libGL
            nodejs
            rustfmt
            rust-analyzer
          ];
        };
        fuzz =
          let
            fuzzPkgs = pkgs.extend (import rust-overlay);
          in
          fuzzPkgs.mkShell {
            packages = with fuzzPkgs; [
              rust-bin.nightly.latest.default
              cargo-fuzz
              cmake
              protobuf
              llvmPackages_21.llvm
            ];
          };
      });

      formatter = each (pkgs: pkgs.nixfmt-rfc-style);
    };
}
