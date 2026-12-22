import http from "node:http"; import net from "node:net"; import { spawn, spawnSync } from "node:child_process"; import { readdirSync, mkdirSync, rmSync, readFileSync, writeFileSync, existsSync, openSync, chmodSync } from "node:fs";
import { seedSession, startSway, clientEnv } from "./smoke-gpui.mjs";
const [app, side, mode, outRoot] = process.argv.slice(2), root = process.env.LAB_ROOT, out = `${outRoot}/${mode}-${side}`, win = mode === "windows";
mkdirSync(out, { recursive: true }); mkdirSync(root + "/data", { recursive: true, mode: 0o700 }); if (!win) chmodSync(root + "/data", 0o700);
const sleep = (m) => new Promise((d) => setTimeout(d, m)), port = 9351;
const ICLOUD = "chrome-extension://pejdijmoenmkgeppbflobdenhhabjlaj/completion_list.html?isDark=true";
const PAGE = `<!doctype html><title>popover</title><style>body{margin:0;font:20px sans-serif;background:#fff7e0;height:5000px}h1{margin:0;padding:20px;background:#ffd166}
@keyframes slide{from{opacity:0;transform:translateY(60px)}to{opacity:1;transform:none}}
[popover]{border:0;border-radius:10px;padding:24px;background:#118ab2;color:#fff;animation:slide 1s linear;transition:opacity 1s linear}</style><h1>Animated popovers</h1>
<div id=plain popover=manual>Site popover, manual</div><div id=framed popover=manual></div><div id=auto popover=auto>Site popover, auto</div><div id=icloud popover=manual></div>
<script>const put=(id,src)=>{const f=document.createElement("iframe");f.src=src;document.getElementById(id).attachShadow({mode:"open"}).append(f)};put("framed","/inner");put("icloud",${JSON.stringify(ICLOUD)});
window.probe=async(id)=>{const e=document.getElementById(id),ends=[];e.addEventListener("animationend",()=>ends.push("end"));e.showPopover();await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)));await new Promise(r=>setTimeout(r,400));
const c=getComputedStyle(e),mid={open:e.matches(":popover-open"),inline:e.getAttribute("style"),animation:c.animationName+" "+c.animationDuration,transition:c.transitionProperty+" "+c.transitionDuration,running:e.getAnimations().filter(a=>a.playState==="running").length,opacityMid:+(+c.opacity).toFixed(2)};
await new Promise(r=>setTimeout(r,1000));const done={ended:ends.length,opacityEnd:+getComputedStyle(e).opacity};e.hidePopover();return JSON.stringify({...mid,...done})}</script>`;
const srv = http.createServer((q, r) => { r.writeHead(200, { "Content-Type": "text/html" }); r.end(q.url.startsWith("/popover") ? PAGE : `<!doctype html><title>x</title><p>${q.url}`); }); await new Promise((d) => srv.listen(0, "127.0.0.1", d)); const base = `http://127.0.0.1:${srv.address().port}`;
const data = `${root}/data/pop-${mode}-${side}`; rmSync(data, { recursive: true, force: true }); mkdirSync(data, { mode: 0o700 }); seedSession(data);
const f = data + "/session.json", s = JSON.parse(readFileSync(f)); Object.assign(s.settings, { hideToolbarWhileScrolling: true, showSelectionSearch: false, blockAutoplayEverywhere: false }); if (win) s.windows[0].frame = [0, 0, 1010, 700]; writeFileSync(f, JSON.stringify(s));
const log = openSync(out + "/ardia.log", "a"), kids = []; let sway = null, conn = null;
if (win) {
  kids.push(spawn(app + "/Ardia.exe", ["--no-onboarding"], { cwd: app, env: { ...process.env, ARDIA_DATA_DIR: data, ARDIA_REMOTE_DEBUGGING_PORT: String(port), RUST_LOG: "info,ardia_app=debug" }, stdio: ["ignore", log, log] }));
  for (let i = 0; i < 300 && !conn; i++) { await sleep(200); try { const slot = readFileSync(data + "/ardia.pipes", "utf8").split(/\r?\n/).map((l) => l.trim()).find((l) => l.length === 32); const p = slot && readdirSync("\\\\.\\pipe\\").find((x) => x.includes("ardia-control-") && x.endsWith("-" + slot)); if (p) conn = "\\\\.\\pipe\\" + p; } catch {} }
} else {
  let env = { ...process.env, DISPLAY: ":77", XDG_SESSION_TYPE: "x11" }; const args = ["--no-onboarding", `--remote-debugging-port=${port}`];
  if (mode === "wayland") { sway = await startSway(`${root}/sway-pop-${side}`, { output: { width: 1280, height: 860 } }); env = { ...clientEnv(sway), XDG_SESSION_TYPE: "wayland" }; } else { kids.push(spawn("Xvfb", [":77", "-screen", "0", "1280x860x24"], { stdio: "ignore", detached: true })); await sleep(1200); args.push("--ozone-platform=x11"); }
  kids.push(spawn(app + "/bin/ardia", args, { env: { ...env, ARDIA_DATA_DIR: data, ARDIA_TEST_INPUT: "1", RUST_LOG: "info,ardia_app=debug" }, stdio: ["ignore", log, log], detached: true }));
  for (let i = 0; i < 300 && !conn; i++) { await sleep(200); if (existsSync(data + "/ArdiaControl.sock")) conn = data + "/ArdiaControl.sock"; }
}
if (!conn) throw new Error("Ardia never opened its control channel");
const c = net.createConnection(conn); c.on("error", (e) => console.log("control", e.message)); let buf = "", id = 0; const wait = new Map(); c.setEncoding("utf8");
c.on("data", (d) => { buf += d; let n; while ((n = buf.indexOf("\n")) >= 0) { try { const m = JSON.parse(buf.slice(0, n)); wait.get(m.id)?.(m); } catch {} buf = buf.slice(n + 1); } });
const call = (method, params = {}) => new Promise((d) => { wait.set(++id, d); c.write(JSON.stringify({ id, method, params }) + "\n"); setTimeout(() => d({ timeout: method }), 10000); });
const hello = await call("hello", { protocol: 4, client: "popover" }); if (!hello.result) throw new Error("no hello: " + JSON.stringify(hello)); await sleep(2500);
await call("new_tab", { url: base + "/start" }); let t = null; for (let i = 0; i < 60 && !t; i++) { await sleep(250); try { t = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((x) => x.type === "page" && x.url.startsWith(base + "/start")); } catch {} } if (!t) throw new Error("DevTools never listed the page");
const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise((d, no) => { ws.onopen = d; ws.onerror = no; }); let seq = 0; const pending = new Map(), errors = [], worlds = []; let loaded = 0;
ws.onmessage = (m) => { const e = JSON.parse(m.data); if (e.id) return pending.get(e.id)?.(e.result ?? { error: e.error }); if (e.method === "Runtime.exceptionThrown") { const x = e.params.exceptionDetails; errors.push({ text: x.exception?.description ?? x.text, url: x.url ?? "", line: x.lineNumber }); } if (e.method === "Runtime.executionContextCreated") worlds.push(e.params.context.name || e.params.context.auxData?.type); if (e.method === "Page.loadEventFired") loaded++; };
const cdp = (method, params = {}) => new Promise((d) => { pending.set(++seq, d); ws.send(JSON.stringify({ id: seq, method, params })); setTimeout(() => d({ timeout: method }), 15000); });
const js = async (expression) => { const r = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, userGesture: true }); return r.result?.value ?? r; };
await cdp("Page.enable"); await cdp("Runtime.enable"); worlds.length = 0; await cdp("Page.navigate", { url: base + "/popover" }); for (let i = 0; i < 100 && !loaded; i++) await sleep(100); await sleep(1500);
const R = { mode, side, worlds: [...worlds], popovers: {} };
for (const name of ["plain", "framed", "auto", "icloud"]) { const p = js(`probe("${name}")`); if (name === "plain" || name === "icloud") { await sleep(450); const shot = await cdp("Page.captureScreenshot"); if (shot.data) writeFileSync(`${out}/${name}.png`, Buffer.from(shot.data, "base64")); } R.popovers[name] = JSON.parse(await p); }
R.errorsFromPage = [...errors]; R.heightBefore = await js("innerHeight"); await cdp("Input.synthesizeScrollGesture", { x: 500, y: 400, yDistance: -1500, speed: 3000, gestureSourceType: "mouse" }); await sleep(1500); R.heightScrolled = await js("innerHeight");
await js("void setTimeout(()=>{throw new Error('detector works')})"); await sleep(500); R.detector = errors.some((e) => e.text.includes("detector works"));
const ordinary = ["plain", "framed", "auto"].map((n) => R.popovers[n]).every((p) => p.open && p.inline === null && p.animation === "slide 1s" && p.transition === "opacity 1s" && p.running >= 1 && p.opacityMid > 0.05 && p.opacityMid < 0.95 && p.ended === 1 && p.opacityEnd === 1);
const ic = R.popovers.icloud, guarded = ic.open && /transition:[^;]*none[^;]*!important/.test(ic.inline ?? "") && /animation:[^;]*none[^;]*!important/.test(ic.inline ?? "") && ic.running === 0;
R.checks = { ordinaryPopoversUntouched: ordinary, noScriptErrors: R.errorsFromPage.length === 0 && R.detector, toolbarShrinks: R.heightScrolled > R.heightBefore, icloudGuardRan: !!guarded };
R.pass = side === "on" ? Object.values(R.checks).every(Boolean) : ordinary && R.checks.noScriptErrors && !guarded && !R.checks.toolbarShrinks;
console.log(JSON.stringify(R, null, 1)); writeFileSync(out + "/result.json", JSON.stringify(R, null, 1));
await Promise.race([call("quit"), sleep(3000)]); await sleep(1000); for (const k of kids) try { win ? spawnSync("taskkill", ["/F", "/T", "/PID", String(k.pid)]) : process.kill(-k.pid, "SIGKILL"); } catch {} if (sway) await sway.stop(); process.exit(R.pass ? 0 : 1);
