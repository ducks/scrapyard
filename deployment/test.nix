{ pkgs, self }:
pkgs.testers.runNixOSTest {
  name = "scrapyard-production";
  nodes.server = { lib, pkgs, ... }: {
    imports = [ self.nixosModules.default ];
    virtualisation.memorySize = 1536;
    networking.hosts."127.0.0.1" = [ "catalogue.test" ];
    services.scrapyard = {
      enable = true;
      domain = "catalogue.test";
      openFirewall = true;
      registration = "invite";
      backupEnvironmentFile = "/etc/test-restic";
      mailConfigFile = "/etc/test-msmtp";
    };
    environment.etc.test-msmtp.text = "account default\nhost 127.0.0.1\nport 2525\nfrom test@catalogue.test\n";
    environment.etc.test-restic.text = "RESTIC_REPOSITORY=/var/lib/test-repo\nRESTIC_PASSWORD=fixture-only\n";
    services.caddy.virtualHosts."catalogue.test".extraConfig = lib.mkBefore "tls internal";
    systemd.services.scrapyard-backup.serviceConfig.ReadWritePaths = [ "/var/lib/test-repo" ];
    systemd.services.scrapyard-restore-check.serviceConfig.ReadWritePaths = [ "/var/lib/test-repo" ];
    environment.etc."https-check.py".source = ./https-check.py;
    environment.systemPackages = [ pkgs.sqlite pkgs.python3 ];
  };
  testScript = ''
    server.start()
    server.wait_for_unit("scrapyard.service")
    server.wait_for_unit("caddy.service")
    server.wait_for_open_port(443)
    server.wait_for_unit("scrapyard-backup.timer")
    server.wait_for_unit("scrapyard-restore-check.timer")
    server.wait_for_unit("scrapyard-health.timer")
    server.succeed("systemctl start scrapyard-health.service")
    server.succeed("ss -lnt | grep 127.0.0.1:8741")
    server.wait_until_succeeds("curl -kfsS https://catalogue.test/healthz")
    server.succeed("curl -kfsS https://catalogue.test/register | grep 'Invitation'")
    server.succeed("curl -kfsS https://catalogue.test/explore | grep 'Community catalogue'")
    cli = "runuser -u scrapyard -- scrapyard --config /etc/scrapyard/scrapyard.toml"
    server.succeed("echo fixture-password | " + cli + " bootstrap --user operator")
    server.fail("echo fixture-password | " + cli + " bootstrap --user second")
    server.succeed("systemctl restart scrapyard")
    server.wait_until_succeeds("curl -kfsS https://catalogue.test/healthz")
    server.succeed("sqlite3 /var/lib/scrapyard/accounts.sqlite3 'SELECT username FROM users JOIN admins ON users.id=admins.owner' | grep operator")
    server.succeed("python3 /etc/https-check.py")
    server.succeed("install -d -o scrapyard -g scrapyard /var/lib/test-repo")
    server.succeed("runuser -u scrapyard -- env RESTIC_REPOSITORY=/var/lib/test-repo RESTIC_PASSWORD=fixture-only restic --no-cache init")
    server.succeed("systemctl start scrapyard-backup.service")
    server.succeed("systemctl start scrapyard-restore-check.service")
  '';
}
