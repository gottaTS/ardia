import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, existsSync, rmSync, writeFileSync, cpSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { CONTROL_PROTOCOL, displayLaunch, seedSession, tryConnectUnix, unpackPackage } from "../scripts/linux/smoke-gpui.mjs";
const [pkg, out, launches] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const layout = unpackPackage(pkg, mkdtempSync(join(tmpdir(), "probe-")));
const shim = join(out, "shim.so");
console.log(spawnSync("cc", ["-shared", "-fPIC", "-O2", "-o", shim, "probe/shim.c", "-ldl"], { encoding: "utf8" }).stderr);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
async function launch(name, dataDir, mode) {
  rmSync(join(dataDir, "ArdiaControl.sock"), { force: true });
  const env = { ...process.env, ARDIA_BACKGROUND: "1", ARDIA_DATA_DIR: dataDir, RUST_LOG: "info" };
  const wrap = mode === "strace" ? ["strace", "-o", join(out, `${name}.strace`), "-ttt", "-yy", "-s", "4096", "-e", "trace=fsync,fdatasync,sync_file_range,syncfs,msync,open,openat,openat2,futex,clone,clone3,sendmsg,sendto,writev,connect,execve,exit_group,unlink,rename,renameat,renameat2", layout.launcher] : mode === "shim" ? ["env", `LD_PRELOAD=${shim}`, layout.launcher] : [layout.launcher];
  const { command, args } = displayLaunch({}, wrap[0], env);
  const at = args.indexOf(wrap[0]);
  args.splice(at + 1, 0, ...wrap.slice(1));
  const started = Date.now();
  const proc = spawn(command, args, { cwd: layout.runtime, env, detached: true, stdio: ["ignore", "pipe", "pipe"] });
  let log = ""; let exit = null;
  proc.stdout.on("data", (c) => (log += c)); proc.stderr.on("data", (c) => (log += c));
  proc.on("exit", (code, signal) => (exit = { code, signal }));
  let client = null; let window = 0; let id = 1;
  while (!exit && Date.now() - started < 60000) {
    try {
      client ??= await tryConnectUnix(join(dataDir, "ArdiaControl.sock"));
      if (id === 1) await client.request(id++, "hello", { protocol: CONTROL_PROTOCOL });
      const status = await client.request(id++, "status", {});
      if (status.started && status.windows >= 1) { window = Date.now() - started; break; }
    } catch { }
    await wait(50);
  }
  await wait(1000);
  const quitAt = Date.now();
  if (client) await client.request(id++, "quit", {}).catch(() => {});
  while (!exit && Date.now() - quitAt < 30000) await wait(20);
  if (!exit) process.kill(-proc.pid, "SIGKILL");
  writeFileSync(join(out, `${name}.log`), log);
  console.log(JSON.stringify({ name, mode, window, quit: Date.now() - quitAt, exit }));
}
const dataDir = mkdtempSync(join(tmpdir(), "probe-data-"));
seedSession(dataDir);
await launch("first", dataDir, "strace");
for (let i = 0; i < Number(launches); i++) {
  for (const mode of ["strace", "shim", "plain"]) {
    seedSession(dataDir);
    await launch(`${mode}-${i}`, dataDir, mode);
  }
}
