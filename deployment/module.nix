{ self }:
{ config, pkgs, lib, ... }:
let
  inherit (lib) mkIf mkOption types;
  cfg = config.services.scrapyard;
  defaults = builtins.fromTOML (builtins.readFile ../config/scrapyard.toml);
  format = pkgs.formats.toml {};
  db = "/var/lib/scrapyard/accounts.sqlite3";
  pkg = cfg.package;
  backend = "127.0.0.1:${toString cfg.port}";
  mailer = pkgs.writeShellScript "scrapyard-sendmail" ''
    exec ${pkgs.msmtp}/bin/msmtp --file="$CREDENTIALS_DIRECTORY/msmtp" "$@"
  '';
  settings = lib.recursiveUpdate (lib.recursiveUpdate defaults cfg.settings) ({
    origin = "https://${cfg.domain}";
    catalogue_url = "https://${cfg.domain}/";
    catalogue_image = "${pkg}/share/scrapyard/config/preview.png";
    database = db;
    bind = backend;
    limits.trust_loopback_proxy = true;
    registration = cfg.registration != "closed";
    invite_only = cfg.registration == "invite";
  } // lib.optionalAttrs (cfg.mailConfigFile != null) {
    sendmail = toString mailer;
  });
  toml = format.generate "scrapyard.toml" settings;
  common = {
    User = "scrapyard";
    Group = "scrapyard";
    UMask = "0077";
    PrivateTmp = true;
    NoNewPrivileges = true;
    ProtectSystem = "strict";
    ProtectHome = true;
    ProtectKernelTunables = true;
    ProtectKernelModules = true;
    ProtectControlGroups = true;
    RestrictSUIDSGID = true;
    PrivateDevices = true;
    CapabilityBoundingSet = "";
  };
  backup = action: {
    description = "Scrapyard ${action}";
    after = [ "network-online.target" "scrapyard.service" ];
    onFailure = cfg.onFailure;
    path = [ pkgs.restic pkgs.openssh ];
    serviceConfig = common // {
      Type = "oneshot";
      EnvironmentFile = cfg.backupEnvironmentFile;
      TimeoutStartSec = "1h";
    };
    environment.RESTIC_CACHE_DIR = "/tmp/restic-cache";
    script = if action == "backup" then ''
      exec ${pkgs.python3}/bin/python3 ${pkg}/share/scrapyard/backup.py backup ${db}
    '' else ''
      set -eu
      temp=$(mktemp -d)
      restic check --read-data
      ${pkgs.python3}/bin/python3 ${pkg}/share/scrapyard/backup.py restore "$temp/recovered.sqlite3"
      ${pkg}/bin/scrapyard --config ${toml} --db "$temp/recovered.sqlite3" check
    '';
  };
  schedule = when: {
    wantedBy = [ "timers.target" ];
    timerConfig = { OnCalendar = when; Persistent = true; RandomizedDelaySec = "10m"; };
  };
in {
  options.services.scrapyard = {
    enable = lib.mkEnableOption "Scrapyard hardware catalogue";
    package = mkOption { type = types.package; default = self.packages.${pkgs.stdenv.hostPlatform.system}.default; };
    domain = mkOption { type = types.strMatching "[a-z0-9][a-z0-9.-]*[a-z0-9]"; description = "DNS name served by Caddy"; };
    port = mkOption { type = types.port; default = 8741; };
    settings = mkOption { type = format.type; default = {}; description = "Non-secret branding, categories, limits and quotas"; };
    registration = mkOption { type = types.enum [ "closed" "invite" "open" ]; default = "closed"; };
    mailConfigFile = mkOption { type = types.nullOr types.str; default = null; description = "Runtime path to a protected msmtp configuration"; };
    displayFontFile = mkOption { type = types.nullOr types.str; default = null; description = "Runtime path to the licensed WOFF2 font"; };
    backupEnvironmentFile = mkOption { type = types.nullOr types.str; default = null; description = "Protected systemd environment file with restic credentials"; };
    backupSchedule = mkOption { type = types.str; default = "daily"; };
    onFailure = mkOption { type = types.listOf types.str; default = []; description = "Local alert units for failed checks or backups"; };
    openFirewall = mkOption { type = types.bool; default = false; };
  };
  config = mkIf cfg.enable {
    assertions = [
      { assertion = cfg.registration == "closed" || (cfg.mailConfigFile != null && cfg.backupEnvironmentFile != null);
        message = "Configure email verification and backups before enabling hosted signup."; }
    ];
    users.groups.scrapyard = {};
    users.users.scrapyard = { isSystemUser = true; group = "scrapyard"; home = "/var/lib/scrapyard"; };
    environment.systemPackages = [ pkg pkgs.restic ];
    environment.etc."scrapyard/scrapyard.toml".source = toml;
    services.caddy.enable = true;
    services.caddy.virtualHosts.${cfg.domain}.extraConfig = ''
      encode zstd gzip
      header Strict-Transport-Security "max-age=31536000"
      request_body {
        max_size 64KB
      }
      reverse_proxy ${backend} {
        header_up X-Real-IP {remote_host}
      }
    '';
    networking.firewall.allowedTCPPorts = lib.optionals cfg.openFirewall [ 80 443 ];
    systemd.services.scrapyard = {
      description = "Scrapyard application";
      wantedBy = [ "multi-user.target" ];
      after = [ "network.target" ];
      onFailure = cfg.onFailure;
      serviceConfig = common // {
        Type = "simple";
        StateDirectory = "scrapyard";
        StateDirectoryMode = "0700";
        WorkingDirectory = "/var/lib/scrapyard";
        ExecStart = "${pkg}/bin/scrapyard --config ${toml} serve";
        Restart = "on-failure";
        RestartSec = 3;
        TimeoutStopSec = 30;
        LoadCredential = lib.optional (cfg.mailConfigFile != null) "msmtp:${cfg.mailConfigFile}"
          ++ lib.optional (cfg.displayFontFile != null) "display.woff2:${cfg.displayFontFile}";
      } // lib.optionalAttrs (cfg.displayFontFile != null) {
        Environment = "SCRAPYARD_DISPLAY_FONT=%d/display.woff2";
      };
    };
    systemd.services.scrapyard-health = {
      description = "Check Scrapyard HTTP readiness";
      after = [ "scrapyard.service" ];
      onFailure = cfg.onFailure;
      serviceConfig = common // {
        Type = "oneshot";
        ExecStart = "${pkgs.curl}/bin/curl -fsS --retry 2 --max-time 5 -H 'Host: ${cfg.domain}' http://${backend}/healthz";
      };
    };
    systemd.timers.scrapyard-health = {
      wantedBy = [ "timers.target" ];
      timerConfig = { OnBootSec = "2min"; OnUnitActiveSec = "1min"; };
    };
    systemd.services.scrapyard-backup = mkIf (cfg.backupEnvironmentFile != null) (backup "backup");
    systemd.services.scrapyard-restore-check = mkIf (cfg.backupEnvironmentFile != null) (backup "restore-check");
    systemd.timers.scrapyard-backup = mkIf (cfg.backupEnvironmentFile != null) (schedule cfg.backupSchedule);
    systemd.timers.scrapyard-restore-check = mkIf (cfg.backupEnvironmentFile != null) (schedule "weekly");
  };
}
