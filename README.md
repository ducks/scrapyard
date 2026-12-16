# Scrapyard

**Yesterday's New Compute.** A Moist Infrastructure project.

A local-first acquisition workbench for secondhand computing hardware. Catalog
what you own, preserve Craigslist/eBay advertisements, track prospects and offers,
and find the parts still needed for a practical machine. Useful capability, not novelty.

Initial MVP, MIT licensed. Rust library/CLI, Axum, local HTMX, SQLite, Serde and
Nix. No account, hosted service or LLM is required. There are no live marketplace
adapters, seller-contact tools or purchasing actions. See docs/LIMITATIONS.md.

![Scrapyard desktop workbench](docs/screens/desktop.png)

## Quick start

From this directory, with Rust 1.88+ (tested with 1.94.1), Cargo, a C compiler,
Make and Python 3.12+; alternatively enter the locked Nix shell:

```sh
nix develop
make setup
make check
make demo
cargo run --locked -- --db demo.sqlite3 serve
```

Open http://127.0.0.1:8740. The demo uses **invented hardware and example.com
listings**, explicitly labelled as synthetic. Repeating `make seed` is idempotent
until you edit those IDs; edited records cause a conflict rather than overwriting
work. For an empty personal yard, use `cargo run --locked -- serve`, which opens
`scrapyard.sqlite3`. `make build` produces `target/release/scrapyard`.

No data is bundled into the personal database automatically. Keep demo and personal
DB paths separate. Commands use `config/scrapyard.toml` relative to the working
directory; installed binaries should receive an absolute `--config` path.

## First real acquisition workflow

Start with a catalog/inventory bundle based on data/demo.json. Remove the synthetic
records and supply only specifications you can substantiate. Unknown fields may
be omitted. Add evidence with source, timestamp and quality. Units and fields are
documented in docs/DATA_MODEL.md and docs/IMPORT.md.

```sh
# Import your catalog and owned case/PSU, then manually capture prospects.
scrapyard import my-hardware.json
scrapyard listing add 'https://portland.craigslist.org/example-listing' \
  --id prospect-board --component my-board-id --price 60 --shipping 0 \
  --location Portland --advertised 'Paste the exact advertised text here' --verified
scrapyard listing add 'https://www.ebay.com/itm/example-listing'
scrapyard prospects list
scrapyard listing show prospect-board
scrapyard offer record prospect-board 50 --response 'Waiting for reply'
scrapyard prospects transition prospect-board watching --note 'Check BIOS before pickup'
scrapyard inventory list
scrapyard build plan --budget 400 --workload ci --save
scrapyard build list
scrapyard build validate BUILD_ID
scrapyard prices history my-board-id
scrapyard export --format yaml --output backup.yaml
```

Those example URLs are placeholders; use actual listing URLs. Adding a URL **does
not fetch it**. Paste the advertisement, enter shipping explicitly (0 for pickup),
identify a catalog component, and mark availability verified only after checking.
Unidentified parts, unknown shipping and auction bids are preserved but excluded
from priced candidates. Prices are per physical unit; shipping applies once to a
selected bank from one listing. Lot splitting/bundles need explicit modelling and
are outside the initial planner.

`listing edit listing.json`, `catalog edit component.json` and `inventory edit
item.json` explicitly revise complete typed records. Obtain fields with list/show
commands or exports. Listing revisions create immutable snapshots; state changes
must use `prospects transition`. Acquiring a prospect does not automatically create
an available inventory item: add the physical item, record tests, and set it available
when suitable. This avoids confusing a listing with tested hardware.

The web workbench supports capture, JSON bundle import, plans, transitions and
offers. Detailed record editing, YAML/CSV exchange and scan capture use the CLI.

## Plans and compatibility

Plans reuse available, uninstalled owned parts at zero incremental cost. Search
is deterministic and bounded; it reports truncation and excluded prospects. Results
rank capacity-satisfying candidates first, then missing categories and acquisition
cost. They are not a global optimum or a benchmark-performance promise.

A CPU, board and RAM are not a complete computer. The BOM also requires storage,
PSU, chassis and cooling; boot media, mounting hardware, cables, thermal compound,
network access and airflow need verification. Status is compatible, incompatible,
conditional or unknown. **No current plan is certified ready to assemble**: advanced
rules and actual hardware condition remain explicit verification requirements.

