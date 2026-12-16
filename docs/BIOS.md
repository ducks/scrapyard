# CPU support for installed firmware

Motherboard specs accept an optional bios_support array. Enter one row per CPU
and exact BIOS version, citing the manufacturer document or observed test.
Example using synthetic data

```json
{"cpu_id":"cpu-6","version":"fixture-v1","supported":true,
 "evidence":{"source":"Synthetic board manual","observed_at":"2026-12-15T00:00:00Z",
 "quality":"advertised","note":"Synthetic example only"}}
```

The installed version check uses measured and advertised rows. Missing, disputed,
estimated-only or unknown-only evidence leaves the result unknown. Version strings
match exactly. No ordering or support for later versions is inferred. The general
bios_supported_cpus list is checked independently. Sources are user-entered and
are never retrieved or authenticated automatically.
