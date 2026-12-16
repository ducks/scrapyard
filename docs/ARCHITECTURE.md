# Architecture

A modular Rust library owns the domain; a single binary exposes CLI, Axum HTTP and
stdio MCP. Modules: model, store, compatibility, planner, exchange, integrations,
web and main. SQLite uses foreign keys, WAL, busy timeout, transactional versioned
migrations and atomic imports. No network operation is needed for core workflows.

Data flow: user evidence → validated catalog/listings → immutable snapshots and
procurement events → available inventory/prospects → deterministic candidate search
→ compatibility findings and incomplete/conditional BOMs → user decision.

The catalog separates model identity from individual owned items and marketplace
listings. Structured specifications remain optional. Evidence records capture
source, observation time and measured/advertised/estimated/unknown quality.
Conflicting sources are retained; catalog edits require explicit user resolution.

The planner is a bounded enumerator for one machine, not a global optimizer. It
prefers low acquisition cost, includes shipping only when known, and labels bounds
and verification gaps. Workload requirements come from runtime configuration.
No LLM can override deterministic incompatibilities. Agent adapters return proposals
and evidence, not mutations or permission grants. Integrations are optional traits.

HTTP is a loopback-oriented single-user service. Mutating forms require a per-process
CSRF token and origin checks. All HTTP requests validate a configured Host allowlist
and receive a restrictive Content Security Policy. Escape untrusted text; never fetch submitted URLs.
Serve HTMX locally. Remote deployment requires a trusted authenticated proxy and
network controls; those are not provided by the MVP.
