# Scrapyard on NixOS

Use a dedicated Linux host with persistent storage for /var/lib/scrapyard.
Pin the application input in the host flake and commit that host's lock file.

    inputs.scrapyard.url = "github:ducks/scrapyard";
    # Include in the nixosSystem modules list
    modules = [ scrapyard.nixosModules.default ./scrapyard.nix ];

Copy deployment/example.nix into the host configuration as scrapyard.nix.
Set domain and branding, choose a registration mode and provision the files
below using a runtime secrets manager. Paths must be strings outside the Nix
store. No credential or paid font belongs in Git. The default registration
mode is closed. Keep it closed while testing an imported database.

- mailConfigFile is a complete msmtp configuration, including a default
  account, host, TLS settings, delivery credentials and a verified sender.
  Systemd provides it as a private credential. Test delivery before inviting
  builders. Existing accounts can add verified email in Settings.
- backupEnvironmentFile is a root-readable systemd environment file. Set
  RESTIC_REPOSITORY to a dedicated offsite repository, RESTIC_PASSWORD_FILE
  to a protected file readable by the scrapyard service user, plus any
  transport credentials. Keep the password in a separate recovery vault.
  Initialize the repository once with restic init. The backup timer defaults
  to daily and a weekly drill authenticates and restores the latest snapshot.
  See docs/OPERATIONS.md for retention and restore instructions.
- displayFontFile optionally names a licensed WOFF2 outside the store. Caddy
  handles automatic HTTPS. Only ports 80 and 443 are opened by openFirewall.
  The backend listens on loopback and accepts the configured browser host.
- Configure onFailure with existing systemd alert units. Add an external
  monitor for HTTPS /healthz, certificate expiration and backup freshness.
  The one-minute health timer also checks the backend locally.

## Validate and activate

    nix build .#checks.x86_64-linux.deployment --no-link -L
    sudo nixos-rebuild test --flake /path/to/host#hostname
    systemctl status scrapyard caddy
    systemctl list-timers 'scrapyard-*'
    sudo systemctl start scrapyard-health.service

On a new empty installation create the first administrator once. Run the
following from Bash on the target. The password goes through standard input.

    sudo -v
    read -rs -p 'First administrator password > ' pass
    printf '%s\n' "$pass" | sudo -u scrapyard scrapyard --config /etc/scrapyard/scrapyard.toml bootstrap --user USERNAME
    unset pass

On an existing installation, use promote --user USERNAME instead after
verifying ownership. Never bootstrap over a populated database. Once the
admin can sign in and delivery is configured, use invite mode and generate
a single-use invitation in /admin. Run a backup and a restore check before
opening registration. Persist the tested configuration with nixos-rebuild
switch using the same locked host flake.

## Moving an existing local installation

1. Test the deployment at a staging hostname. Keep the existing Pages site
   online. Freeze writes briefly for the final snapshot, check foreign keys
   and record counts and use scripts/backup.py with a dedicated encrypted
   repository. Leave the original data untouched as rollback material.
2. Restore into a fresh private path on the target. Restore strips sessions,
   API tokens, challenges and invitations. Stop Scrapyard, preserve the old
   database with its sidecars and install the restored file as
   /var/lib/scrapyard/accounts.sqlite3 with owner scrapyard and mode 0600.
   Restart to migrate, then run the check command and compare the counts.
3. Promote the verified operator. Review accounts individually. Legacy
   share links start unlisted. Explicitly publish the intended builds. Check
   prices and notes as a signed-out visitor and confirm account isolation,
   recovery, MCP reissue and rollback before changing DNS.
4. Update the module domain and replace the Pages CNAME at cutover with
   the target record. Keep the Pages repository and domain assignment for
   rollback. Verify TLS, login, public URLs and backups. If necessary restore
   the CNAME and previous NixOS generation, preserving any new writes before
   swapping databases. Static pages never include edits made after export.
