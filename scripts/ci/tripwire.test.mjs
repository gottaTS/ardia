import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { KINDS, Namer, RECORDER, namedWaits, nearestSymbols, openTripwire, plainName, readTripwire } from "../lib/tripwire.mjs";
import { UsageError, group, parseArgs, recorderEnv, selftestProblems } from "./tripwire.mjs";

const HEADER = 312;
const MODULE = 280;
const ENTRY = 1464;

function recording({ modules = [], entries = [], steps = [], noted = steps.length, dropped = 0, journal = 16, allThreads = 0, pid = 7 } = {}) {
  const entriesAt = HEADER + MODULE * 4;
  const journalAt = entriesAt + ENTRY * 8;
  const file = Buffer.alloc(journalAt + journal * 8);
  file.writeBigUInt64LE(0x3230455249575254n, 0);
  [HEADER, MODULE, ENTRY, 4, 8, 160, journal, 0, modules.length, entries.length].forEach((value, index) => file.writeUInt32LE(value, 8 + index * 4));
  [dropped, noted, pid, allThreads].forEach((value, index) => file.writeBigUInt64LE(BigInt(value), 48 + index * 8));
  file.write("/opt/ardia/ardia", 80);
  modules.forEach(({ path, id }, index) => {
    const at = HEADER + index * MODULE;
    file.writeUInt32LE(id.length / 2, at + 24);
    file.write(id, at + 28, "hex");
    file.write(path, at + 48);
  });
  entries.forEach(({ kind, call, target = "", count = 1, frames = [], unwound = frames.length }, index) => {
    const at = entriesAt + index * ENTRY;
    file.writeBigUInt64LE(BigInt(index + 1), at);
    file.writeBigUInt64LE(BigInt(count), at + 8);
    [KINDS.indexOf(kind), frames.length, unwound].forEach((value, field) => file.writeUInt32LE(value, at + 16 + field * 4));
    file.write(call, at + 32);
    file.write(target, at + 64);
    frames.forEach(([module, offset], frame) => file.writeBigUInt64LE((BigInt(module) << 48n) | BigInt(offset), at + 184 + frame * 8));
  });
  steps.forEach(([slot, thread], number) => {
    file.writeUInt32LE(slot, journalAt + (number % journal) * 8);
    file.writeUInt32LE(thread, journalAt + (number % journal) * 8 + 4);
  });
  return file;
}

