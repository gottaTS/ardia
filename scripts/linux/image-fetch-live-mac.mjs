import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync, rmSync, existsSync } from "node:fs";
import http from "node:http";
import https from "node:https";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { deflateSync } from "node:zlib";
const [smoke, appArg, label, outArg] = process.argv.slice(2);
const app = resolve(appArg), out = resolve(outArg);
const { resolveAppLayout, seedSession, tryConnectUnix, displayLaunch, statusReady, encodePng, captureX11Frame } = await import(resolve(smoke, "smoke-gpui.mjs"));
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const root = mkdtempSync(join(homedir(), ".img-"));
execFileSync("openssl", ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", `${root}/k`, "-out", `${root}/c`, "-days", "2", "-subj", "/CN=127.0.0.1", "-addext", "subjectAltName=IP:127.0.0.1"], { stdio: "ignore" });
const solid = (rgb) => encodePng({ width: 64, height: 64, pixels: Buffer.concat(Array(64 * 64).fill(Buffer.from(rgb))) });
const LOCAL = [0, 170, 60], SAVED_PRIVATE = [200, 0, 180], SAVED_PUBLIC = [230, 120, 0];
const image = (url) => solid(url.includes("/local-") ? LOCAL : url.includes("/privateDirect-saved") ? SAVED_PRIVATE : url.includes("/public-saved") ? SAVED_PUBLIC : [120, 120, 120]);
const wav = (() => { const n = 8000 * 20, b = Buffer.alloc(44 + n * 2); b.write("RIFF"); b.writeUInt32LE(36 + n * 2, 4); b.write("WAVEfmt ", 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22); b.writeUInt32LE(8000, 24); b.writeUInt32LE(16000, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write("data", 36); b.writeUInt32LE(n * 2, 40); for (let i = 0; i < n; i++) b.writeInt16LE(Math.round(6000 * Math.sin(i / 3)), 44 + i * 2); return b; })();
const hits = [], port = {};
const cases = {
  public: () => `http://127.0.0.1:${port.web}`,
  publicHttps: () => `https://127.0.0.1:${port.tls}`,
  privateDirect: () => `http://127.0.0.1:${port.lan}`,
  privateRedirect: () => `http://127.0.0.1:${port.web}/to/lan`,
  downgradeFirst: () => `https://127.0.0.1:${port.tls}/to/web`,
  downgradeLater: () => `http://127.0.0.1:${port.web}/to/tls/to/web`,
};
const page = (name) => { const u = (kind) => `${cases[name]()}/img/${name}-${kind}.png`; if (name === "local") return `<!doctype html><title>local</title><link rel=icon href="/img/local-icon.png"><body>local`; return `<!doctype html><title>${name}</title><link rel=icon href="${u("icon")}"><audio id=a loop autoplay src="/tone.wav"></audio><script>navigator.mediaSession.metadata=new MediaMetadata({title:"${name}",artist:"t",artwork:[{src:"${u("art")}",sizes:"64x64",type:"image/png"}]});a.play()</script>`; };
const handler = (server) => (req, res) => {
  const hop = /^\/to\/(web|tls|lan)(\/.*)$/.exec(req.url);
  if (req.url.includes("/img/")) hits.push({ server, final: !hop, name: req.url.split("/img/")[1], app: !req.headers.cookie });
  if (hop) { res.writeHead(302, { Location: `${hop[1] === "tls" ? "https" : "http"}://127.0.0.1:${port[hop[1]]}${hop[2]}`, "Cache-Control": "no-store" }); return res.end(); }
  if (req.url === "/tone.wav") { res.writeHead(200, { "Content-Type": "audio/wav", "Content-Length": wav.length }); return res.end(wav); }
  if (req.url.startsWith("/page/")) { res.writeHead(200, { "Content-Type": "text/html", "Set-Cookie": "from=page; Path=/" }); return res.end(page(req.url.slice(6))); }
  if (req.url.startsWith("/img/")) { res.writeHead(200, { "Content-Type": "image/png", "Cache-Control": "no-store" }); return res.end(image(req.url)); }
  res.writeHead(404); res.end();
};
const tls = { key: readFileSync(`${root}/k`), cert: readFileSync(`${root}/c`) };
const servers = { web: http.createServer(handler("web")), lan: http.createServer(handler("lan")), tls: https.createServer(tls, handler("tls")) };
for (const [name, server] of Object.entries(servers)) { await new Promise((r) => server.listen(0, "127.0.0.1", r)); port[name] = server.address().port; }
const dataDir = join(root, "d"); execFileSync("mkdir", ["-p", dataDir]); seedSession(dataDir);
const sessionPath = join(dataDir, "session.json"), session = JSON.parse(readFileSync(sessionPath, "utf8")), now = Date.now();
session.tabs = Object.keys(cases).map((name, i) => ({ createdAt: now - 1000 + i, customIcon: null, customTitle: null, engine: "chromium", favicon: `${cases[name]()}/img/${name}-saved.png`, id: `saved-${i}`, lastActiveAt: now - 1000 + i, muted: false, openerId: null, page: { kind: "idle" }, pin: null, pinnedUrl: null, profileId: "default", title: `saved ${name}`, url: `http://127.0.0.1:${port.web}/never/${name}`, windowId: "smoke-w1", zoom: 1 }));
session.windows[0].tabIds = session.tabs.map((tab) => tab.id);
session.tabs.push({ ...session.tabs[0], id: "front", favicon: null, title: "front", url: "about:blank" }); session.windows[0].tabIds.push("front"); session.windows[0].activeTabIds = { default: "front" };
writeFileSync(sessionPath, JSON.stringify(session));
const flags = [`--ip-address-space-overrides=127.0.0.1:${port.web}=public,127.0.0.1:${port.tls}=public`, "--ignore-certificate-errors", "--autoplay-policy=no-user-gesture-required", "--use-mock-keychain"];
const launch = { command: "/usr/bin/open", env: process.env };
const args = ["-g", "-n", "-W", "--stdout", `${out}.app.log`, "--stderr", `${out}.app.log`, "--env", "ARDIA_BACKGROUND=1", "--env", `ARDIA_DATA_DIR=${dataDir}`, app, "--args", ...flags];
const layout = { runtime: root };
const proc = spawn(launch.command, args, { cwd: layout.runtime, env: launch.env, detached: true, stdio: ["ignore", "pipe", "pipe"] });
let log = ""; proc.stdout.on("data", (c) => (log += c)); proc.stderr.on("data", (c) => (log += c));
let id = 0, client, failed, shown;
try {
  const until = Date.now() + 90_000;
  while (!client) { if (Date.now() > until || proc.exitCode !== null) throw new Error(`no socket, exit ${proc.exitCode}`); if (existsSync(join(dataDir, "ArdiaControl.sock"))) client = await tryConnectUnix(join(dataDir, "ArdiaControl.sock")).catch(() => null); await wait(200); }
  const call = (method, params = {}) => client.request(++id, method, params);
  while (!statusReady(await call("hello", { protocol: 4 }).then(() => call("status")).catch(() => null))) { if (Date.now() > until) throw new Error("not ready"); await wait(300); }
  for (const name of Object.keys(cases)) {
    const opened = await call("new_tab", { url: `http://127.0.0.1:${port.web}/page/${name}` });
    const tab = opened.tab?.id ?? opened.tab ?? opened.id;
    if (typeof tab !== "string") throw new Error(`new_tab answered ${JSON.stringify(opened).slice(0, 200)}`);
    await wait(2500);
    await call("new_tab", { url: "about:blank" });
    for (let i = 0; i < 10 && !hits.some((h) => h.name === `${name}-art.png` && h.app); i++) await wait(500);
    await wait(700);
    await call("close_tab", { tab });
    await wait(400);
  }
  await call("new_tab", { url: `http://127.0.0.1:${port.lan}/page/local` }); await wait(3000);
  await call("new_tab", { url: "about:blank" });
  await wait(12_000);
  try {
    const id = execFileSync("swift", [resolve(smoke, "image-fetch-capture.swift")], { encoding: "utf8", timeout: 60_000 }).trim();
    execFileSync("screencapture", ["-x", "-o", "-l", id, `${out}.png`], { timeout: 20_000 });
    execFileSync("sips", ["-s", "format", "bmp", `${out}.png`, "--out", join(root, "w.bmp")], { stdio: "ignore", timeout: 20_000 });
    const bmp = readFileSync(join(root, "w.bmp")), start = bmp.readUInt32LE(10), width = bmp.readInt32LE(18), height = Math.abs(bmp.readInt32LE(22)), bytes = bmp.readUInt16LE(28) / 8, stride = Math.ceil((width * bytes) / 4) * 4;
    const pixels = ([r, g, b]) => { let n = 0; for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) { const i = start + y * stride + x * bytes; n += Math.abs(bmp[i + 2] - r) < 60 && Math.abs(bmp[i + 1] - g) < 45 && Math.abs(bmp[i] - b) < 60; } return n; };
    shown = { localPageIcon: pixels(LOCAL), savedPrivateIcon: pixels(SAVED_PRIVATE), savedPublicIcon: pixels(SAVED_PUBLIC) };
  } catch (error) { console.log("window capture failed:", String(error).slice(0, 400)); }
} catch (error) { failed = String(error); }
await client?.request(++id, "quit", {}).catch(() => {});
for (let i = 0; i < 40 && proc.exitCode === null; i++) await wait(250);
const count = (test) => hits.filter(test).length;
const bad = { public: null, publicHttps: null, privateDirect: "lan", privateRedirect: "lan", downgradeFirst: "web", downgradeLater: "web" };
const rows = Object.keys(cases).flatMap((name) => ["icon", "art", "saved"].map((kind) => ({ case: `${name}-${kind}`, end: bad[name] ?? "loads", appAsked: count((h) => h.name === `${name}-${kind}.png` && h.app), appReachedEnd: count((h) => h.name === `${name}-${kind}.png` && h.app && h.final), pageReachedEnd: count((h) => h.name === `${name}-${kind}.png` && !h.app && h.final) })));
const local = { app: count((h) => h.name === "local-icon.png" && h.app), page: count((h) => h.name === "local-icon.png" && !h.app) };
const result = { label, failed, shown, local, rows, lanRequests: count((h) => h.server === "lan") };
writeFileSync(out, JSON.stringify({ ...result, hits }, null, 1)); writeFileSync(`${out}.log`, log);
console.log(label, failed ?? "ran", "requests at the private server:", result.lanRequests); console.table(rows); console.log("pixels on screen", JSON.stringify(shown), "local page icon requests", JSON.stringify(local));
Object.values(servers).forEach((s) => { s.closeAllConnections(); s.close(); }); if (proc.exitCode !== null) rmSync(root, { recursive: true, force: true }); else { console.log("still running"); proc.unref(); }
const { problems } = await import("./image-fetch-judge.mjs");
const found = problems(result, label === "after");
console.log(found.length ? `FAIL ${label}: ${found.join("; ")}` : `PASS ${label}`);
if (found.length) process.exitCode = 1;
