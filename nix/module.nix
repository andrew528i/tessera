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
    "--name"
    cfg.name
  ]
  ++ lib.optionals cfg.sshAgent [
    "--agent"
    agentSocket
  ]
  ++ lib.optionals cfg.listen.enable [
    "--listen"
    "0.0.0.0:${toString cfg.listen.port}"
  ]
  ++ lib.optionals (cfg.listen.enable && cfg.listen.advertise != null) [
    "--advertise"
    cfg.listen.advertise
  ]
  ++ lib.optionals (cfg.pushCredentials != null) [
    "--push-credentials"
    "${cfg.pushCredentials}"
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
    name = lib.mkOption {
      type = lib.types.str;
      default = config.networking.hostName;
      defaultText = lib.literalExpression "config.networking.hostName";
      description = "Name of this computer in the device list of the vault.";
    };
    listen = {
      enable = lib.mkEnableOption "letting the other devices of the vault sync with this computer";
      port = lib.mkOption {
        type = lib.types.port;
        default = 7700;
        description = "TCP port the other devices connect to, opened in the firewall.";
      };
      advertise = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        example = "desk.local";
        description = "Host name the other devices try first. By default they get this computer's address on the local network and find it by its key over mDNS when that changes.";
      };
    };
    pushCredentials = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = "Firebase service account JSON used to wake the phones when the vault changes.";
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

    networking.firewall.allowedTCPPorts = lib.mkIf cfg.listen.enable [ cfg.listen.port ];
    networking.firewall.allowedUDPPorts = lib.mkIf cfg.listen.enable [ 5353 ];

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
          "AF_NETLINK"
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
