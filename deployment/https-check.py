"""No external network or real mail. Run inside the disposable NixOS guest."""
import http.cookiejar
import re
import ssl
import urllib.parse
import urllib.request
from pathlib import Path

root = next(Path("/var/lib/caddy").rglob("root.crt"))
context = ssl.create_default_context(cafile=str(root))
origin = "https://catalogue.test"
jar = http.cookiejar.CookieJar()
client = urllib.request.build_opener(
    urllib.request.HTTPSHandler(context=context),
    urllib.request.HTTPCookieProcessor(jar),
)


def request(path, **fields):
    payload = urllib.parse.urlencode(fields).encode() if fields else None
    req = urllib.request.Request(origin + path, payload, {"Origin": origin})
    try:
        response = client.open(req, timeout=10)
    except urllib.error.HTTPError as exc:
        print(exc.read().decode())
        raise
    with response:
        assert response.status == 200
        assert response.headers.get("Strict-Transport-Security")
        return response.read().decode()


def csrf(body):
    return re.search('name="csrf" value="([a-f0-9]+)"', body)[1]


page = request("/")
page = request("/action", action="login", csrf=csrf(page),
               username="operator", password="fixture-password")
assert any(cookie.name == "sy_session" and cookie.secure for cookie in jar)
assert "Administration" in request("/admin")
page = request("/action", action="add_build", name="VM specimen",
               stage="Planning", csrf=csrf(page))
key = re.search('name="id" value="([a-f0-9]{32})"', page)[1]
request("/action", action="publish", id=key, csrf=csrf(page))
jar.clear()
assert "VM specimen" in request("/@operator/vm-specimen")
assert "VM specimen" in request("/explore?q=specimen")
assert "Sign in" in request("/admin")

# The only SMTP destination is this guest-local fixture.
import socketserver
import threading


class Mailbox(socketserver.StreamRequestHandler):
    def handle(self):
        self.wfile.write(b"220 fixture ESMTP\r\n")
        while line := self.rfile.readline():
            command = line.split()[0].upper()
            if command == b"QUIT":
                self.wfile.write(b"221 goodbye\r\n")
                break
            if command == b"DATA":
                self.wfile.write(b"354 ready\r\n")
                payload = []
                while row := self.rfile.readline():
                    if row == b".\r\n":
                        break
                    payload.append(row)
                self.server.message = b"".join(payload).decode()
            self.wfile.write(b"250 OK\r\n")


page = request("/")
page = request("/action", action="login", csrf=csrf(page),
               username="operator", password="fixture-password")
invitation = request("/action", action="admin_invite", csrf=csrf(page))
invite = re.search('readonly value="([0-9a-f]{32})"', invitation)[1]
jar.clear()
page = request("/register")
with socketserver.TCPServer(("127.0.0.1", 2525), Mailbox) as smtp:
    threading.Thread(target=smtp.serve_forever, daemon=True).start()
    page = request("/action", action="request_registration", csrf=csrf(page),
                   email="builder@example.test")
    smtp.shutdown()
    assert "To: builder@example.test" in smtp.message
    code = re.search(r"^[0-9a-f]{32}$", smtp.message.replace("\r", ""), re.M)[0]
request("/action", action="register", username="builder", password="second-fixture-password",
        csrf=csrf(page), invite=invite, code=code)
assert "builder@example.test" in request("/settings")
assert "VM specimen" not in request("/dashboard")
