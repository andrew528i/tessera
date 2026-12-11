{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.services.tessera;
  package = pkgs.callPackage ./package.nix { };
  agentSocket = "/run/tessera/ssh-agent.sock";
  arguments = [
    "--state"
    "/var/lib/tessera"
    "--socket"
    "/run/tessera/tessera.sock"
    "--owner"
    cfg.owner
  ]
  ++ lib.optionals cfg.sshAgent [
    "--agent"
    agentSocket
  ]
  ++ lib.optionals cfg.hub.enable [
    "--listen"
    "0.0.0.0:${toString cfg.hub.port}"
    "--advertise"
    cfg.hub.advertise
  ]
  ++ lib.optionals (cfg.hub.enable && cfg.hub.pushCredentials != null) [
    "--push-credentials"
    "${cfg.hub.pushCredentials}"
  ];
in
{
  options.services.tessera = {
    enable = lib.mkEnableOption "the Tessera password manager daemon";
    owner = lib.mkOption {
      type = lib.types.str;
      description = "The only user allowed to talk to the daemon through its socket.";
    };
    sshAgent = lib.mkEnableOption "an ssh-agent offering the vault's SSH keys while a session is unlocked, set as SSH_AUTH_SOCK";
    hub = {
      enable = lib.mkEnableOption "serving the hub other devices sync with";
      port = lib.mkOption {
        type = lib.types.port;
        default = 7700;
        description = "TCP port of the hub, opened in the firewall.";
      };
      advertise = lib.mkOption {
        type = lib.types.str;
        example = "panzer.local";
        description = "Host name pairing links point devices to.";
      };
      pushCredentials = lib.mkOption {
        type = lib.types.nullOr lib.types.path;
        default = null;
        description = "Firebase service account JSON used to wake paired phones when the vault changes.";
      };
    };
    package = lib.mkOption {
      type = lib.types.package;
      default = package;
      readOnly = true;
      description = "The Tessera package the daemon and the command line come from.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    environment.sessionVariables = lib.mkIf cfg.sshAgent { SSH_AUTH_SOCK = agentSocket; };

    users.users.tessera = {
      isSystemUser = true;
      group = "tessera";
      home = "/var/lib/tessera";
    };
    users.groups.tessera = { };

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.hub.enable [ cfg.hub.port ];

    systemd.services.tessera = {
      description = "Tessera password manager";
      wantedBy = [ "multi-user.target" ];
      after = [ "network.target" ];
      serviceConfig = {
        ExecStart = lib.escapeShellArgs ([ (lib.getExe' cfg.package "tesserad") ] ++ arguments);
        User = "tessera";
        Group = "tessera";
        Restart = "on-failure";
        RestartSec = 2;
        StateDirectory = "tessera";
        StateDirectoryMode = "0700";
        RuntimeDirectory = "tessera";
        RuntimeDirectoryMode = "0755";
        UMask = "0077";
        MemorySwapMax = 0;
        LimitCORE = 0;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        AmbientCapabilities = "";
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        ProtectHostname = true;
        ProtectClock = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectKernelLogs = true;
        ProtectControlGroups = true;
        ProtectProc = "invisible";
        ProcSubset = "pid";
        RestrictAddressFamilies = [
          "AF_UNIX"
          "AF_INET"
          "AF_INET6"
        ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        SystemCallArchitectures = "native";
        SystemCallFilter = [
          "@system-service"
          "~@privileged"
        ];
      };
    };
  };
}
