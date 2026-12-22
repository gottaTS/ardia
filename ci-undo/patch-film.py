p = "scripts/agent/film-flow-lib.mjs"
s = open(p).read()
a = "export const SCENARIOS = Object.freeze({"
assert s.count(a) == 1
open(p, "w").write(s.replace(a, 'import { extra } from "../../ci-undo/scenarios.mjs";\n' + a + "\n  ...extra,"))
