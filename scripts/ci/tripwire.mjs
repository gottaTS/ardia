#!/usr/bin/env node
// Records every blocking call a program's main thread enters, without changing the program.
//
//   scripts/ci/tripwire.mjs build --out LIBRARY
//   scripts/ci/tripwire.mjs selftest
//   scripts/ci/tripwire.mjs run --out DIR [--program NAME] [--all-threads] -- <command> [args…]
//   scripts/ci/tripwire.mjs report --out DIR [--symbols DIR]… [--program NAME] [--top N] [--json FILE]
//
// build compiles tools/tripwire for this OS. selftest proves it sees one call of each kind, with its stack and in order.
// run preloads it into the command and every program it starts; --program keeps one executable's recordings.
// --all-threads is for libtest, which runs each test on a thread of its own.
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { Namer, RECORDER, namedWaits, readTripwire, recordings } from "../lib/tripwire.mjs";

const source = resolve(dirname(fileURLToPath(import.meta.url)), "../../tools/tripwire");

export class UsageError extends Error {}

const systems = {
  linux: { file: "linux.c", flags: ["-shared", "-Wno-nonnull-compare", "-static-libgcc"], libraries: ["-ldl"], preload: "LD_PRELOAD" },
  darwin: { file: "macos.c", flags: ["-dynamiclib"], libraries: [], preload: "DYLD_INSERT_LIBRARIES" },
};

function thisSystem(platform = process.platform) {
  const system = systems[platform];
  if (!system) throw new UsageError(`there is no recorder for ${platform} yet`);
  return system;
}

export function build(out) {
  const { file, flags, libraries } = thisSystem();
  mkdirSync(dirname(resolve(out)), { recursive: true });
  const shared = ["-std=gnu11", "-O2", "-g", "-fPIC", "-fvisibility=hidden", "-fno-omit-frame-pointer", "-Wall", "-Wextra", "-Werror"];
  const done = spawnSync("cc", [...shared, ...flags, "-o", resolve(out), file, "recorder.c", ...libraries], { cwd: source, stdio: ["ignore", "inherit", "inherit"] });
  if (done.status !== 0) throw new Error("compiling the recorder failed");
  return resolve(out);
}

export function recorderEnv(library, folder, { program, allThreads = false } = {}, base = process.env, platform = process.platform) {
  const { preload } = thisSystem(platform);
  const env = { ...base, [preload]: [library, base[preload]].filter(Boolean).join(":"), ARDIA_TRIPWIRE_DIR: resolve(folder) };
  if (program) env.ARDIA_TRIPWIRE_PROGRAM = program;
  if (allThreads) env.ARDIA_TRIPWIRE_THREADS = "all";
  return env;
}

export function selftestProblems(waits, [before, afterWorker, end], platform = process.platform) {
  const problems = [];
  const expect = (kind, call, site, target = "") => {
    const found = waits.find((wait) => wait.kind === kind && wait.call === call && wait.target.includes(target) && wait.stack.some(({ name }) => name === site));
    if (!found) problems.push(`missed ${kind} ${call} in ${site}`);
  };
  expect("file", "open", "wait_for_a_file", "probe");
  expect("file", "write", "wait_for_a_file", "probe");
  expect("flush", "fsync", "wait_for_a_file", "probe");
  expect("condition", "pthread_cond_wait", "wait_for_a_condition");
  expect("join", "pthread_join", "wait_for_a_condition");
  expect("socket", platform === "linux" ? "recv" : "recvfrom", "wait_for_a_socket", "socket:pair");
  expect("poll", "poll", "wait_for_a_socket", "socket:pair");
  if (platform === "linux") expect("lock", "futex", "wait_for_a_lock", "with a limit");
  expect("process", "fork", "wait_for_a_program");
  expect("process", "waitpid", "wait_for_a_program");
  expect("semaphore", platform === "linux" ? "sem_wait" : "dispatch_semaphore_wait", "wait_for_a_semaphore");
  expect("file", "stat", "main", "/no/such/file");
  if (before < 3) problems.push(`three calls came before the first point, but it reads ${before}`);
  if (afterWorker !== before) problems.push("a worker's file read was recorded as the main thread's");
  if (end <= afterWorker) problems.push("the points don't move");
  if (waits.some((wait) => wait.call.startsWith("send"))) problems.push("a send that can't block was recorded");
  const polls = waits.filter((wait) => wait.kind === "poll").reduce((sum, wait) => sum + wait.count, 0);
  if (polls !== 1) problems.push(`one poll can block, but ${polls} were recorded`);
  return problems;
}

