{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.programs.tessera-overlay;
in
{
  options.programs.tessera-overlay = {
    enable = lib.mkEnableOption "the Tessera overlay, a compact password picker for KDE Plasma on Wayland";
    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ../overlay/package.nix { tessera = pkgs.callPackage ./package.nix { }; };
      defaultText = lib.literalMD "the overlay built from this repository";
      description = "The overlay package. It also installs the D-Bus service that a global shortcut calls.";
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];
  };
}
