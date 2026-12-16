"""Run the Blood tests against ephemeral, loopback-only HTTP and TLS 1.3 peers."""
from http.server import ThreadingHTTPServer, BaseHTTPRequestHandler
import base64
import json
import os
from pathlib import Path
import ssl
import subprocess
import sys
import tempfile
import threading
import time


class Mock(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def answer(self, status, body):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        try:
            self.wfile.write(data)
        except OSError:
            pass

    def do_GET(self):
        auth = self.headers.get("Authorization")
        if auth == "Bearer example":
            assert self.path == "/api/info"
            self.server.bearer = True
        elif auth != "Basic "+base64.b64encode(b"opencode:fixture").decode():
            return self.answer(401, {})
        prefix = "/api/session/ses_test"
        if self.path == "/api/session/slow":
            time.sleep(.4)
        if self.path == "/api/session/missing":
            return self.answer(404, {})
        if self.path == "/api/session/denied":
            return self.answer(401, {})
        if self.path == "/api/event":
            assert self.headers["Accept"] == "text/event-stream"
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            cursor = self.headers.get("Last-Event-ID")
            assert cursor in (None, "stream-1")
            seq = 2 if cursor else 1
            for kind in ["session.text.delta", "session.tool.called", "session.idle"]:
                obj = dict(type=kind, data=dict(sessionID="ses_test", delta="été"))
                data = (f"id: stream-{seq}\ndata: "+json.dumps(obj, ensure_ascii=False)+"\r\n\r\n").encode()
                for b in data:
                    self.wfile.write(b"1\r\n"+bytes([b])+b"\r\n")
            self.wfile.write(b"0\r\n\r\n")
            return
        if self.command == "POST":
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            assert body == {"/api/session": dict(title="Review", location=dict(directory="/some folder")),
                            prefix+"/prompt": {"text": "hello\n\ncontext"}, prefix+"/interrupt": {}}[self.path]
        else:
            assert self.path in ("/api/info", prefix, "/api/session/slow",
                                 "/api/session?limit=50&archived=false&directory=%2Fsome%20folder",
                                 prefix+"/message?limit=50&order=desc")
        self.answer(200, {"data": {"id": "ses_test"}})

    do_POST = do_GET


def certificates(root):
    conf = root/"openssl.cnf"
    conf.write_text("""[req]
distinguished_name=dn
prompt=no
[dn]
CN=loopback
[ca]
basicConstraints=critical,CA:true
keyUsage=critical,keyCertSign,cRLSign
subjectKeyIdentifier=hash
[leaf]
basicConstraints=critical,CA:false
keyUsage=critical,digitalSignature
extendedKeyUsage=serverAuth
subjectAltName=IP:127.0.0.1
""")

    def ssl_cmd(*args):
        subprocess.run(["openssl", *args], cwd=root, check=True, stderr=subprocess.DEVNULL)
    for role in ("root","server"):
        ssl_cmd("ecparam","-genkey","-name","prime256v1","-noout","-out",role+".key")
    ssl_cmd("req","-new","-x509","-key","root.key","-out","root.pem","-days","2",
            "-config","openssl.cnf","-extensions","ca","-subj","/CN=Test CA")
    ssl_cmd("req","-new","-key","server.key","-out","server.csr","-config","openssl.cnf")
    ssl_cmd("x509","-req","-in","server.csr","-CA","root.pem","-CAkey","root.key","-set_serial","2",
            "-out","server.pem","-days","1","-extfile","openssl.cnf","-extensions","leaf")
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.load_cert_chain(root/"server.pem", root/"server.key")
    return ctx


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    for scheme in ("http","https"):
        with ThreadingHTTPServer(("127.0.0.1",0), Mock) as server:
            server.bearer = False
            if scheme == "https":
                server.socket = certificates(root).wrap_socket(server.socket,server_side=True)
            registration = root/"service.json"
            registration.write_text(json.dumps(dict(url=f"{scheme}://127.0.0.1:{server.server_port}",
                                                    password="fixture")))
            env = dict(os.environ, OC_TEST_REGISTRATION=str(registration),
                       OC_TEST_CA=str(root/"root.pem") if scheme == "https" else "")
            if scheme == "https":
                env.pop("OC_TEST_LIVE",None)
            threading.Thread(target=server.serve_forever,daemon=True).start()
            try:
                subprocess.run(sys.argv[1:], env=env, check=True)
                assert server.bearer, "test did not reach server"
                print(scheme, "mock passed", flush=True)
            finally:
                server.shutdown()
