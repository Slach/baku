// Run the standalone client tests against loopback HTTP and TLS 1.3 endpoints.
import assert from "node:assert/strict"
import { spawn, execFileSync } from "node:child_process"
import { once } from "node:events"
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { createServer as http } from "node:http"
import { createServer as https } from "node:https"
import { tmpdir } from "node:os"
import { join } from "node:path"

const dir = mkdtempSync(join(tmpdir(), "client-test-"))
const base = "/api/session/ses_test"

function certificate() {
  const run = (...args) => execFileSync("openssl", args, { cwd: dir, stdio: "ignore" })
  writeFileSync(join(dir, "cert.cnf"), `[req]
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
`)
  for (const name of ["root", "server"]) run("ecparam", "-genkey", "-name", "prime256v1", "-noout", "-out", `${name}.key`)
  run("req", "-new", "-x509", "-key", "root.key", "-out", "root.pem", "-days", "2", "-config", "cert.cnf", "-extensions", "ca", "-subj", "/CN=Test CA")
  run("req", "-new", "-key", "server.key", "-out", "server.csr", "-config", "cert.cnf")
  run("x509", "-req", "-in", "server.csr", "-CA", "root.pem", "-CAkey", "root.key", "-set_serial", "2", "-out", "server.pem", "-days", "1", "-extfile", "cert.cnf", "-extensions", "leaf")
  return { key: readFileSync(join(dir, "server.key")), cert: readFileSync(join(dir, "server.pem")), minVersion: "TLSv1.3" }
}

async function exercise(scheme) {
  let bearer = false
  async function request(req, res) {
    const auth = req.headers.authorization
    if (auth === "Bearer example") {
      assert.equal(req.url, "/api/info")
      bearer = true
    } else assert.equal(auth, "Basic " + Buffer.from("opencode:fixture").toString("base64"))
    if (req.url === "/api/session/slow") return // Client deadline closes this request.
    if (req.url === "/api/session/missing") return res.writeHead(404).end("{}")
    if (req.url === "/api/session/denied") return res.writeHead(401).end("{}")
    if (req.url === "/api/event") {
      assert.equal(req.headers.accept, "text/event-stream")
      const id = req.headers["last-event-id"]
      if (id) assert.equal(id, "stream-1")
      res.writeHead(200, { "Content-Type": "text/event-stream", "Transfer-Encoding": "chunked" })
      for (const type of ["session.text.delta", "session.tool.called", "session.idle"]) {
        const payload = JSON.stringify({ type, data: { sessionID: "ses_test", delta: "été" } })
        for (const byte of Buffer.from(`id: stream-${id ? 2 : 1}\ndata: ${payload}\r\n\r\n`)) res.write(Buffer.from([byte]))
      }
      return res.end()
    }
    if (req.method === "POST") {
      let json = ""
      for await (const chunk of req) json += chunk
      const expected = {
        "/api/session": { title: "Review", location: { directory: "/some folder" } },
        [`${base}/prompt`]: { text: "hello\n\ncontext" },
        [`${base}/interrupt`]: {},
      }
      assert.deepEqual(JSON.parse(json), expected[req.url])
    } else assert(["/api/info", base, "/api/session?limit=50&archived=false&directory=%2Fsome%20folder", `${base}/message?limit=50&order=desc`].includes(req.url))
    res.end(JSON.stringify({ data: { id: "ses_test" } }))
  }
  const server = scheme === "https" ? https(certificate(), request) : http(request)
  server.listen(0, "127.0.0.1")
  await once(server, "listening")
  try {
    const registration = join(dir, "service.json")
    writeFileSync(registration, JSON.stringify({ url: `${scheme}://127.0.0.1:${server.address().port}`, password: "fixture" }))
    const env = { ...process.env, OC_TEST_REGISTRATION: registration, OC_TEST_CA: "" }
    if (scheme === "https") {
      env.OC_TEST_CA = join(dir, "root.pem")
      delete env.OC_TEST_LIVE
    }
    const child = spawn(process.argv[2], process.argv.slice(3), { env, stdio: "inherit" })
    const [code] = await once(child, "exit")
    assert.equal(code, 0)
    assert(bearer)
    console.log(`${scheme} mock passed`)
  } finally {
    server.close()
    server.closeAllConnections?.()
  }
}

try {
  await exercise("http")
  await exercise("https")
} finally {
  rmSync(dir, { recursive: true })
}