Configure workload minimums in config/scrapyard.toml. CLI also accepts
`--min-ram-gib`, `--min-vram-gib`, `--max-power-w` and a case-insensitive location
substring. Radius search, noise limits, custom OS constraints and upgrade optimization
are future work. Inference capacity refers to one GPU, never summed VRAM across nodes.

## Hardware capture and agents

```sh
scrapyard inventory scan --tool lscpu > cpu-proposal.json
scrapyard inventory scan --tool lsblk > disks-proposal.json
scrapyard inventory scan --tool lscpu --file captured-lscpu.json
scrapyard discover '24 GiB'  # searches recorded local advertisements only
scrapyard mcp               # read-only MCP over stdio
```

Scan runs fixed, unprivileged tool commands and produces reviewable catalog bundles;
it never writes the database or assumes a physical-item identity. Review before
import and add owned inventory records explicitly. Captured tool output may contain
hardware identifiers; keep it private if needed. More Linux tool importers are planned.

MCP configuration example:

```json
{"mcpServers":{"scrapyard":{"command":"/absolute/path/to/scrapyard",
"args":["--db","/absolute/path/to/yard.sqlite3","--config",
"/absolute/path/to/config/scrapyard.toml","mcp"]}}}
```

Read-only tools: inventory_list, discover, build_validate, build_plan, prices_history.
Provider-neutral DiscoveryProvider and PlanningAgent traits live in
src/integrations.rs. They return proposals/evidence; no provider or credentials
are configured. Local writes use the explicit CLI/web workflows. See docs/MCP.md.

## Development and deployment

`make help` lists the workflow. `make format` edits Rust formatting; `make lint`
checks rustfmt/Clippy; `make test` runs domain, repository, HTTP, CLI and release
safety tests; `make check` is the CI gate. `make clean` removes recognized Cargo
output only and refuses symlink/custom output paths. No command cleans your DB.

`make bench` records ten planner runs with correctness assertions in
artifacts/bench.json. It includes process startup and SQLite reads; not a performance
comparison. `make screenshots` captures the running local UI at desktop/mobile
sizes using Chromium. See docs/DEVELOPMENT.md for visual inspection and state setup.

Runtime configuration is external TOML: product title/tagline, listen address,
currency, allowed HTTP hosts, workload minimums and search bounds. `--db` / `SCRAPYARD_DB` and `--config`
/ `SCRAPYARD_CONFIG` select files; `serve --bind` overrides listening. Changes take
effect on restart without rebuilding. SQLite parent directories must exist.

Nix: `nix build` produces the binary and shared configuration/docs. Both x86_64-linux
and aarch64-linux outputs are declared; verified-platform evidence is recorded in
docs/VERIFICATION.md. For unpacked/untracked source use `nix build path:.`.
Docker: `docker compose up --build -d`. State persists in a named volume and the
host port binds to loopback. HTTP is intended for a trusted local user; authenticated
public hosting is not implemented. See RELEASE.md for backups, migrations and rollback.

`make release` runs the gates and creates a local archive/checksum/manifest in dist/.
It never commits, tags, pushes or publishes. CI uses the same Make interface.

## Documentation and troubleshooting

- docs/PLAN.md — initial implementation plan and acceptance criteria.
- docs/ARCHITECTURE.md, docs/adr/0001-local-first-core.md — decisions and boundaries.
- docs/DATA_MODEL.md, docs/IMPORT.md — fields, units and portable exchange.
- docs/ROADMAP.md, docs/LIMITATIONS.md — phased scope and current limitations.
- docs/VERIFICATION.md — actual checks and unverified deployment paths.
- RELEASE.md — release preparation, operations and recovery.

Missing config: pass `--config` explicitly. Import conflict: identical IDs are safe
but divergent content requires explicit edit or a new ID; the transaction rolls
back. Missing foreign key: import referenced components/listings first or in the
same bundle. No useful plan: inspect exclusions, missing parts and workload minima.
Database newer than binary: use the newer binary or restore a compatible backup.
Offline build cache miss: dependencies must first be fetched in a network-enabled
environment; lockfiles do not make uncached dependencies available offline.
