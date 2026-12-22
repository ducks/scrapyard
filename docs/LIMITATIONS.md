# Operating limits

Use a single application process with persistent SQLite storage. The in-memory
rate limiter resets on restart. Large workspaces load all of one owner's items
on private pages. Set quotas for the expected audience and measure load
before increasing them. This release supports personal workspaces only.

Email verification and recovery require a configured sendmail-compatible
transport. Accounts created before mail was enabled must attach an address
under Settings. No external mail, DNS or hosting account is provisioned by
the application. Moderation and account changes affect the live application.
Previously published static exports, backups and repository history require
independent management.

Prices use one two-decimal currency per database. The app records bundle costs
on acquisitions. Compatibility checks and legacy workbench imports are outside
the current app.
