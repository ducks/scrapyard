"""Exercise real HTTP sessions against an isolated accounts file."""
import http.cookiejar
import json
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


def mcp_flow(a, b):
    def token(user):
        assert "Generate token" in user.request("/connections")
        return re.search(r'value="(sy_[0-9a-f]{64})"', user.post("issue_token"))[1]

    def rpc(secret, method, params, status=200):
        headers = {"Accept": "application/json, text/event-stream",
                   "Content-Type": "application/json", "Authorization": "Bearer " + secret}
        data = json.dumps(dict(jsonrpc="2.0", id=1, method=method, params=params)).encode()
        req = urllib.request.Request(origin + "/mcp", data, headers)
        try:
            result = a.client.open(req, timeout=8)
        except urllib.error.HTTPError as exc:
            result = exc
        body = result.read()
        assert result.status == status, (result.status, body[:300])
        if status == 200:
            response = json.loads(body)
            assert "result" in response, response
            return response["result"]

    def call(secret, args=None, fail=False):
        response = rpc(secret, "tools/call", {
            "name": "list_inventory" if args is None else "create_build",
            "arguments": args or {}})
        assert response.get("isError", False) == fail, response
        if not fail:
            return json.loads(response["content"][0]["text"])

    alice, bob = token(a), token(b)
    assert alice not in a.request("/connections")
    rpc("", "tools/list", {}, 401)
    info = rpc(alice, "initialize", dict(protocolVersion="2025-06-18", capabilities={},
                                  clientInfo=dict(name="fixture", version="1")))
    assert "tools" in info["capabilities"], info
    assert {t["name"] for t in rpc(alice, "tools/list", {})["tools"]} == {"list_inventory", "create_build"}
    a.post("add_item", category="GPU", model="Spare", note="confidential")
    inventory = call(alice)
    assert "confidential" not in str(inventory)
    spare = inventory["items"][0]["id"]
    assert not call(bob)["items"]
    draft = dict(name="Studio", existing_ids=[spare], bundle=dict(name="Lot", cost="145.50"),
                 parts=[dict(category="Memory", model="Example", quantity=2)])
    call(bob, draft, True)
    assert not call(bob)["items"]
    assert not call(alice, dict(draft, dry_run=True))["created"]
    bad = dict(draft, parts=draft["parts"] + [dict(category="CPU", model="Test", cost="1")])
    call(alice, bad, True)
    assert call(alice) == inventory
    assert db.execute("SELECT count(*) FROM acquisitions").fetchone()[0] == 0
    result = call(alice, draft)
    assert result["created"] and result["units"] == 3
    assert "Studio" in a.request(result["url"].removeprefix(origin))
    call(alice, draft, True)
    assert db.execute("SELECT cost FROM acquisitions").fetchall() == [(14550,)]
    assert len(call(alice)["items"]) == 3
    a.post("revoke_token")
    rpc(alice, "tools/list", {}, 401)
    assert not call(bob)["items"]


