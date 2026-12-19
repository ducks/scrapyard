"""Exercise real HTTP sessions against an isolated accounts file."""
import http.cookiejar
import os
from pathlib import Path
import re
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request


class Browser:
    def __init__(self):
        self.client = urllib.request.build_opener(
            urllib.request.ProxyHandler({}),
            urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.csrf = ""

    def request(self, path, status=200, **fields):
        payload = urllib.parse.urlencode(dict(csrf=self.csrf, **fields)).encode() if fields else None
        req = urllib.request.Request(origin + path, payload, {"Origin": origin})
        try:
            res = self.client.open(req, timeout=10)
        except urllib.error.HTTPError as err:
            res = err
        body = res.read().decode()
        assert res.status == status, (path, res.status, body[:250])
        if match := re.search('name="csrf" value="([a-f0-9]+)"', body):
            self.csrf = match[1]
        self.url = res.geturl()
        return body

    def post(self, action, status=200, **fields):
        return self.request("/action", status, action=action, **fields)


def scenario():
    a, b = Browser(), Browser()
    local = origin.replace("127.0.0.1", "localhost")
    with a.client.open(local + "/register?source=test", timeout=5) as response:
        assert response.geturl() == origin + "/register?source=test"
    for host, payload in [("example.org", None), (local.split("//")[1], b"action=login")]:
        req = urllib.request.Request(origin + "/action", payload, {"Host": host})
        try:
            a.client.open(req, timeout=5)
        except urllib.error.HTTPError as err:
            assert err.code == 400
        else:
            raise AssertionError("invalid host accepted")
    password = "synthetic phrase"
    for user, name in [(a, "alice"), (b, "bob")]:
        user.request("/register")
        user.post("register", username=name, password=password)
    def key(table):
        return db.execute(f"SELECT id FROM {table} ORDER BY rowid DESC").fetchone()[0]
    assert password not in db.execute("SELECT password_hash FROM users").fetchone()[0]
    spare = dict(category="Motherboard", model="Example X99", note="internal only")
    a.post("add_item", cost="1.234", status=422, **spare)
    a.post("add_item", cost="19.5", **spare)
    part = key("items")
    assert "19.50" in a.request("/inventory")
    a.post("add_bundle", name="Local pickup", cost="140")
    lot = key("acquisitions")
    a.post("edit_bundle", id=lot, name="Bulk", cost="140.00")
    a.post("add_item", acquisition=lot, cost="140", status=422, **spare)
    a.post("add_item", acquisition=lot, **spare)
    other = key("items")
    a.post("delete_bundle", id=lot, status=422)
    a.post("add_build", name="First", stage="Planning")
    build = key("builds")
    assert a.url.endswith("/builds/" + build)
    a.post("edit_build", id=build, name="Bench", stage="Testing", description="<script>")
    assert db.execute("SELECT share FROM builds").fetchone()[0] is None
    a.post("assign", id=build, item=part)
    page = a.post("assign", id=build, item=other)
    assert "1 of 2" in page and "19.50" in page
    a.post("delete_item", id=part, status=422)
    a.post("add_build", name="Second", stage="Planning")
    a.post("assign", id=key("builds"), item=part, status=422)
    assert "Example X99" not in b.request("/inventory")
    b.request("/builds/" + build, 404)
    b.post("delete_build", 422, id=build)
    b.post("edit_item", 422, id=part, **spare)
    b.post("add_item", 422, acquisition=lot, **spare)
    b.post("add_build", name="Bob", stage="Planning")
    b.post("assign", 422, id=key("builds"), item=part)
    old, a.csrf = a.csrf, b.csrf
    a.post("share", 403, id=build)
    a.csrf = old
    link = re.search('href="(/share/[^"]+)"', a.post("share", id=build))[1]
    anon = Browser()
    public = anon.request(link)
    assert "Bench" in public and public.count("Example X99") == 2
    for forbidden in ("<script>", "internal only", "Bulk", "19.50", "140.00", part, a.csrf, "<form"):
        assert forbidden not in public
    a.post("unshare", id=build)
    anon.request(link, 404)
    a.post("detach", id=build, item=part)
    a.post("delete_build", id=build)
    assert "0.00" in a.post("edit_item", id=part, cost="0", **spare)
    for item in (part, other):
        a.post("delete_item", id=item)
    a.post("delete_bundle", id=lot)
    a.post("logout")
    assert "Sign in" in a.request("/inventory")
    a.post("login", 422, username="alice", password="not the right password")
    assert "Second" in a.post("login", username="alice", password=password)
    assert not db.execute("PRAGMA foreign_key_check").fetchall()


with tempfile.TemporaryDirectory() as tmp:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        bind = f"127.0.0.1:{sock.getsockname()[1]}"
    origin = "http://" + bind
    path = Path(tmp) / "accounts.sqlite3"
    args = [sys.argv[1], "--db", path]
    env = {k: v for k,v in os.environ.items() if not k.startswith("SCRAPYARD_")}
    with sqlite3.connect(Path(tmp) / "legacy.sqlite3") as old:
        old.execute("PRAGMA user_version=1")
    assert subprocess.run([args[0], "--db", Path(tmp) / "legacy.sqlite3", "check"],
                          env=env, capture_output=True).returncode != 0
    for closed in (False, True):
        config = Path(tmp) / "test.toml"
        settings = Path("config/scrapyard.toml").read_text()
        config.write_text(settings.replace("registration = true", "registration = false") if closed else settings)
        proc = subprocess.Popen([*args, "--config", config, "serve", "--bind", bind, "--origin", origin], env=env)
        try:
            for _ in range(100):
                if proc.poll() is not None:
                    raise RuntimeError("startup failed")
                try:
                    Browser().request("/")
                    break
                except urllib.error.URLError:
                    time.sleep(.05)
            if closed:
                c = Browser()
                assert "Create account" not in c.request("/")
                c.post("register", 422, username="new", password="synthetic phrase")
                c.post("login", username="alice", password="synthetic phrase")
            else:
                with sqlite3.connect(path) as db:
                    scenario()
                db.close()
        finally:
            proc.terminate()
            proc.wait(timeout=10)
print("Account and build workflow passed")
