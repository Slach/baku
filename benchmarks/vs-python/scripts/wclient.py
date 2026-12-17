"""One-shot client for worker.py:  python3 wclient.py PORTFILE script.py ['{"json":"params"}']
Prints the reply JSON; exits 0 when the code ran, 1 when it raised."""
import json, socket, struct, sys

port = int(open(sys.argv[1]).read())
code = open(sys.argv[2]).read()
params = json.loads(sys.argv[3]) if len(sys.argv) > 3 else {}
s = socket.create_connection(("127.0.0.1", port))
data = json.dumps({"code": code, "params": params, "name": sys.argv[2]}).encode()
s.sendall(struct.pack(">I", len(data)) + data)
f = s.makefile("rb")
n = struct.unpack(">I", f.read(4))[0]
reply = json.loads(f.read(n))
print(json.dumps(reply, indent=1))
sys.exit(0 if reply["ok"] else 1)