function selftest() {
  const work = mkdtempSync(join(tmpdir(), "ardia-tripwire-"));
  try {
    const library = build(join(work, RECORDER));
    const program = join(work, "selftest");
    const compiled = spawnSync("cc", ["-O1", "-g", "-o", program, "selftest.c", ...thisSystem().libraries], { cwd: source, stdio: ["ignore", "inherit", "inherit"] });
    if (compiled.status !== 0) throw new Error("compiling the selftest failed");
    const folder = join(work, "out");
    mkdirSync(folder);
    const done = spawnSync(program, [join(work, "probe")], { env: recorderEnv(library, folder), encoding: "utf8" });
    if (done.status !== 0) throw new Error(`the selftest ended ${done.status ?? done.signal}: ${done.stderr}`);
    const [path] = recordings(folder);
    if (!path) throw new Error("the selftest recorded nothing");
    const table = readTripwire(path);
    const waits = namedWaits(table, table.waits());
    const problems = selftestProblems(waits, done.stdout.trim().split(" ").map(Number));
    for (const wait of waits) console.log(`${wait.kind} ${wait.call} ${wait.target} x${wait.count}: ${wait.stack.slice(0, 4).map(({ name }) => name).join(" < ")}`);
    if (problems.length) throw new Error(problems.join("\n"));
    console.log(`PASS  ${waits.length} kinds of wait seen, in order, with their stacks`);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

function runCommand({ out, program, allThreads, command }) {
  mkdirSync(out, { recursive: true });
  const library = build(join(out, RECORDER));
  const done = spawnSync(command[0], command.slice(1), { stdio: "inherit", env: recorderEnv(library, out, { program, allThreads }) });
  if (done.error) throw done.error;
  return done.status ?? 1;
}

export function group(waits) {
  const groups = new Map();
  for (const wait of waits) {
    const stack = wait.stack.map(({ name, guessed }) => (guessed ? `~${name}` : name));
    const key = JSON.stringify([wait.kind, wait.call, stack]);
    const held = groups.get(key) ?? { kind: wait.kind, call: wait.call, count: 0, targets: [], stack };
    held.count += wait.count;
    if (held.targets.length < 5 && !held.targets.includes(wait.target)) held.targets.push(wait.target);
    groups.set(key, held);
  }
  return [...groups.values()].sort((a, b) => b.count - a.count);
}

function report({ out, symbols, program, top, json }) {
  const namer = new Namer(symbols);
  const all = [];
  for (const path of recordings(out)) {
    const table = readTripwire(path);
    try {
      if (program && table.program.split("/").pop() !== program) continue;
      if (table.dropped()) throw new Error(`${path} was full and lost ${table.dropped()} waits`);
      const waits = namedWaits(table, table.entries(), namer);
      console.log(`${path}: ${table.mark()} waits, ${waits.length} different`);
      all.push(...waits);
    } finally {
      table.close();
    }
  }
  const groups = group(all);
  if (json) writeFileSync(json, `${groups.map((one) => JSON.stringify(one)).join("\n")}\n`);
  for (const one of groups.slice(0, top)) console.log(`${one.count}\t${one.kind}\t${one.call}\t${one.targets[0] ?? ""}\t${one.stack.slice(0, 8).join(" < ")}`);
}

export function parseArgs(argv) {
  const [action, ...rest] = argv;
  const options = { action, symbols: [], top: 40, allThreads: false, command: [] };
  const valued = { "--out": "out", "--program": "program", "--json": "json", "--top": "top" };
  for (let index = 0; index < rest.length; index += 1) {
    const arg = rest[index];
    if (arg === "--") {
      options.command = rest.slice(index + 1);
      break;
    }
    if (arg === "--all-threads") options.allThreads = true;
    else if (arg === "--symbols" || valued[arg]) {
      const value = rest[(index += 1)];
      if (value === undefined) throw new UsageError(`${arg} needs a value`);
      if (arg === "--symbols") options.symbols.push(value);
      else options[valued[arg]] = arg === "--top" ? Number(value) : value;
    } else throw new UsageError(`unknown option ${arg}`);
  }
  if (!["build", "selftest", "run", "report"].includes(action)) throw new UsageError("choose build, selftest, run or report");
  if (action !== "selftest" && !options.out) throw new UsageError(`${action} needs --out`);
  if (action === "run" && options.command.length === 0) throw new UsageError("run needs -- and a command");
  return options;
}

function main(argv) {
  if (argv.includes("--help") || argv.includes("-h")) {
    const lines = readFileSync(fileURLToPath(import.meta.url), "utf8").split("\n").slice(1);
    console.log(lines.slice(0, lines.findIndex((line) => !line.startsWith("//"))).map((line) => line.replace(/^\/\/ ?/, "")).join("\n"));
    return 0;
  }
  const options = parseArgs(argv);
  if (options.action === "build") build(options.out);
  else if (options.action === "selftest") selftest();
  else if (options.action === "run") return runCommand(options);
  else report(options);
  return 0;
}

if (process.argv[1] && existsSync(process.argv[1]) && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url))) {
  try {
    process.exitCode = main(process.argv.slice(2));
  } catch (error) {
    console.error(`tripwire: ${error.message}`);
    process.exitCode = error instanceof UsageError ? 64 : 1;
  }
}
