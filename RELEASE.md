# Releases

Run **Actions → Release → Run workflow** for a dry run. Download the
scrapyard-linux-x86_64 artifact to review the archive and SHA-256 file.
Manual runs never publish, even when run against a tag.

To publish, update Cargo.toml, Cargo.lock and CHANGELOG.md together, merge
to main and wait for Verify to pass. From a clean, current main checkout,
push only the intended version tag.

```sh
version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])')
git tag -a "v$version" -m "Scrapyard $version"
git push origin "refs/tags/v$version"
```

Release checks the tagged commit belongs to main and the tag matches the
package. It runs make release on Ubuntu 24.04, verifies the checksum and
smoke-tests the extracted Linux x86_64 executable. A separate job creates
a GitHub release with generated notes and both files. Use a fresh version
for corrections. Deployment, DNS, database imports and the separately
licensed display font remain outside this workflow.

## Local packaging

Run make check and then make release on a clean checkout with Rust and Python 3.12+.
Inspect the local archive under dist. Use a new accounts database and verify signup,
part assignment and link revocation on loopback. Keep existing workbench files
and services separate. Local packaging never publishes.
