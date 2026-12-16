# Verification record — 2026-12-15

Initial implementation on Linux x86_64, rustc/cargo 1.94.1. All fixtures are synthetic.

| Check | Result | Evidence |
|---|---|---|
| Formatting and Clippy | PASS | make check, warnings denied |
| Domain/repository tests | PASS | 25 tests: atomicity, persistence, histories, exchange, rules, planner, MCP |
| HTTP integration | PASS | 5 tests: rendering, HTMX plans, invalid input, CSRF/origin and Host rejection |
| CLI end-to-end | PASS | scripts/smoke.py: ingestion, saved BOM, offer/state, reopen, restore all formats |
| Cleanup safeguards | PASS | 2 Python tests, symlink and unrecognized-directory refusal |
| Optimized Cargo build | PASS | target/release/scrapyard |
| Nix flake evaluation | PASS | x86_64 packages/devShell/check outputs |
| Nix package build | PASS | locked buildRustPackage, including Rust tests |
| Nix development shell | PASS | nix develop -c make setup check, full gate |
| Docker image build | PASS | Rust build stage, Debian runtime |
| Docker startup | PASS | UID 10001, SQLite migration, /healthz and empty workbench; temporary container removed |
| Browser interaction | PASS | real HTMX plan submission saved 3 candidates; best synthetic path USD 200 |
| Visual review | PASS | 1440×1100 desktop and 390×844 mobile captured/inspected; no document overflow; table scroll retained |
| Planner smoke timing | PASS | 10 runs, 320 combinations; assertions preserve USD 200 result; raw data artifacts/bench.json |
| Local release | PASS | make release; archive extracted, binary version/checksum verified, manifest recorded |
| Hosted CI execution | UNKNOWN | workflow supplied; no remote repository/push performed |
| aarch64 runtime | UNKNOWN | output declared; no aarch64 machine exercised |
| Live sources and real hardware | NOT APPLICABLE | manual ingestion only; no factual hardware/marketplace claims from fixtures |

A passing plan test establishes deterministic capacity/cost behavior, not physical
compatibility certification. The initial fixture still produces unknown findings
for manual assembly checks. No seller was contacted, no bid or purchase placed,
and no artifact published. Git repository initialized; initial files are staged
for review, with no commit or remote configured.
