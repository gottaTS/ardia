import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const [exe, side, outArg] = process.argv.slice(2);
const out = resolve(outArg);
const windows = process.platform === "win32";
const here = fileURLToPath(new URL(".", import.meta.url));
mkdirSync(out, { recursive: true });
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const lines = [];
const say = (text) => {
  lines.push(text);
  console.log(`[${side}] ${text}`);
  writeFileSync(join(out, "steps.txt"), lines.join("\n") + "\n");
};

const COLOURS = { a1: "#c0392b", a2: "#d35400", a3: "#b7950b", b1: "#1e8449", b2: "#2471a3", b3: "#7d3c98" };
let hits = [];
const captions = [];
let filmStart = 0;
const label = side === "before" ? "BEFORE (nightly 5)" : `AFTER (this PR, ${(process.env.AFTER_SHA ?? "").slice(0, 10)})`;
const caption = (text) => captions.push({ at: Math.max(0, (Date.now() - filmStart) / 1000), text: `${label}: ${text}` });
const loaded = () => [...new Set(hits)].map((id) => id.toUpperCase()).join(", ") || "none";
const many = (n) => `${n} window${n === 1 ? "" : "s"}`;
function burnCaptions(name) {
  const font = windows ? "C:/Windows/Fonts/arial.ttf" : "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf";
  copyFileSync(font, join(out, "font.ttf"));
  const draw = captions.map(({ at, text }, index) => {
    writeFileSync(join(out, `c${index}.txt`), text);
    const until = captions[index + 1]?.at ?? 9999;
    return `drawtext=fontfile=font.ttf:textfile=c${index}.txt:fontcolor=white:fontsize=${windows ? 19 : 24}:x=14:y=h-34:enable='between(t,${at.toFixed(2)},${(until - 0.01).toFixed(2)})'`;
  });
  const done = spawnSync("ffmpeg", ["-v", "error", "-y", "-i", `${name}.mp4`, "-vf", ["pad=iw:ih+48:0:0:color=0x1b1b1b", ...draw].join(","), "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p", "-r", "30", `${name}-captioned.mp4`], { cwd: out, encoding: "utf8", timeout: 240_000 });
  if (done.status !== 0) say(`captions failed: ${done.error?.message ?? done.stderr.slice(-300)}`);
}
const server = createServer((request, response) => {
  const id = request.url.slice(1);
  if (!COLOURS[id]) return response.writeHead(404).end();
  hits.push(id);
  response.writeHead(200, { "content-type": "text/html", "cache-control": "no-store" });
  response.end(`<!doctype html><title>Saved ${id.toUpperCase()}</title><body style="margin:0;background:${COLOURS[id]};color:#fff;font:700 120px sans-serif;display:grid;place-items:center;height:100vh">Saved ${id.toUpperCase()}`);
});
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
const base = `http://127.0.0.1:${server.address().port}/`;

const PINS = { a1: "tile", a2: "row" };
const tab = (id, windowId) => ({
  id, windowId, profileId: "default", url: base + id, title: `Saved ${id.toUpperCase()}`, favicon: null, muted: false, zoom: 1,
  customTitle: null, customIcon: null, openerId: null, createdAt: 1, lastActiveAt: Date.now(),
  pinnedUrl: PINS[id] ? base + id : null, ...(PINS[id] ? { pin: { as: PINS[id] } } : {}),
});
const win = (id, frame, tabIds, active) => ({
  id, profileId: "default", incognito: false, sidebarOpen: true, frame, createdAt: 1, tabIds, activeTabIds: { default: active },
});
const seed = {
  version: 2,
  profiles: { default: { id: "default", name: "Personal", color: "#007AFF", icon: null, createdAt: 1 } },
  profileOrder: ["default"],
  windows: [win("w-a", [20, 40, 760, 560], ["a1", "a2", "a3"], "a3"), win("w-b", [220, 140, 760, 560], ["b1", "b2", "b3"], "b1")],
  windowOrder: ["w-a", "w-b"],
  focusedWindowId: "w-b",
  tabs: [...["a1", "a2", "a3"].map((id) => tab(id, "w-a")), ...["b1", "b2", "b3"].map((id) => tab(id, "w-b"))],
  groups: [], splits: [], closedTabs: [], closedWindows: [], closedGroups: [], cleanedTabs: [],
  settings: {
    defaultProfileId: "default", onboardingCompleted: true, cliControl: true, restoreSession: true,
    warnBeforeQuitting: false, warnBeforeClosingWindow: false, warnBeforeClosingLastTab: false,
  },
};

function newData() {
  const dir = mkdtempSync(join(windows ? tmpdir() : "/tmp", "af-"));
  writeFileSync(join(dir, "session.json"), JSON.stringify(seed, null, 2));
  writeFileSync(join(dir, "onboarding.json"), JSON.stringify({ version: 1, completedAt: 1 }));
  writeFileSync(join(dir, "telemetry.json"), JSON.stringify({ sharing: false, installId: null, decidedAt: 1, askDoneAt: 1 }));
  return dir;
}

