import { call } from "ardia/engine";
import { writeText, readText } from "ardia/fs";

const folder = "FOLDER";
const page = "https://example.com/typed-check";

async function rows() {
  const reply: any = await call("ac_history_query", { maxUrls: 100, maxVisits: 50 });
  return (reply.entries ?? []).map((row: any) => ({ u: row.u, n: row.n, y: row.y ?? null, v: row.v }));
}

(async () => {
  const step = (await readText(`${folder}/step`)).trim();
  if (step === "load") return;
  const out: any = { step };
  for (let tries = 0; ; tries++) {
    try {
      await rows();
      break;
    } catch (problem) {
      if (tries === 60) throw problem;
      await new Promise((done) => setTimeout(done, 500));
    }
  }
  const v = [1789999000000.25, 1789999500000.5];
  if (step === "import") {
    out.before = await rows();
    await call("ac_history_add", { toleranceMs: 1, pages: [{ u: page, t: "Typed check", v }] });
    out.untyped = await rows();
    const loaded = out.untyped.find((row: any) => row.u.endsWith("/clicked"));
    const pages: any[] = [{ u: page, t: "Typed check", v, y: [v[1]] }];
    if (loaded) pages.push({ u: loaded.u, t: "", v: loaded.v, y: loaded.v });
    out.sent = pages;
    await call("ac_history_add", { toleranceMs: 1, pages });
    out.typed = await rows();
  } else {
    out.restarted = await rows();
    await call("ac_history_add", { toleranceMs: 1, pages: [{ u: page, t: "Typed check", v, y: [v[1]] }] });
    out.again = await rows();
  }
  await writeText(`${folder}/${step}.json`, JSON.stringify(out));
})().catch((problem) => writeText(`${folder}/failed.json`, `${String(problem)} ${problem?.message ?? ""} ${problem?.stack ?? ""}`));
