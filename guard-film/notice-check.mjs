import { desk, finish, say, seed, start, stopEarly } from "./lib.mjs";

const problems = [];
const expect = (ok, what) => { say("CHECK", { ok: Boolean(ok), what }); if (!ok) problems.push(what); };
for (const pressesOkWhileQuitting of [false, true]) {
  const name = pressesOkWhileQuitting ? "ok-during-quit" : "never-pressed";
  const dir = seed(name);
  await start(`${name}-1`, dir, stopEarly);
  await start(`${name}-2`, dir, stopEarly);
  const third = await start(`${name}-3`, dir, async (run) => {
    await run.until(17_500);
    const seen = await run.look("17s", true);
    expect(seen.notice.length === 1, `${name}: the notice is still open at 17 s`);
    expect(seen.files["launch-starts.txt"] === "0", `${name}: the start counts as finished while the notice is open`);
    await run.until(22_500);
    const later = await run.look("22s");
    expect(later.files["launch-rescue.json"] === null, `${name}: the app forgot the folder it tried`);
    const asked = run.at();
    const quitting = run.quit();
    if (pressesOkWhileQuitting) await desk("dismiss");
    const quit = await quitting;
    expect(quit && run.at() - asked < 10_000, `${name}: Ardia quits within 10 s of being asked (${quit ? run.at() - asked : "never"} ms)`);
    return quit ? "quit normally" : "didn't quit in 25 s";
  });
  expect(third.exit === "exit 0", `${name}: the process ends with code 0 (${third.exit})`);
  const fourth = await start(`${name}-4`, dir, async (run) => { await run.until(7_000); await run.look("next"); return (await run.quit()) ? "quit normally" : "didn't quit"; });
  expect(fourth.source === "Primary" && fourth.after["session.json"].savedTabs === 12 && !fourth.lines.some((l) => l.includes("didn't finish")), `${name}: the next start is normal and has all 12 tabs`);
}
say("NOTICE-CHECK", { passed: problems.length === 0, problems });
finish(problems.length ? 1 : 0);
