"""Black-box acceptance workflow. Uses only an isolated temporary SQLite database."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
ROOT = Path(__file__).resolve().parents[1]
binary = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory(prefix="scrapyard-smoke-") as temp:
    db = Path(temp) / "yard.sqlite3"
    def run(*args, ok=True, input=None):
        result = subprocess.run([binary, "--config", ROOT / "config/scrapyard.toml", "--db", db, *args], capture_output=True, text=True, input=input)
        assert (result.returncode == 0) == ok, result.stderr
        return result.stdout
    run("init")
    run("import", str(ROOT / "data/demo.json"))
    run("import", str(ROOT / "data/demo.json"))
    plan = json.loads(run("build", "plan", "--budget", "400", "--workload", "ci", "--save"))
    assert plan["candidates"][0]["acquisition"]["minor"] == 20000
    assert plan["candidates"][0]["requirements_met"]
    builds = json.loads(run("build", "list"))
    assert json.loads(run("build", "validate", builds[0]["id"]))
    run("offer", "record", "prospect-cpu-6", "45", "--response", "Pending")
    run("prospects", "transition", "prospect-cpu-6", "watching")
    run("prospects", "transition", "prospect-cpu-6", "installed", ok=False)
    for fmt in ["json", "yaml", "csv"]:
        export = Path(temp) / ("backup." + fmt)
        run("export", "--format", fmt, "--output", str(export))
        restored = Path(temp) / (fmt + ".sqlite3")
        subprocess.run([binary, "--config", ROOT / "config/scrapyard.toml", "--db", restored, "import", export], check=True, capture_output=True)
        actual = subprocess.check_output([binary, "--config", ROOT / "config/scrapyard.toml", "--db", restored, "export"], text=True)
        assert json.loads(actual) == json.loads(run("export"))
        run("export", "--format", fmt, "--output", str(export), ok=False)
    output = run("mcp", input=json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}) + "\n")
    assert len(json.loads(output)["result"]["tools"]) == 5
    run("listing", "add", "file:///etc/passwd", ok=False)
print("PASS: CLI acquisition, planning, procurement, restart, backups and MCP")
