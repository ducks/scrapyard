# Current scope and limitations

This is an initial maintainable vertical slice, not the complete platform vision.

## Implemented
- Typed model identities, aliases, optional specifications and evidence; all requested
  hardware categories can be catalogued, although the planner handles desktop parts.
- SQLite v1 migration, WAL/foreign keys, atomic/idempotent imports, explicit edits,
  immutable listing/price snapshots, procurement events and local offer recording.
- Physical inventory metadata and availability-aware reuse; lscpu/lsblk capture into
  reviewable catalog bundles. Serial/tests/repairs/warranty metadata are manual.
- Deterministic socket/chipset/BIOS-list, memory generation/type/slots/capacity,
  form-factor, clearance, PSU estimate/connectors and storage-interface checks.
- Bounded workload candidate enumeration, acquisition totals, BOMs, missing categories,
  warnings, assembly order and conservative upgrade guidance. Multiple candidates.
- CLI, server-rendered HTMX, JSON/YAML/CSV exchange, local search and read-only MCP.

## Explicitly incomplete
- No hardware facts or live listings are bundled. Demo data is invented and labelled.
  No manufacturer database, live availability check, scraper, API adapter, geocoding,
  radius filter, automatic spec extraction or LLM implementation is included.
- Compatibility is not certification. BIOS support lists are user-entered; actual
  installed firmware, ranks/population, CPU memory-controller constraints, lane
  sharing, SAS HBA/backplane topology, cooling performance, Linux version/driver and
  accelerator software matrix need external verification. No benchmark predictions.
- Planner topology is one CPU, motherboard, storage unit, PSU, chassis, cooler and
  optional single GPU. Homogeneous memory banks can reuse up to 16 owned/purchased
  DIMMs of the same model; mixed-model memory combinations and cross-seller DIMM
  banks are not exhaustively explored. Complete systems, SBCs, multi-socket servers,
  multiple GPUs/drives, networking equipment, repair parts and indivisible lots are
  cataloguable but not assembled by this planner. Search caps may miss better routes.
- Inventory is reused only when available and uninstalled. Known acquisition price
  is not included in incremental costs. No imputed resale/reuse savings or ungrounded
  replacement prices. Tax, travel and shipping aggregation across separate listings
  are not computed. Availability timestamps are recorded but never refreshed or
  automatically expired; reconfirm before buying. Cross-post detection is heuristic.
- No noise modelling, OS-specific request language, instruction-set requirements,
  upgrade optimization, negotiation drafts or automatic seller communication. Offers
  and responses are records only. Recording a state never contacts anyone.
- No cluster planning/capacity command or NixOS host generator yet; aggregate memory
  must never be represented as per-workload contiguous memory. Fleet comes later.
- Economics exposes observed price history and simple per-core/RAM/VRAM ratios only.
  Benchmarks per dollar/watt, annual electricity, time-on-market research, price index
  and asking-to-confirmed-sale matching require additional measured evidence.
- Provider interfaces and read-only MCP are foundations; external agents cannot
  mutate records via MCP. Integrations with other Moist projects are roadmap work.
- Single-user trusted local HTTP only. No user accounts, access control, TLS or
  remote-facing production hardening. Host allowlisting, CSP, form tokens and origin checks protect local access;
  a trusted proxy is needed before exposing it remotely. Whole-page data loading
  and short blocking DB tasks target a personal yard, not millions of records.
- YAML uses serde_yaml 0.9 (upstream deprecated) for the current restricted typed
  interchange schema. Replacing the parser is a tracked maintenance item before
  untrusted bulk/hosted ingestion. HTTP payload size is capped at 2 MiB.
- Design uses original technical SVG, system fonts and industrial dark tables.
  Reclaimed hardware photography and configuration-specific assembly illustrations
  are deferred; no unlicensed marketplace photos are copied.
