# Portable import/export

All imports use a schema-versioned Bundle and one SQLite transaction. Absent
collections default to empty. Identical IDs are idempotent; conflicting content
fails without partial writes. Explicit edit commands are separate from import.
Unknown fields are rejected to catch misspelled specifications, not discarded.

Minimal owned component example:

```json
{
  "schema_version": 1,
  "components": [{
    "id": "my-case", "kind": "case", "manufacturer": "Unknown",
    "model": "My old ATX case", "specs": {},
    "evidence": [{"source":"Owner inspection","observed_at":"2026-12-15T12:00:00Z",
      "quality":"unknown","note":"Model and supported form factors need verification"}]
  }],
  "inventory": [{"id":"case-physical-1","component_id":"my-case",
    "state":"available","location":"Workshop shelf"}]
}
```

Every inventory row is ONE physical unit. Catalog components represent models;
listings describe offerings. Multiple DIMMs require multiple owned rows or a listing
quantity. Installed items or items with a system assignment are excluded from reuse.
Acquisition costs may be unknown. An omitted price is not a zero-cost acquisition.

Component kinds: cpu, gpu, motherboard, memory, storage, psu, cooler, case,
network_adapter, switch, system, sbc. Cases include server chassis. Specs canonical
strings must agree exactly (e.g. AM4, DDR4, ATX, SATA). Memory types should use
udimm, ecc_udimm, rdimm, lrdimm; ECC alone is not a buffering type. CPU/board memory
controller constraints still require manual verification. Fields are defined in
src/model.rs; data/demo.json shows a populated synthetic reference.

All capacity fields use GiB, lengths use mm, powers W, speeds MT/s. Specification
values are optional. `power_w` is an estimate used to total component load; it is
not automatically a measured wall draw or PSU rating. PSU `psu_w` is nameplate
capacity. Evidence quality: measured, advertised, estimated, unknown. Put conflicting
sources in evidence and leave a resolved spec absent until a human chooses it.
There is no automated per-field confidence reconciliation yet.

Money: `{ "minor": 6000, "currency": "USD" }` represents USD 60.00. Decimal CLI/form
inputs accept at most two decimal places. All supported currencies use two decimal
minor-unit formatting in this MVP; no FX conversion. Price kinds: fixed, asking,
negotiated, auction_bid, completed_sale. A negotiated quote is not a completed sale.
Listing shipping is explicit; use zero for known free shipping/pickup. Listing
quantity is physical units and price is per unit, not a bundle total. Do not split
a seller's indivisible lot into individually purchasable parts.

`posted_at`, `verified_at`, event times and evidence observation times are RFC3339.
`release_date` is YYYY-MM-DD. Submitted URLs must be HTTP(S) without embedded
credentials. They are stored, never fetched. Duplicate URLs are rejected; possible
cross-posts are reported by `listing duplicates`. Mark `duplicate_of` via explicit
listing edit only after review. Similarity is a signal, not automatic identity.

CSV is intentionally lossless, not a flat spreadsheet catalog:

```csv
entity,id,payload
schema_version,schema,1
```

Each remaining row contains entity type (component, listing, inventory, event,
offer, snapshot, build), ID, and a JSON payload quoted by the CSV writer. CSV IDs
must match payload IDs. JSON/YAML/CSV all include histories and saved build results.
Unknown schema versions fail. Export files are created exclusively and never
silently overwrite existing backups. SQLite snapshot reads ensure coherent exports.
