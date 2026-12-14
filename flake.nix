{
  description = "Tessera, a post-quantum password manager that keeps your vault on your own devices";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

  outputs =
    { self, nixpkgs }:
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
        }
        // nixpkgs.lib.optionalAttrs (pkgs.stdenv.hostPlatform.system == "x86_64-linux") {
          integration = import ./nix/vm-check.nix { inherit (pkgs) testers; };
        }
      );

      devShells = each (pkgs: {
        default = pkgs.mkShell {
          inputsFrom = [ self.packages.${pkgs.stdenv.hostPlatform.system}.tessera ];
          packages = with pkgs; [
            clippy
            rustfmt
            rust-analyzer
          ];
        };
      });

      formatter = each (pkgs: pkgs.nixfmt-rfc-style);
    };
}
