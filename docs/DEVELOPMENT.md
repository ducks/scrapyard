# Development workflow

Library modules contain shared behavior; main.rs is the CLI boundary and web.rs
renders server HTML and handles forms. Configuration and fixtures are external.
Store operations validate typed inputs; all import records commit atomically.

Run `make setup`, `make check`, `make build`. Tests use isolated temporary databases
or in-memory SQLite, no network, no existing demo database and no LLM. Regression
fixtures are entirely synthetic; do not treat their specifications as catalog facts.
The CLI smoke workflow crosses process boundaries, reopens SQLite, saves/validates
a plan, records offers, rejects invalid states and restores every export format.

For visual review:
1. `make seed` using the dedicated demo.sqlite3 (idempotent before explicit edits).
2. `cargo run --locked -- --db demo.sqlite3 serve`.
3. `make screenshots` uses system Chromium and writes artifacts/screens/*.png.
4. Inspect the desktop and mobile images for contrast, clipping, labels and form
   visibility. Exercise listing capture, invalid input, planning and event recording
   in the browser. Open the compatibility details. Recapture after changes.

Screenshots are real application captures, not mockups or pixel-diff tests. Do not
accept a screenshot merely because a file exists. Browser integration assertions
are in tests/web.rs; actual HTMX behavior must also be exercised in a browser.
Screenshot tooling uses headless Chromium with its process sandbox disabled for
local automation; only point it at your own local test page.

`make bench` records raw planner timings and correctness for the fixed demo fixture.
It includes process startup and data reads. Record machine/compiler changes when
comparing runs and never treat one timing as a performance improvement.

Vendored HTMX 2.0.8 was copied from the existing highinference/static/js distribution;
its license is static/htmx.LICENSE. It is served locally and needs no CDN at runtime.
Update intentionally, preserve license and re-run browser interaction checks.

To contribute, add domain fixtures for the actual failure mode. New compatibility
rules need both supported and unsupported/missing-data cases. Do not turn unknown
into compatible by default. New external adapters require source policy/rate-limit
review and a proposal/review boundary before they can affect procurement.
