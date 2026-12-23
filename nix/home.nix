{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.programs.tessera-desktop;
  browser = config.programs.tessera-browser;
  host = "dev.panzer.tessera.json";
  firefoxHost = "${browser.package}/lib/mozilla/native-messaging-hosts/${host}";
  chromiumHost = "${browser.package}/etc/chromium/native-messaging-hosts/${host}";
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
      description = "Whether Tessera Desktop starts in the background at login, managed by this configuration: true installs the login entry, false keeps it off. null leaves it to the user.";
    };
  };

  options.programs.tessera-browser = {
    enable = lib.mkEnableOption "the helper that lets the Tessera browser extension fill logins in Firefox, Brave, Chromium and Chrome";
    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./package.nix { };
      defaultText = lib.literalMD "Tessera built from this repository";
      description = "The Tessera package the browser helper and the extension come from. The extension itself is in its share/tessera/browser folder.";
    };
  };

  config = lib.mkMerge [
    (lib.mkIf browser.enable {
      home.packages = [ browser.package ];
      home.file = {
        ".mozilla/native-messaging-hosts/${host}".source = firefoxHost;
        ".config/mozilla/native-messaging-hosts/${host}".source = firefoxHost;
        ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts/${host}".source = chromiumHost;
        ".config/chromium/NativeMessagingHosts/${host}".source = chromiumHost;
        ".config/google-chrome/NativeMessagingHosts/${host}".source = chromiumHost;
      };
    })
    (lib.mkIf cfg.enable {
      home.packages = [ cfg.package ];
      home.file.".config/tessera-desktop/managed.ini" = lib.mkIf (cfg.shortcut != null || cfg.autostart != null) {
        text = lib.concatStringsSep "\n" (
          [ "[general]" ]
          ++ lib.optional (cfg.shortcut != null) "shortcut=${cfg.shortcut}"
          ++ lib.optional (cfg.autostart != null) "autostart=${lib.boolToString cfg.autostart}"
        ) + "\n";
      };
      xdg.configFile."autostart/dev.panzer.tessera.Desktop.desktop" = lib.mkIf (cfg.autostart == true) {
        force = true;
        text = ''
          [Desktop Entry]
          Type=Application
          Name=Tessera
          Comment=Start Tessera in the background
          Exec=${lib.getExe' cfg.package "tessera-desktop"} --service
          Icon=dev.panzer.tessera.Desktop
          Terminal=false
          NoDisplay=true
          X-GNOME-Autostart-enabled=true
        '';
      };
      home.activation.tesseraDesktopServices = lib.hm.dag.entryAfter [ "linkGeneration" ] ''
        bus="/run/user/$(id -u)/bus"
        if [ -S "$bus" ]; then
          run ${lib.getExe' pkgs.systemd "busctl"} --address="unix:path=$bus" call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus ReloadConfig \
            || echo "Tessera Desktop: the session bus did not reload its services, the old version starts until the next login" >&2
        fi
      '';
    })
  ];
}