def email_flow(mail):
    def code():
        return re.search(r"^([a-f0-9]{32})$", mail.read_text(), re.M)[1]

    password = "synthetic password"
    user = dict(username="casey", password=password)
    a, b, other, reset = (Browser() for _ in range(4))
    a.request("/register")
    a.post("register", 422, **user)
    address = "casey@example.test"
    a.post("request_registration", email=address)
    expired = code()
    with sqlite3.connect(path) as fixture:
        fixture.execute("UPDATE challenges SET expires=0")
    a.post("register",422,code=expired,**user)
    a.post("request_registration",email=address)
    signup = code()
    a.post("register", code=signup, **user)
    assert address in a.request("/settings")
    b.request("/register")
    b.post("register", 422, username="other", password=password, code=signup)
    b.post("login", **user)
    assert "2 active sessions" in b.request("/settings")
    a.post("other_sessions")
    assert "Sign in" in b.request("/settings")
    a.post("add_build", name="Demo", stage="Planning")
    a.post("add_item", model="Own part", category="CPU", note="local note")
    token = re.search(r'value="(sy_[0-9a-f]{64})"', a.post("issue_token"))[1]
    data = a.post("export_account")
    assert json.loads(data)["email"] == address
    assert "local note" in data and "Demo" in data and "Studio" not in data
    assert all(x not in data for x in (token, password, a.csrf, "password_hash"))
    reset.request("/recover")
    reset.post("request_reset", email=address)
    new = "second synthetic password"
    recovery = code()
    reset.post("reset", password=new, code=recovery)
    reset.post("reset", 422, password=password, code=recovery)
    assert "Sign in" in a.request("/settings")
    reset.post("login", 422, **user)
    reset.post("login", username="casey", password=new)
    assert "Generate token" in reset.request("/connections")
    reset.post("change_password", password=new, new_password=password)
    reset.post("login", **user)
    reset.post("delete_account", 422, confirm="alice", password=password)
    reset.post("delete_account", confirm="casey", password=password)
    reset.post("login", 422, **user)
    other.request("/")
    other.post("login", username="alice", password="synthetic phrase")
    other.post("attach_email", password="synthetic phrase", email="alice@example.test")
    other.post("verify_email", code=code())
    assert "alice@example.test" in other.request("/settings")
    with sqlite3.connect(path) as check:
        assert not check.execute("SELECT 1 FROM items WHERE model='Own part'").fetchone()
        assert not check.execute("PRAGMA foreign_key_check").fetchall()


