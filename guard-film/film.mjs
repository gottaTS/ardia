import { spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { desk, finish, mainWindow, out, say, seed, side, start, stopEarly } from "./lib.mjs";

const { frame } = JSON.parse(readFileSync(path.join(out, "frame.json"), "utf8"));
const dir = seed("film", frame);
await start("film-1", dir, stopEarly);
await start("film-2", dir, stopEarly);
await desk("park 1430,440");
say("HIDDEN", await desk("hide-others"));
const recorder = spawn("ffmpeg", ["-hide_banner", "-loglevel", "warning", "-y", "-f", "gdigrab", "-framerate", "30", "-draw_mouse", "1", "-i", "desktop", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "14", "-pix_fmt", "yuv420p", path.join(out, `${side}-raw.mp4`)], { stdio: ["pipe", "inherit", "inherit"] });
await sleep(2_500);
const third = await start("film-3", dir, async (run, windowAt) => {
  say("FILMED-WINDOW", { side, windowAt, window: mainWindow(await desk("list")) });
  await run.until(6_500);
  say("OK-CLICKED", await desk("click-ok"));
  await desk("park 1430,440");
  await run.until(13_000);
  await run.look("filmed");
  recorder.stdin.write("q");
  recorder.stdin.end();
  await new Promise((done) => (recorder.exitCode === null ? recorder.once("exit", done) : done()));
  await run.look("last-frame", true);
  return (await run.quit()) ? "quit normally" : "didn't quit";
});
say("FILM", { side, source: third.source, ended: third.ended });
finish(0);
