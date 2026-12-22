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
    enable = lib.mkEnableOption "Tessera Desktop, a compact window that types and copies passwords and one-time codes on Linux desktops";
    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ../desktop/package.nix { tessera = pkgs.callPackage ./package.nix { }; };
      defaultText = lib.literalMD "Tessera Desktop built from this repository";
      description = "The Tessera Desktop package. It also installs the D-Bus service that starts it on demand and its menu entry.";
    };
    shortcut = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "Super+Shift+K";
      description = "Global shortcut of the quick window, managed by this configuration. The app binds it through the desktop and locks the setting in its Settings. null leaves it to the user.";
    };
    autostart = lib.mkOption {
      type = lib.types.nullOr lib.types.bool;
      default = null;
      description = "Whether Tessera Desktop starts in the background at login, managed by this configuration. null leaves it to the user.";
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];
    home.file.".config/tessera-desktop/managed.ini" = lib.mkIf (cfg.shortcut != null || cfg.autostart != null) {
      text = lib.concatStringsSep "\n" (
        [ "[general]" ]
        ++ lib.optional (cfg.shortcut != null) "shortcut=${cfg.shortcut}"
        ++ lib.optional (cfg.autostart != null) "autostart=${lib.boolToString cfg.autostart}"
      ) + "\n";
    };
    home.activation.tesseraDesktopServices = lib.hm.dag.entryAfter [ "linkGeneration" ] ''
      bus="/run/user/$(id -u)/bus"
      if [ -S "$bus" ]; then
        run ${lib.getExe' pkgs.systemd "busctl"} --address="unix:path=$bus" call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig \
          || echo "Tessera Desktop: the session bus did not reload its services, the old version starts until the next login" >&2
      fi
    '';
  };
}
