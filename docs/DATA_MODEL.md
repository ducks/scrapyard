# Data model, schema v1

All entity IDs are user-visible stable strings. Timestamps are RFC3339 UTC.
Money uses integer minor units and an explicit currency; no floating-point prices.
Unknown values are null, never zero. Specifications use canonical units (GiB, mm,
watts, MT/s) and closed enums for component kind, price kind and lifecycle state.

- Component: ID, manufacturer/model/part number, aliases, category, release date,
  optional structured specifications, evidence and notes.
- Listing: ID, URL/source/seller/location, component ID when identified, advertised
  text, quantity, condition, missing parts, posted/verified dates, price kind,
  asking/auction/sale amount and shipping. Identity is independent of source.
- Snapshot: immutable listing JSON and captured time; duplicates retain evidence.
- Price observation: amount, shipping, currency, price kind and timestamp.
- Procurement event: lifecycle state, timestamp and notes. Offer records separately
  capture amount, currency and seller response. Recording never contacts a seller.
- Inventory: one physical item per row; component ID, acquisition listing, serial,
  cost, condition, location, installed system, warranty, tests, repairs, measured
  power and resale estimate. Only available uninstalled inventory enters search.
- Build: saved request and immutable candidate result; BOM references inventory or
  listing IDs and quantities. Findings carry rule ID, status, explanation and action.

Core entities have separate SQLite tables with relational foreign keys and JSON
payloads for versioned typed optional fields. Histories are separate append-only
rows. Export bundles include schema version, all entities and histories. CSV uses
a documented entity/id/payload envelope to preserve nested fields losslessly.
Future migrations may promote frequently queried specs to indexed SQL columns.

Candidate core, RAM, VRAM and storage totals are null when a selected part lacks
the relevant specification. An absent category contributes zero units and required
absences are listed in missing. Historical numeric totals remain unchanged.