function saved(dir) {
  const session = JSON.parse(readFileSync(join(dir, "session.json"), "utf8"));
  const windowsIn = Array.isArray(session.windows) ? session.windows : Object.values(session.windows);
  const order = session.windowOrder ?? windowsIn.map((w) => w.id);
  return order.map((id) => {
    const w = windowsIn.find((one) => one.id === id);
    const tabs = Array.isArray(session.tabs) ? session.tabs : Object.values(session.tabs);
    const label = (tabId) => {
      const t = tabs.find((one) => one.id === tabId);
      const page = t?.url.split("/").pop() || "new-tab";
      return t?.pin ? `${page}(pinned ${t.pin.as})` : page;
    };
    return `${id}[${(w?.tabIds ?? []).map(label).join(" ")}]`;
  }).join(" ");
}

const run = (command, args, timeout = 20_000) => {
  const result = spawnSync(command, args, { encoding: "utf8", timeout });
  if (result.error) throw result.error;
  return result.stdout ?? "";
};
const helper = (...args) => run("pwsh", ["-NoProfile", "-File", join(here, "desktop.ps1"), ...args], 40_000);

function shown() {
  if (windows) return helper("list").split(/\r?\n/).filter(Boolean).map((line) => {
    const [id, title] = line.split("\t");
    return { id, title };
  });
  return run("wmctrl", ["-l"]).split("\n").filter(Boolean).map((line) => {
    const [id, , , ...title] = line.split(/\s+/);
    return { id, title: title.join(" ") };
  });
}
const names = () => {
  const list = shown();
  return `${list.length} window${list.length === 1 ? "" : "s"}: ${list.map((w) => w.title || "(untitled)").join(" | ")}`;
};
function press(keys) {
  if (windows) helper("keys", { "ctrl+n": "17,78", "ctrl+shift+q": "17,16,81", "ctrl+shift+w": "17,16,87" }[keys]);
  else run("xdotool", ["key", "--clearmodifiers", keys]);
}
async function tile() {
  await wait(1500);
  const list = shown();
  if (list.length > 1) {
    const [columns, rows] = [2, Math.ceil(list.length / 2)];
    const [width, height] = windows ? [1024, 720] : [1600, 900];
    const [w, h] = [Math.floor(width / columns) - 8, Math.floor(height / rows) - 34];
    list.forEach(({ id }, at) => {
      const [x, y] = [(at % columns) * (w + 8), Math.floor(at / columns) * (h + 34)];
      if (windows) helper("place", [id, ...[[0, 0], [512, 0], [256, 320], [0, 320]][at % 4], 508, 400].join(","));
      else run("wmctrl", ["-ir", id, "-e", `0,${x},${y},${w},${h}`]);
    });
  }
  await wait(3500);
}
function front() {
  const [first] = shown();
  if (windows) say(`(focus: ${helper("front", first.id).trim()})`);
  else run("wmctrl", ["-ia", first.id]);
}
function shot(name) {
  if (windows) helper("shot", join(out, `${name}.png`));
  else run("ffmpeg", ["-v", "error", "-y", "-f", "x11grab", "-video_size", "1600x900", "-i", process.env.DISPLAY, "-frames:v", "1", join(out, `${name}.png`)]);
}

function record(name) {
  const input = windows ? ["-f", "gdigrab", "-framerate", "30", "-i", "desktop"] : ["-f", "x11grab", "-framerate", "30", "-video_size", "1600x900", "-i", process.env.DISPLAY];
  const child = spawn("ffmpeg", ["-hide_banner", "-loglevel", "warning", "-y", ...input, "-c:v", "libx264", "-preset", "ultrafast", "-crf", "16", "-pix_fmt", "yuv420p", join(out, `${name}.mp4`)], { stdio: ["pipe", "ignore", "inherit"] });
  return async () => {
    const gone = new Promise((done) => child.once("exit", done));
    child.stdin.write("q");
    child.stdin.end();
    await Promise.race([gone, wait(15_000)]);
    child.kill("SIGKILL");
  };
}

