# Implementation plan — 2026-12-15

## Inspection
Target directory was absent. Applicable guidance: /home/urho/AGENTS.md.
SDD means Skill-Driven Development here; apply the existing codebase-foundation
skill at /home/urho/dev/sdd/skills/codebase-foundation/SKILL.md selectively.
No existing application or user data needs migration.

## Delivery sequence
1. Record architecture decisions, data contracts, acceptance tests and roadmap.
2. Establish Cargo, Make, locked dependencies, Nix, Docker, CI and local releases.
3. Implement typed catalog and transactional SQLite persistence/migrations.
4. Implement manual listing ingestion, immutable snapshots, price/offer history,
   procurement transitions and owned inventory; portable atomic import/export.
5. Implement deterministic explainable compatibility and bounded candidate search
   combining available inventory with verified fixed/asking-price prospects.
6. Expose CLI and a local dark engineering-workbench interface with HTMX forms.
7. Define provider-neutral agent/discovery boundaries and read-only MCP transport.
8. Exercise acceptance/regression tests, quick start, UI and release preparation;
   document observed results and remaining limitations.

## Acceptance criteria
- Import synthetic Craigslist/eBay prospects and owned parts; restart preserves data.
- Reimport identical IDs is idempotent; conflicting IDs or broken references roll back.
- Keep asking/bid/sale semantics and unknown shipping separate; never assume free shipping.
- Record offers and state changes without any external communication.
- Compatibility catches socket, DIMM type, capacity, clearance and power conflicts;
  missing BIOS/electrical/thermal evidence prevents a verified-complete claim.
- Candidate BOMs reuse available owned items at zero incremental purchase cost,
  respect quantities/budget, and enumerate essential missing components.
- JSON/YAML/CSV exports round-trip without losing provenance or histories.
- CLI, HTTP and MCP use the same domain validation. Tests run without network or LLM.

## Scope boundaries
MVP supports single-user local operation and explicit manually entered specifications.
No authenticated public hosting, marketplace scraping, seller messaging, purchasing,
benchmark prediction, pooled cluster memory, or generated illustrated guides.
Broader rule families return verification requirements until implemented.
