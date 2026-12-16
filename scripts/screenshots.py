"""Capture the running seeded UI with system Chromium; inspect images manually."""
import os
from pathlib import Path
import shutil
import subprocess
ROOT = Path(__file__).resolve().parents[1]
url = os.environ.get("SCRAPYARD_SCREENSHOT_URL", "http://127.0.0.1:8740")
chromium = shutil.which("chromium") or shutil.which("google-chrome")
if not chromium:
    raise SystemExit("Chromium is required; enter nix develop")
out = ROOT / "artifacts/screens"
out.mkdir(parents=True, exist_ok=True)
for name, size in [("desktop", "1440,1100"), ("mobile", "390,844")]:
    subprocess.run([chromium, "--headless", "--disable-gpu", "--hide-scrollbars", "--no-sandbox",
                    "--virtual-time-budget=1500", "--window-size=" + size,
                    "--screenshot=" + str(out / (name + ".png")), url], check=True)
print("Captured desktop/mobile. Inspect both images; capture alone is not visual verification.")
