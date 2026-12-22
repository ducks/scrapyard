# Import the Scrapyard module before enabling this service.
{ ... }:
{
  services.scrapyard = {
    enable = true;
    domain = "hardware.example.org";
    openFirewall = true;
    registration = "invite";
    mailConfigFile = "/run/secrets/scrapyard-msmtp";
    backupEnvironmentFile = "/run/secrets/scrapyard-backup";
    # displayFontFile = "/run/secrets/rosorup.woff2";
    settings = {
      organization = "Example Lab";
      organization_url = "https://example.org";
      quotas = { builds = 100; items = 2000; acquisitions = 500; };
    };
  };
}
