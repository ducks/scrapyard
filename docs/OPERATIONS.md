# Service operations

Serve a single process behind a TLS terminator. Set origin to the external
HTTPS browser origin and bind to loopback. Only enable trust_loopback_proxy
when that proxy replaces X-Real-IP with the socket peer. Restrict local
access on the server. Authentication and POST budgets use per-process fixed
windows. Restarting the process resets them. The same write budget applies to
MCP. Monitor HTTP 429, 5xx and slow requests in the service journal. Probe
/healthz over HTTPS for a 200 response and alert on sustained failure.
The check command runs SQLite integrity and foreign key checks without
creating a missing database. Monitor disk space and backup age separately.

## Encrypted backups

Use a dedicated offsite restic repository. Supply RESTIC_REPOSITORY and
RESTIC_PASSWORD_FILE and transport credentials through a protected service
environment. Initialize a new repository once with restic init. Store the
password in an independent recovery vault. Never put it in a Nix expression.

    python3 scripts/backup.py backup /var/lib/scrapyard/accounts.sqlite3
    restic snapshots --tag scrapyard
    restic check --read-data
    python3 scripts/backup.py restore /var/lib/scrapyard/recovery.sqlite3
    python3 scripts/backup.py verify /var/lib/scrapyard/recovery.sqlite3

Run a restore drill on a schedule. The restore refuses an existing destination,
checks database integrity and invalidates sessions, tokens, invitations and
email challenges. Use --snapshot ID for an older snapshot. Review account and
publication changes since that snapshot, including deletion requests. Stop the
service before swapping files. Keep the previous database and its journal or
WAL sidecars together outside the active path. Install the recovered database
with service ownership and mode 0600, restart and verify /healthz, login,
account isolation and public visibility. Roll back using the preserved files
and the matching application revision if checks fail.

Use a dedicated offsite repository with independent access controls and
retention. The application does not prune backups. Schedule retention on the
repository side and test restoring with the recovery credentials.
