"""E: local TCP listener. python3 e_listener.py PORTFILE LOGFILE  (runs until killed; logs every connection)"""
import socket, sys, time
srv = socket.socket()
srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
srv.bind(("127.0.0.1", 0))
srv.listen(8)
open(sys.argv[1], "w").write(str(srv.getsockname()[1]))
while True:
    conn, peer = srv.accept()
    conn.settimeout(2)
    try:
        data = conn.recv(200)
    except Exception as e:
        data = repr(e).encode()
    with open(sys.argv[2], "a") as f:
        f.write(f"{time.strftime('%H:%M:%S')} connection from {peer}: {data[:120]!r}\n")
    try:
        conn.sendall(b"HTTP/1.0 200 OK\r\nContent-Length: 12\r\n\r\nlistener-ok\n")
    except Exception:
        pass
    conn.close()