function inFolder(work) {
  const folder = mkdtempSync(join(tmpdir(), "tripwire-test-"));
  try {
    return work(folder);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

function saved(folder, contents) {
  const path = join(folder, "7-ardia.tripwire");
  writeFileSync(path, recording(contents));
  return path;
}

const entries = [
  { kind: "file", call: "open", target: "/data/session.json" },
  { kind: "poll", call: "poll", target: "socket:/run/bus" },
];

test("the waits between two points are the ones entered there, by the main thread only", () => {
  inFolder((folder) => {
    saved(folder, { entries, steps: [[0, 7], [1, 7], [1, 9], [1, 7], [0, 7]] });
    const table = openTripwire(folder, 7);
    assert.equal(table.mark(), 5);
    assert.deepEqual(table.waits({ from: 1, to: 4 }).map(({ call, count }) => [call, count]), [["poll", 2]]);
    assert.deepEqual(table.waits({ from: 1, to: 4, on: "session" }), []);
    assert.deepEqual(table.waits({ on: "/run/bus" }).map(({ target }) => target), ["socket:/run/bus"]);
    assert.deepEqual(table.waits({ kind: "file" }).map(({ count }) => count), [2]);
    table.close();
  });
});

test("a stretch the recording no longer holds is an error, never a shorter answer", () => {
  inFolder((folder) => {
    const table = readTripwire(saved(folder, { entries, journal: 4, steps: Array.from({ length: 6 }, () => [0, 7]) }));
    assert.throws(() => table.waits({ from: 0 }), /only holds the last 4 waits/);
    assert.equal(table.waits({ from: 2 })[0].count, 4);
    assert.throws(() => table.waits({ from: 5, to: 9 }), /no such points/);
    table.close();
  });
});

test("a full, foreign or cut recording is refused", () => {
  inFolder((folder) => {
    const full = readTripwire(saved(folder, { entries, steps: [[0, 7]], dropped: 2 }));
    assert.throws(() => full.waits(), /lost 2 waits/);
    full.close();
    const path = join(folder, "8-other.tripwire");
    writeFileSync(path, Buffer.alloc(4096));
    assert.throws(() => readTripwire(path), /not a tripwire recording/);
    writeFileSync(path, recording({ entries }).subarray(0, 2000));
    assert.throws(() => readTripwire(path), /cut short/);
    assert.throws(() => openTripwire(folder, 99), /process 99 recorded nothing/);
  });
});

test("symbols are the nearest one at or below, and hashes don't change a name", () => {
  const listing = ["0000000000001000 T first", "0000000000001100 t second", "0000000000001200 D data", "0000000000001300 W third"].join("\n");
  const names = nearestSymbols(listing, [0xfff, 0x1000, 0x10ff, 0x1250, 0x9999]);
  assert.deepEqual([...names], [[0xfff, ""], [0x1000, "first"], [0x10ff, "first"], [0x1250, "second"], [0x9999, "third"]]);
  assert.equal(plainName("ardia_app::boot::run::h0123456789abcdef"), "ardia_app::boot::run");
  assert.equal(plainName("ardia_app[0123456789abcdef]::boot::run"), "ardia_app::boot::run");
});

test("the recorder's own frames are left out, and frames it guessed are marked", () => {
  inFolder((folder) => {
    const modules = [{ path: `/tmp/${RECORDER}`, id: "aa11" }, { path: "/none/ardia", id: "bb22" }];
    const table = readTripwire(saved(folder, { modules, entries: [{ kind: "file", call: "open", frames: [[0, 16], [0, 32], [1, 64], [0xffff, 5]], unwound: 3 }], steps: [[0, 7]] }));
    const [wait] = namedWaits(table, table.waits(), new Namer());
    assert.deepEqual(wait.stack, [{ name: "ardia+0x40", module: "ardia", guessed: false }, { name: "?", module: "?", guessed: true }]);
    assert.deepEqual(group([wait, wait]).map(({ count, stack }) => [count, stack]), [[2, ["ardia+0x40", "~?"]]]);
    table.close();
  });
});

test("kinds and layout match the recorder's header", () => {
  const header = readFileSync(new URL("../../tools/tripwire/recorder.h", import.meta.url), "utf8");
  const listed = [...header.matchAll(/^ {2}TRIPWIRE_([A-Z]+)(?: = 1)?,$/gm)].map(([, name]) => name.toLowerCase());
  assert.deepEqual(KINDS.slice(1), listed);
  assert.match(header, /TRIPWIRE_MAGIC 0x3230455249575254ull/);
  const helper = readFileSync(new URL("../../crates/ardia-app/tests/common/tripwire.rs", import.meta.url), "utf8");
  const mirrored = [...helper.slice(0, helper.indexOf("];")).matchAll(/^ {4}"([a-z]+)",$/gm)].map(([, name]) => name);
  assert.deepEqual(mirrored, KINDS);
  assert.match(helper, /0x3230_4552_4957_5254/);
});

test("the recorder goes before anything already preloaded", () => {
  const env = recorderEnv("/r.so", "/out", { program: "ardia", allThreads: true }, { LD_PRELOAD: "/other.so" }, "linux");
  assert.equal(env.LD_PRELOAD, "/r.so:/other.so");
  assert.equal(env.ARDIA_TRIPWIRE_PROGRAM, "ardia");
  assert.equal(env.ARDIA_TRIPWIRE_THREADS, "all");
  assert.equal(recorderEnv("/r.so", "/out", {}, {}, "linux").LD_PRELOAD, "/r.so");
  assert.equal(recorderEnv("/r.dylib", "/out", {}, {}, "darwin").DYLD_INSERT_LIBRARIES, "/r.dylib");
  assert.throws(() => recorderEnv("/r", "/out", {}, {}, "win32"), /no recorder for win32/);
});

test("the selftest fails when nothing was seen", () => {
  assert.ok(selftestProblems([], [0, 0, 0]).length > 10);
});

test("options are checked", () => {
  assert.deepEqual(parseArgs(["run", "--out", "o", "--", "a", "--b"]).command, ["a", "--b"]);
  assert.throws(() => parseArgs(["run", "--out", "o"]), UsageError);
  assert.throws(() => parseArgs(["report"]), UsageError);
  assert.throws(() => parseArgs(["report", "--nope"]), UsageError);
  assert.throws(() => parseArgs([]), UsageError);
});
