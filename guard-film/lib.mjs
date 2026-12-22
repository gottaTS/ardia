import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, statSync, writeFileSync } from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { createInterface } from "node:readline";
import { setTimeout as sleep } from "node:timers/promises";

const [side, appArg, outArg] = process.argv.slice(2);
const app = path.resolve(appArg);
const out = path.resolve(outArg);
mkdirSync(out, { recursive: true });
const dataRoot = mkdtempSync(path.join(realpathSync.native(os.tmpdir()), `guard-${side}-`));
const records = [];
const say = (kind, value) => console.log(`${kind} ${JSON.stringify(value)}`);

let hits = [];
const server = http.createServer((request, response) => {
  if (request.url.startsWith("/page")) hits.push(request.url);
  response.setHeader("content-type", "text/html; charset=utf-8");
  response.end(`<!doctype html><title>Loaded ${request.url}</title><body style="font:48px sans-serif;background:#cde">Loaded ${request.url}</body>`);
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));
const origin = `http://127.0.0.1:${server.address().port}`;

export const helper = spawn("powershell.exe", ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", path.join(import.meta.dirname, "desk.ps1")], { stdio: ["pipe", "pipe", "inherit"] });
const waiting = [];
createInterface({ input: helper.stdout }).on("line", (line) => waiting.shift()?.(JSON.parse(line)));
const nextReply = () => new Promise((done) => waiting.push(done));
await Promise.race([nextReply(), sleep(60_000).then(() => { throw new Error("the desktop helper didn't start"); })]);
const desk = (command) => {
  const reply = nextReply();
  helper.stdin.write(`${command}\n`);
  return Promise.race([reply, sleep(15_000).then(() => ({ problem: "the helper didn't answer", windows: [] }))]);
};

function seed(name, frame = [40, 40, 940, 660]) {
  const dir = path.join(dataRoot, name);
  mkdirSync(dir, { recursive: true });
  const now = Date.now();
  const tab = (n, profileId, pin = null) => ({
    id: `tab-proof-${n}`, windowId: "w-proof-1", profileId, url: `${origin}/page-${n}`, title: `Saved tab ${n}`, customTitle: null, customIcon: null, favicon: null,
    createdAt: now - 3_600_000, lastActiveAt: now - n * 60_000, muted: false, openerId: null, page: { kind: "idle" }, pin, pinnedUrl: pin ? `${origin}/page-${n}` : null, zoom: 1,
  });
  const tabs = [tab(1, "default", { as: "row" }), ...[2, 3, 4, 5, 6, 7, 8, 9].map((n) => tab(n, "default")), ...[10, 11, 12].map((n) => tab(n, "p-proof-work"))];
  const profile = (id, title, color) => ({ id, name: title, color, icon: null, createdAt: 1 });
  writeFileSync(path.join(dir, "session.json"), JSON.stringify({
    version: 12,
    profiles: { default: profile("default", "Personal", "#007AFF"), "p-proof-work": profile("p-proof-work", "Work", "#FF9500") },
    profileOrder: ["default", "p-proof-work"],
    windows: [{ id: "w-proof-1", kind: "main", profileId: "default", frame, createdAt: 1, tabIds: tabs.map((t) => t.id), activeTabIds: { default: "tab-proof-4", "p-proof-work": "tab-proof-10" } }],
    windowOrder: ["w-proof-1"], focusedWindowId: "w-proof-1", lastProfileId: "default", tabs,
    groups: [{ id: "g-proof-1", name: "Saved folder", windowId: "w-proof-1", profileId: "default", tabIds: ["tab-proof-2", "tab-proof-3"], pinned: true, collapsed: false, color: null, icon: null, createdAt: 1 }],
    splits: [], closedTabs: [], closedWindows: [], closedGroups: [], cleanedTabs: [],
    settings: { defaultProfileId: "default", onboardingCompleted: true, cliControl: true, restoreSession: true, restoreTabsUnloaded: false, autoHideTabs: false, warnBeforeQuitting: false, warnBeforeClosingWindow: false, warnBeforeClosingLastTab: false },
  }));
  return dir;
}

const text = (file) => { try { return readFileSync(file, "utf8").trim(); } catch { return null; } };
const parsed = (file) => { try { return JSON.parse(readFileSync(file, "utf8")); } catch { return null; } };
const rows = (value) => (Array.isArray(value) ? value : Object.values(value ?? {}));

function counted(session) {
  if (!session) return null;
  const tabs = rows(session.tabs);
  return {
    savedTabs: tabs.filter((t) => t.url.startsWith(origin)).length, otherTabs: tabs.filter((t) => !t.url.startsWith(origin)).length,
    pinned: tabs.filter((t) => t.pin).length, folders: rows(session.groups).filter((g) => g.pinned).map((g) => `${g.name}:${g.tabIds.length}`),
    spaces: rows(session.profiles).map((p) => p.name), restoreTabsUnloaded: session.settings?.restoreTabsUnloaded ?? null,
  };
}

function tree(dir, below = "") {
  if (!existsSync(dir)) return [];
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => entry.isDirectory()
    ? [`${below}${entry.name}/`, ...tree(path.join(dir, entry.name), `${below}${entry.name}/`)]
    : [`${below}${entry.name} (${statSync(path.join(dir, entry.name)).size})`]);
}