def admin_flow():
    a, member, anon, guest = (Browser() for _ in range(4))
    password = "synthetic phrase"
    for user,name in [(a,"alice"),(member,"bob")]:
        user.request("/")
        user.post("login",username=name,password=password)
    member.request("/admin",403)
    member.post("admin_promote",403,id="bob")
    assert "Administration" in a.request("/settings")
    a.post("admin_suspend",422,id="alice")
    def invite():
        return re.search('readonly value="([a-f0-9]{32})"',a.post("admin_invite"))[1]
    revoked = invite()
    a.post("admin_revoke_invites")
    code = invite()
    assert "Invitation" in guest.request("/register")
    guest.post("register",422,username="third",password=password,invite=revoked)
    guest.post("register",username="third",password=password,invite=code)
    anon.request("/register")
    anon.post("register",422,username="fourth",password=password,invite=code)
    token = re.search('readonly value="(sy_[a-f0-9]{64})"', guest.post("issue_token"))[1]
    payload = dict(jsonrpc="2.0", id=1, method="tools/call",
                   params=dict(name="create_build", arguments=dict(name="Oversize",
                   parts=[dict(quantity=2, model="Bench", category="CPU")])))
    req = urllib.request.Request(origin+"/mcp",json.dumps(payload).encode(),{
        "Authorization":"Bearer "+token, "Content-Type":"application/json",
        "Accept":"application/json, text/event-stream"})
    with guest.client.open(req,timeout=5) as response:
        failure=json.load(response)["result"]
        assert failure["isError"] and "quota" in failure["content"][0]["text"]
    guest.post("revoke_token")
    guest.post("add_build",name="Workstation",stage="Planning")
    key = guest.url.split("/")[-1]
    guest.post("add_build",422,name="Second",stage="Planning")
    guest.post("add_item",model="Sample",category="CPU")
    guest.post("add_item",422,model="Second",category="CPU")
    guest.post("add_bundle",name="Lot")
    guest.post("add_bundle",422,name="Lot2")
    guest.post("publish",id=key)
    assert "Report this build" in member.request("/@third/workstation")
    member.post("report",handle="third",slug="workstation",reason="Synthetic report")
    assert "Synthetic report" in a.request("/admin")
    a.post("admin_hide",id="third",slug="workstation")
    anon.request("/@third/workstation",404)
    guest.post("publish",422,id=key)
    guest.post("share",422,id=key)
    a.post("admin_release",id="third",slug="workstation")
    guest.post("publish",id=key)
    anon.request("/@third/workstation")
    guest.post("issue_token")
    a.post("admin_suspend",id="third")
    anon.request("/@third/workstation",404)
    guest.post("add_build",401,name="Bad",stage="Testing")
    guest.request("/")
    guest.post("login",422,username="third",password=password)
    a.post("admin_restore",id="third")
    guest.post("login",username="third",password=password)
    assert "Generate token" in guest.request("/connections")
    anon.request("/@third/workstation",404)
    a.post("admin_promote",id="bob")
    member.request("/admin")
    a.post("admin_demote",id="bob")
    member.request("/admin",403)
    print("Role, invite, moderation, quota and revocation flows passed")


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
    anon.request("/@alice",404)
    b.post("publish",422,id=build)
    assert "/@alice/bench" in a.post("publish", id=build)
    assert "/@alice/bench" in anon.request("/@alice")
    assert "Example X99" in anon.request("/")
    assert "/@alice/bench" in anon.request("/explore?q=x99")
    assert "/@alice/bench" in anon.request("/explore?q=ALICE")
    assert "/@alice/bench" not in anon.request("/explore?q=internal")
    assert "Second" not in anon.request("/explore")
    assert "Second" in a.request("/dashboard")
    visible=anon.request("/@alice/bench")
    assert "Example X99" in visible and "internal only" not in visible and "noindex" not in visible
    anon.request("/@bob/bench",404)
    a.post("add_build", name="Bench!", stage="Planning")
    duplicate=key("builds")
    assert "/@alice/bench-2" in a.post("publish",id=duplicate)
    a.post("edit_build",id=duplicate,name="Different",stage="Planning")
    assert "Different" in anon.request("/@alice/bench-2")
    a.post("delete_build",id=duplicate)
    anon.request("/@alice/bench-2",404)
    a.post("share",id=build)
    assert "Example X99" not in anon.request("/")
    assert "/@alice/bench" not in anon.request("/explore?q=x99")
    anon.request(link,404)
    anon.request("/@alice/bench",404)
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
    mcp_flow(a,b)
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
    mail = Path(tmp) / "mail"
    fake = Path(tmp) / "sendmail"
    fake.write_text("#!" + sys.executable + "\nimport sys\nopen(" + repr(str(mail)) + ", 'w').write(sys.stdin.read())\n")
    fake.chmod(0o700)
    for mode in ("standard", "closed", "mail", "admin", "limits"):
        closed = mode == "closed"
        config = Path(tmp) / "test.toml"
        settings = Path("config/scrapyard.toml").read_text()
        if mode == "mail":
            settings = f'sendmail = "{fake}"\n' + settings
        if mode == "limits":
            settings = settings.replace("auth_per_identity = 12","auth_per_identity = 2")
        if mode == "admin":
            subprocess.run([*args, "promote", "--user", "alice"], check=True, env=env)
            settings = settings.replace("invite_only = false","invite_only = true")
            settings = re.sub(r"^(items|builds|acquisitions) = [0-9]+", r"\1 = 1", settings, flags=re.M)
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
            Browser().request("/healthz")
            if mode == "limits":
                c = Browser()
                c.request("/")
                for action in ("login", "register"):
                    name = "alice" if action == "login" else "trial"
                    for status in (422, 422, 429):
                        c.post(action, status, username=name,password="short")
                c.post("login",username="bob",password="synthetic phrase")
                c.post("admin_invite",403)
                moved = Path(tmp)/"saved.sqlite3"
                path.rename(moved)
                try:
                    c.request("/healthz",503)
                    assert not path.exists()
                finally:
                    moved.rename(path)
                c.request("/healthz")
                print("HTTP rate limits and readiness recovery passed")
            elif mode == "admin":
                admin_flow()
            elif mode == "mail":
                email_flow(mail)
            elif closed:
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
