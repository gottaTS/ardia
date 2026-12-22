import { readFileSync } from "node:fs";
const unescape = (s) => Buffer.from(s.replace(/\\([0-7]{1,3}|x[0-9a-f]{2}|.)/g, (_, e) => /^[0-7]/.test(e) ? String.fromCharCode(parseInt(e, 8)) : e[0] === "x" ? String.fromCharCode(parseInt(e.slice(1), 16)) : ({ n: "\n", t: "\t", r: "\r", v: "\v", f: "\f" }[e] ?? e)), "latin1");
for (const f of process.argv.slice(2)) {
  const lines = readFileSync(f, "latin1").split("\n");
  const from = lines.findIndex((l) => /execve\("[^"]*\/lib\/ardia\/ardia"/.test(l));
  const t0 = parseFloat(lines[from]);
  console.log("==", f, lines.length);
  lines.slice(from).forEach((l, i) => {
    const at = ((parseFloat(l) - t0) * 1000).toFixed(1);
    if (/ (fsync|fdatasync|connect)\(/.test(l) || /open.*(\.(ttf|otf|ttc)|session\.json|onboarding|font-index|Safe|guard|sock)/.test(l)) console.log(at, i, l.slice(18, 210));
    if (/ (writev|sendmsg|sendto)\(/.test(l) && /X11|UNIX/.test(l)) {
      const bufs = [...l.matchAll(/iov_base="((?:[^"\\]|\\.)*)"/g)].map((m) => unescape(m[1]));
      const b = Buffer.concat(bufs);
      const ops = []; let p = 0;
      while (p + 4 <= b.length) { const n = b.readUInt16LE(p + 2) || (p + 8 <= b.length ? b.readUInt32LE(p + 4) : 1); ops.push(b[p]); p += 4 * n; if (!n) break; }
      if (ops.includes(8)) console.log(at, i, "MAP", l.slice(18, 60), "ops", ops.join(","), "clean", p === b.length);
    }
  });
}
