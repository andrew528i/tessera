{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.programs.tessera-desktop;
in
{
  imports = [
    (lib.mkRenamedOptionModule [ "programs" "tessera-overlay" "enable" ] [ "programs" "tessera-desktop" "enable" ])
    (lib.mkRenamedOptionModule [ "programs" "tessera-overlay" "package" ] [ "programs" "tessera-desktop" "package" ])
  ];

  options.programs.tessera-desktop = {
    enable = lib.mkEnableOption "Tessera Desktop, a compact window that types and copies passwords and one-time codes on Wayland";
    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ../desktop/package.nix { tessera = pkgs.callPackage ./package.nix { }; };
      defaultText = lib.literalMD "Tessera Desktop built from this repository";
      description = "The Tessera Desktop package. It also installs the D-Bus service that starts it on demand and its menu entry.";
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];
  };
}