const files = (dir) => ({
  "launch-starts.txt": text(path.join(dir, "launch-starts.txt")), "launch-guard.json": text(path.join(dir, "launch-guard.json")), "launch-rescue.json": text(path.join(dir, "launch-rescue.json")),
  recovery: tree(path.join(dir, "Recovery")), "session.json": counted(parsed(path.join(dir, "session.json"))),
});

function ask(pipe, requests, limit = 6_000) {
  return new Promise((resolve) => {
    const socket = net.connect(pipe);
    const replies = [];
    let received = "";
    const finish = (problem) => { clearTimeout(timer); socket.destroy(); resolve({ replies, problem }); };
    const timer = setTimeout(() => finish(`no answer in ${limit} ms`), limit);
    const send = () => socket.write(`${JSON.stringify(requests[replies.length])}\n`);
    socket.on("connect", send);
    socket.on("error", (error) => finish(error.message));
    socket.on("data", (chunk) => {
      received += chunk;
      let end;
      while ((end = received.indexOf("\n")) >= 0) {
        replies.push(JSON.parse(received.slice(0, end)));
        received = received.slice(end + 1);
        if (replies.length === requests.length) return finish(null);
        send();
      }
    });
  });
}

function summarized(workspace) {
  if (!workspace?.windows) return null;
  const spaces = workspace.windows.flatMap((w) => w.spaces ?? []);
  const leaves = (nodes) => nodes.flatMap((n) => (n.items ? leaves(n.items) : [n]));
  const all = (s) => leaves([...s.topApps, ...s.pinned, ...s.tabs]);
  return {
    windows: workspace.windows.length, tabs: spaces.flatMap(all).length, spaces: spaces.map((s) => `${s.profileName}:${all(s).length}`),
    pinned: spaces.flatMap((s) => s.pinned.filter((n) => !n.items)).length, folders: spaces.flatMap((s) => s.pinned.filter((n) => n.items)).map((n) => `${n.name}:${n.items.length}`),
  };
}

const running = () => execFileSync("tasklist.exe", ["/fi", "imagename eq Ardia.exe", "/nh"], { encoding: "utf8" }).includes("Ardia.exe");

