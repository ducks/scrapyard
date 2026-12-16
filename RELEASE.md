# Releases and operations

Cargo.toml owns YYYYMMDD.0.PATCH. Update Cargo.lock with Cargo and add truthful notes
in CHANGELOG.md. Run make release: checks, optimized build, metadata validation,
version probe, local archive, checksums and manifest. No commit, tag, push or remote
publication occurs. dist/ archives are never overwritten. Review artifacts before
any separately authorized publication. CI uploads build artifacts, not public releases.

The manifest records source hashes, Git revision when available and dirty status.
The binary archive contains config, docs, license and a runnable CLI. Local source
and artifact identity are recorded; cross-toolchain byte reproducibility is not
claimed. Linux x86_64 is the initial verified target; aarch64 Nix output is declared
but requires a real platform check. No signing, cross-compilation or automated tags.
Container base images and CI actions use version tags rather than digest pins;
Cargo.lock and flake.lock pin application/Nix dependencies.

For a release failure, preserve logs, fix the failing stage and rerun. Never replace
an existing public tag or artifact. A failed partial publication requires checking
remote state before retrying. Keep prior binaries/config and a pre-upgrade database
backup. Test restore into a separate path before production replacement.

SQLite migrations run transactionally at startup. Newer schema versions are refused.
Export a consistent portable backup with `scrapyard export --output backup.json`;
restore with `scrapyard --db restored.sqlite3 import backup.json`. For byte-for-byte
SQLite backups, stop the service or use SQLite's backup command; copying only the
main file during WAL writes is unsafe. Do not roll back a binary across incompatible
schema versions without restoring a compatible backup. The schema currently is v1.

Docker: `docker compose up --build -d`, inspect `/healthz`, then `docker compose logs`.
Healthcheck verifies DB access; HTTP health is available separately. `docker compose
down` retains the named volume. `docker compose down --volumes` destroys this
project's volume and must be an intentional user operation. Container runs as UID
10001; mount writable data accordingly. Keep the loopback port binding.