function launch(dir, label, ...switches) {
  hits = [];
  const env = { ...process.env, ARDIA_DATA_DIR: dir, RUST_LOG: "info", RUST_BACKTRACE: "1" };
  if (!windows) {
    const home = join(dir, "home");
    Object.assign(env, { HOME: home, XDG_CONFIG_HOME: join(home, ".config"), XDG_DATA_HOME: join(home, ".local/share"), XDG_CACHE_HOME: join(home, ".cache"), XDG_STATE_HOME: join(home, ".local/state"), XDG_SESSION_TYPE: "x11" });
    mkdirSync(home, { recursive: true, mode: 0o700 });
    delete env.WAYLAND_DISPLAY;
  }
  const flags = ["--no-onboarding", ...(windows ? [] : ["--ozone-platform=x11", "--password-store=basic", "--no-sandbox"]), ...switches];
  const child = spawn(exe, flags, { env, stdio: ["ignore", "pipe", "pipe"] });
  let log = "";
  for (const stream of [child.stdout, child.stderr]) stream.on("data", (chunk) => { log += chunk; });
  child.once("exit", () => writeFileSync(join(out, `${label}.log`), log));
  child.ended = new Promise((done) => child.once("exit", (code, signal) => done(signal ?? code)));
  say(`${label}: started with ${switches.join(" ") || "no switch"}`);
  return child;
}

async function untilWindow(child) {
  const deadline = Date.now() + 90_000;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) throw new Error(`Ardia exited ${child.exitCode} before it showed a window`);
    if (shown().length) return;
    await wait(300);
  }
  shot("no-window");
  throw new Error("Ardia showed no window in 90 s");
}
const ended = async (child, ms = 20_000) => {
  const result = await Promise.race([child.ended, wait(ms).then(() => "still running")]);
  if (result === "still running") {
    if (windows) run("taskkill", ["/T", "/F", "/PID", String(child.pid)]);
    else child.kill("SIGKILL");
    await wait(2000);
  }
  return result === "still running" ? "STILL RUNNING after 20 s" : `ended with ${result}`;
};

let failure = null;
const stop = record(`film-${side}`);
filmStart = Date.now();
caption("a saved session of 2 windows, 6 tabs, 2 of them pinned");
try {
  if (windows) for (const title of ["System Properties", "Performance Options"]) helper("dismiss", title);
  await wait(1500);
  const first = newData();
  say(`saved session: ${saved(first)}`);
  let app = launch(first, "1-new-window", "--incognito");
  caption("starting Ardia with --incognito");
  await untilWindow(app);
  await wait(10_000);
  say(`after --incognito: ${names()}`);
  say(`saved pages loaded: ${hits.join(" ") || "none"}`);
  caption(`${many(shown().length)} open, saved pages loaded: ${loaded()}`);
  await tile();
  shot(`${side}-1-incognito`);
  front();
  await wait(800);
  caption("New Window (Ctrl+N)");
  press("ctrl+n");
  await wait(9000);
  say(`after New Window: ${names()}`);
  say(`saved pages loaded: ${hits.join(" ") || "none"}`);
  caption(`${many(shown().length)} open after New Window, saved pages loaded: ${loaded()}`);
  await tile();
  shot(`${side}-2-new-window`);
  await wait(2500);
  front();
  await wait(800);
  caption("Quit");
  press("ctrl+shift+q");
  say(`Quit: Ardia ${await ended(app)}; session: ${saved(first)}`);
  await wait(1500);

  if (side === "before") throw new Error("done: the before side only shows the launch");
  const second = newData();
  app = launch(second, "2-quit", "--incognito");
  caption("again with --incognito, then Quit without opening a regular window");
  await untilWindow(app);
  await wait(8000);
  say(`after --incognito: ${names()}`);
  shot(`${side}-3-before-quit`);
  front();
  await wait(800);
  press("ctrl+shift+q");
  say(`Quit from the private window: Ardia ${await ended(app)}; pages loaded: ${hits.join(" ") || "none"}; session: ${saved(second)}`);
  await wait(1500);

  app = launch(second, "3-close", "--incognito");
  caption("again with --incognito, then closing the private window, which ends Ardia");
  await untilWindow(app);
  await wait(8000);
  front();
  await wait(800);
  press("ctrl+shift+w");
  say(`Close the private window: Ardia ${await ended(app)}; pages loaded: ${hits.join(" ") || "none"}; session: ${saved(second)}`);
  await wait(1500);

  app = launch(second, "4-plain");
  caption("a normal launch after that");
  await untilWindow(app);
  await wait(9000);
  say(`next normal launch: ${names()}`);
  say(`saved pages loaded: ${hits.join(" ") || "none"}`);
  caption(`${many(shown().length)}: the whole session is still there`);
  await tile();
  shot(`${side}-4-next-launch`);
  await wait(2500);
  front();
  await wait(800);
  press("ctrl+shift+q");
  say(`Quit: Ardia ${await ended(app)}; session: ${saved(second)}`);
  cpSync(join(second, "session.json"), join(out, "session-after.json"));
} catch (error) {
  if (!error.message.startsWith("done:")) {
    failure = error;
    say(`stopped: ${error.stack}`);
    try { shot(`${side}-stopped`); } catch {}
  }
}
await stop();
burnCaptions(`film-${side}`);
server.closeAllConnections();
server.close();
process.exit(failure ? 1 : 0);
