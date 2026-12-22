"""Local, reviewable release preparation and narrowly scoped cleanup."""
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]

def clean(root=ROOT):
    target = root / "target"
    override = os.environ.get("CARGO_TARGET_DIR")
    if override and Path(override).resolve() != target.resolve():
        raise ValueError("Refusing custom CARGO_TARGET_DIR cleanup")
    if target.is_symlink():
        raise ValueError("Refusing symlink target")
    if target.exists():
        if not (target / ".rustc_info.json").is_file():
            raise ValueError("target is not recognized Cargo output")
        shutil.rmtree(target)

def metadata():
    pkg = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
    assert any(p["name"] == "scrapyard" and p["version"] == pkg["version"] for p in lock["package"])
    assert pkg["version"] in (ROOT / "CHANGELOG.md").read_text()
    for name in ["README.md", "LICENSE", "RELEASE.md", "docs/LIMITATIONS.md", "flake.lock"]:
        assert (ROOT / name).is_file(), name
    binary = ROOT / "target/release/scrapyard"
    assert subprocess.check_output([binary, "--version"], text=True).strip() == "scrapyard " + pkg["version"]
    return pkg, binary

def release():
    pkg, binary = metadata()
    dist = ROOT / "dist"
    if dist.is_symlink():
        raise ValueError("Refusing symlink dist")
    dist.mkdir(exist_ok=True)
    name = f"scrapyard-{pkg['version']}-{platform.system().lower()}-{platform.machine()}"
    dest = dist / (name + ".tar.gz")
    if dest.exists():
        raise ValueError(f"Refusing to overwrite {dest}")
    files = sorted(p for p in ROOT.rglob("*") if p.is_file() and not p.is_symlink()
                   and not set(p.relative_to(ROOT).parts).intersection({".git", "target", "dist", "artifacts", "__pycache__"})
                   and ".sqlite3" not in p.name and p.name != ".env")
    digest = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
    manifest = {"version": pkg["version"], "platform": platform.platform(),
                "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
                "source_sha256": {str(p.relative_to(ROOT)): digest(p) for p in files}}
    if (ROOT / ".git").exists():
        rev = subprocess.run(["git", "rev-parse", "HEAD"], cwd=ROOT, capture_output=True, text=True)
        manifest["revision"] = rev.stdout.strip() if rev.returncode == 0 else "uncommitted initial repository"
        manifest["git_status"] = subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT, text=True)
    else:
        manifest["revision"] = "uncommitted source tree"
    with tempfile.TemporaryDirectory(prefix="scrapyard-release-") as temp:
        stage = Path(temp) / name
        stage.mkdir()
        shutil.copy2(binary, stage / "scrapyard")
        for item in ["config", "docs", "scripts/backup.py", "static/fonts/OFL.txt", "README.md", "LICENSE", "RELEASE.md", "CHANGELOG.md"]:
            src = ROOT / item
            if src.is_dir(): shutil.copytree(src, stage / item, ignore=shutil.ignore_patterns("export.woff2"))
            else: shutil.copy2(src, stage / src.name)
        (stage / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
        with tarfile.open(dest, "x:gz") as archive:
            archive.add(stage, arcname=name)
        with tarfile.open(dest) as archive:
            archive.extractall(Path(temp) / "verify", filter="data")
        extracted = Path(temp) / "verify" / name
        assert digest(extracted / "scrapyard") == digest(binary)
        subprocess.run([extracted / "scrapyard", "--version"], check=True)
    (dist / (dest.name + ".sha256")).write_text(digest(dest) + "  " + dest.name + "\n")
    print(dest)

if __name__ == "__main__":
    {"clean": clean, "check": metadata, "release": release}[sys.argv[1]]()
