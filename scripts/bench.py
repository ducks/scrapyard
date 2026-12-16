"""Bounded local planner timing with correctness checks, no performance claim."""
import hashlib
import json
from pathlib import Path
import platform
import subprocess
import tempfile
import time
ROOT = Path(__file__).resolve().parents[1]
exe = ROOT / "target/release/scrapyard"
with tempfile.TemporaryDirectory(prefix="scrapyard-bench-") as tmp:
    base = [exe, "--db", str(Path(tmp) / "bench.db"), "--config", ROOT / "config/scrapyard.toml"]
    subprocess.run([*base, "import", ROOT / "data/demo.json"], check=True, capture_output=True)
    samples = []
    for _ in range(10):
        start = time.perf_counter()
        p = json.loads(subprocess.check_output([*base, "build", "plan", "--budget", "400", "--workload", "ci"]))
        samples.append(time.perf_counter() - start)
        assert p["candidates"][0]["acquisition"]["minor"] == 20000
        assert p["candidates"][0]["requirements_met"]
    data = {"fixture": "data/demo.json v1", "samples_seconds": samples, "platform": platform.platform(),
            "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(),
            "measured": "process startup, DB read, planner and serialization; excludes seed", "searches": p["searched"],
            "fixture_sha256": hashlib.sha256((ROOT / "data/demo.json").read_bytes()).hexdigest(),
            "config_sha256": hashlib.sha256((ROOT / "config/scrapyard.toml").read_bytes()).hexdigest(),
            "binary_sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
            "git_status": subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT, text=True)}
    out = ROOT / "artifacts/bench.json"
    out.parent.mkdir(exist_ok=True)
    out.write_text(json.dumps(data, indent=2))
    print(out.read_text())
