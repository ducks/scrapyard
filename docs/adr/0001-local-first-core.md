# ADR 0001: local-first deterministic core
Status: accepted, 2026-12-15.

Use one Rust crate with module boundaries, rusqlite with bundled SQLite, Axum and
Serde. This minimizes deployment requirements while retaining reusable APIs.
Use a synchronous repository behind short-lived HTTP blocking tasks; never hold a
SQLite connection across async network work. Migrate using SQLite user_version.

Use typed optional specifications plus evidence, not a universal property graph.
Use integer money and reject mixed currencies. Unknown shipping excludes a listing
from priced plans. Auctions are tracked but excluded from purchasable candidates.

Use four compatibility statuses and conservative completeness. Basic rules cannot
certify a machine; every unsupported applicable rule remains an explicit unknown.
Manual metadata is trusted only as user-supplied evidence, not manufacturer truth.

Use a bounded deterministic search with honest truncation reporting. Do not call
it a global minimum. Agent providers and discovery sources plug into proposals;
external side effects require a separate future authorization capability.

Initial open-source license: MIT, matching the SDD Rust foundation convention.
Date version: YYYYMMDD.0.PATCH in Cargo.toml. Local release prep never publishes.