async function start(label, dir, plan) {
  hits = [];
  const errors = [];
  const began = performance.now();
  const at = () => Math.round(performance.now() - began);
  const child = spawn(path.join(app, "Ardia.exe"), ["--no-onboarding"], { cwd: app, env: { ...process.env, ARDIA_DATA_DIR: dir, RUST_LOG: "info" }, stdio: ["ignore", "ignore", "pipe"] });
  let exit = null;
  child.on("error", (problem) => (exit = problem.message));
  child.on("exit", (code) => (exit ??= `exit ${code}`));
  child.stderr.on("data", (chunk) => errors.push(chunk));
  const log = () => Buffer.concat(errors).toString("utf8");
  const lines = () => log().split(/\r?\n/).filter((line) => /session from|last starts didn't finish|launch guard|bring back the session/.test(line)).map((line) => line.slice(0, 420));
  const run = {
    side, label, at, lines, dir, observations: [],
    source: () => log().match(/session from (\w+)/)?.[1] ?? null,
    alive: () => exit === null,
    async until(ms) { while (at() < ms && exit === null) await sleep(50); },
    async look(name, shot = false) {
      const seen = await desk(shot ? `shot ${path.join(out, `${side}-${label}-${name}.png`)}` : "list");
      const pipe = log().match(/control pipe at (\\\\\.\\pipe\\ardia-control-[\w-]+)/)?.[1];
      const asked = pipe ? await ask(pipe, [{ id: 1, method: "hello", params: { protocol: 4 } }, { id: 2, method: "workspace", params: {} }, { id: 3, method: "tabs.list", params: {} }]) : { replies: [], problem: "no control pipe logged" };
      const [, workspace, list] = asked.replies;
      const observed = {
        name, atMs: at(), notice: seen.windows?.filter((w) => w.class === "#32770").map((w) => w.text) ?? [], windows: seen.windows?.filter((w) => w.class !== "#32770").map((w) => `${w.class} ${w.width}x${w.height}`) ?? [], helper: seen.problem,
        reported: summarized(workspace?.result), control: asked.problem ?? workspace?.error?.message ?? "ok", pageStates: Array.isArray(list?.result) ? list.result.reduce((sum, t) => { const key = `${t.url ? "saved" : "blank"}:${t.page ?? t.state ?? "?"}`; return { ...sum, [key]: (sum[key] ?? 0) + 1 }; }, {}) : null,
        sampleRow: Array.isArray(list?.result) ? Object.keys(list.result[0] ?? {}).join(",") : null, pagesLoaded: [...hits], files: files(dir),
      };
      run.observations.push(observed);
      say("SEEN", { side, label, ...observed });
      return observed;
    },
    async quit() {
      const pipe = log().match(/control pipe at (\\\\\.\\pipe\\ardia-control-[\w-]+)/)?.[1];
      if (pipe) await ask(pipe, [{ id: 1, method: "hello", params: { protocol: 4 } }, { id: 2, method: "quit", params: {} }]);
      const limit = at() + 25_000;
      while (exit === null && at() < limit) await sleep(100);
      return exit !== null;
    },
  };
  const limit = 60_000;
  let windowAt = null;
  while (exit === null && at() < limit && windowAt === null) {
    if ((await desk("list")).windows?.some((w) => w.class !== "#32770" && w.width > 300 && w.height > 200)) windowAt = at();
    else await sleep(150);
  }
  let ended;
  try {
    ended = await plan(run, windowAt);
  } catch (problem) {
    ended = `problem: ${problem.message}`;
  }
  if (exit === null) {
    for (const target of [["/pid", String(child.pid), "/t"], ["/im", "Ardia.exe"]]) {
      try { execFileSync("taskkill.exe", [...target, "/f"], { stdio: "ignore" }); } catch {}
    }
  }
  const endedAt = at();
  for (let tries = 0; tries < 60 && running(); tries++) await sleep(250);
  const record = { side, label, windowAt, ended, endedAt, exit, source: run.source(), lines: lines(), pagesLoaded: [...hits], after: files(dir) };
  records.push({ ...record, observations: run.observations });
  writeFileSync(path.join(out, `${side}-${label}.stderr.log`), log());
  writeFileSync(path.join(out, `${side}.json`), JSON.stringify(records, null, 1));
  say("START", record);
  await sleep(800);
  return record;
}

const stopEarly = async (run, windowAt) => {
  await run.until(Math.max(5_000, (windowAt ?? 0) + 700));
  await run.look("before-stop");
  return "force-stopped early";
};


const finish = (code) => { helper.kill(); server.close(); process.exit(code); };
const mainWindow = (seen) => seen.windows?.find((w) => w.class !== "#32770" && w.width > 300 && w.height > 200);
export { app, ask, dataRoot, desk, files, finish, mainWindow, out, records, say, seed, side, start, stopEarly };
