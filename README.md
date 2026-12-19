# Scrapyard

A parts list for used hardware. Each account has its own inventory, acquisitions and builds.
One installation can serve a single builder or multiple accounts.

## Local preview

Run from the repository root with Rust, Cargo and a C compiler.

    cargo run --locked -- serve

Visit http://127.0.0.1:8741/register and create an account. For a private instance,
set registration to false in config/scrapyard.toml after signup and restart.
Existing users can still sign in.

Record a lot under Acquisitions, then select it while adding its parts under Inventory.
Use a separate record for each unit. Leave unknown prices empty. For standalone parts,
enter a unit price. Create a build, open it and assign available parts. Detach a part
before moving it. Removing a build preserves all its parts.

Builds start private. A share link shows the current build and parts to anyone with
the link who can reach this server. Revoking it blocks future views. The description,
username and model fields are public when shared. Use private notes for sensitive details.
A loopback link only works on this computer.

## Configuration

The default database is accounts.sqlite3. Keep it private and back it up with SQLite's
backup API. Never point this preview at a legacy database. The workbench branch
feature/industrial-workbench has its own schema. No user data is bundled or auto-imported.

Set SCRAPYARD_CONFIG, SCRAPYARD_DB, SCRAPYARD_BIND and SCRAPYARD_ORIGIN to override
the configuration path, database, listener and browser origin. Use an exact canonical
origin without a trailing slash. The browser host must match. A hosted installation
requires HTTPS, a persistent volume and a proxy that preserves Host and Origin.
GitHub Pages alone cannot run the server. See docs/LIMITATIONS.md before deployment.

IBM Plex Mono is bundled under the OFL. Rosorup is supplied separately. Use
SCRAPYARD_DISPLAY_FONT with a licensed WOFF2 file to serve it to browsers.
Omit it for local system font lookup and fallback. Never commit private assets.

Run make check for formatting, lint, database tests, HTTP workflows and packaging tests.
The HTTP tests use ephemeral loopback ports and synthetic accounts.
