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

## Connect an MCP client

Sign in and open the MCP link next to your username, or visit
http://127.0.0.1:8741/connections. Generate a personal token and save it immediately
in your client's secret store. Scrapyard only retains its digest. Each account has
one token. Revoking it disconnects every client using it, even after signing out.

Use Streamable HTTP at /mcp with bearer authentication. In Bash, configure Codex
once with the command below. Substitute your deployed origin if hosting elsewhere.

    codex mcp add scrapyard --url http://127.0.0.1:8741/mcp --bearer-token-env-var SCRAPYARD_TOKEN

For a local session, supply the token at the hidden prompt in the same shell
used to launch Codex. Keep the secret out of chat, command history and source files.

    read -rs -p 'Scrapyard token > ' SCRAPYARD_TOKEN && echo
    export SCRAPYARD_TOKEN
    codex
    unset SCRAPYARD_TOKEN

Try asking your assistant to check inventory and dry-run a private build named
Studio with a used motherboard and two memory modules acquired together for $120.
Specify the actual models and explicitly request creation when ready.

- list_inventory returns build names, stages, item IDs, assignments, categories and currency.
- create_build takes a name, optional existing_ids for spares, parts for new units,
  and an optional bundle covering all new units. Use decimal strings for costs.
  Omit missing prices. A dry run validates the same transaction and rolls it back.
  A repeated build name is rejected. Check inventory before retrying a renamed build.

Tokens allow these two tools only. Neither returns private notes, prices or share links.
Keep the database and tokens private. Use HTTPS outside loopback.

## Static catalogue

From the repository root, replace USERNAME with the account to publish.

    cargo run --locked -- export --user USERNAME --output ./public

Open public/index.html to review the result. The command reads an existing SQLite
database in one read-only transaction. It exports only builds marked public for that account, including their descriptions, stages and assigned part
labels. It excludes unassigned parts, acquisition records, costs, notes, internal
IDs, login credentials and live share tokens. Review all free text before publishing.

The self-contained pages use relative URLs. Publish the generated HTML, CSS,
SVGs, IBM Plex Mono fonts, OFL notice and .nojekyll together. To bundle a licensed display webfont,
set SCRAPYARD_EXPORT_FONT to its WOFF2 path or place a copy named export.woff2
beside the TOML config. The export includes it as display.woff2. Without that
file, the stylesheet looks for Rosorup on the visitor’s device. Keep the .scrapyard-export integrity file in the local
output directory. Use a separate checkout for deployment settings such as CNAME.

A repeat export replaces a previous unmodified catalogue, removing stale pages.
It refuses unrelated files and edited output. Changes to the live database,
including revoking a link, require a new export and redeployment to update the
published site. Previously published files can remain in repository history.

Catalogue metadata uses catalogue_url as the public HTTPS base, including its
trailing slash and any path prefix. Set catalogue_image to a 1200 × 630 PNG
path relative to the working directory. The supplied preview was rendered
from templates/preview.html at that viewport with the licensed webfont.
Update the image when changing the brand or domain. Omit both options for
a local-only export. Publish preview.png with the other static assets.

## Membership and moderation

Use the local operator CLI to bootstrap an administrator after creating their
account. Confirm the username belongs to the intended person.

    scrapyard --db accounts.sqlite3 promote --user USERNAME

Open /settings and then /admin. Configure registration = true and invite_only =
true for an invite-only beta. Invitations expire in seven days and are consumed
on successful signup. Registration false disables all new signups. Configure
sendmail for verified signup and recovery. Administrators can suspend members,
grant or remove admin rights and resolve reports. Suspension clears sharing,
sessions and MCP access. Restoring an account leaves builds private.
Members can report a public build from its detail page. A moderation hold
prevents sharing until released. The quotas section caps per-account items,
builds and acquisitions for web and MCP writes. A rejected batch rolls back.
