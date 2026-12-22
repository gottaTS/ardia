import collections, hashlib, pathlib, re, sys
root = pathlib.Path(sys.argv[1])
for display in ("x11", "wayland"):
    print(f"\n#### {display}")
    for d in sorted((root / display).iterdir(), key=lambda p: ("validated" in p.name, p.name)):
        log = (d / "log").read_text(errors="replace") if (d / "log").exists() else ""
        rc = (d / "rc").read_text().split() if (d / "rc").exists() else ["?", "?"]
        variant = d.name.split("-")[0]; ref = root / display / f"{variant}-reference" / "shot.ppm"; base = root / display / "baseline-reference" / "shot.ppm"
        shot = d / "shot.ppm"
        digest = lambda p: hashlib.md5(p.read_bytes()).hexdigest()[:8] if p.exists() else "missing"
        same = "" if "validated" in d.name else f"frame={digest(shot)}" + (" (same as old code)" if shot.exists() and digest(shot) == digest(base) else "")
        print(f"{d.name:44} exit={rc[0]:>3} {rc[1]:>6}ms {same} panics={log.count('panicked at')}")
        for line in log.splitlines():
            if line.startswith(("LOSE device lost", "STRESS")) or "panicked at" in line or "poison" in line or "injected" in line: print("      " + line[:230])
        devices = re.findall(r"LOSE device (created|destroyed.*)", log)
        if devices: print("      devices: " + "; ".join(devices))
        logs = collections.Counter(re.sub(r"0x[0-9a-f]+", "0x..", l)[:170] for l in log.splitlines() if l.startswith("LOG ") and "zbus" not in l and "xinput" not in l and "LOG WARN wgpu_hal" not in l and "objects: (" not in l)
        for text, n in logs.most_common(8): print(f"      {n}x {text}")
        if "validated" in d.name:
            print("      layer loaded: " + str(len(re.findall(r"VK_LAYER_KHRONOS_validation", log))) + " loader lines")
            f = d / "validation.txt"; text = f.read_text(errors="replace") if f.exists() else ""
            kinds = collections.Counter(re.findall(r"\b(VUID-[\w-]+|UNASSIGNED-[\w-]+|SYNC-HAZARD-[\w-]+|THREADING ERROR)", text))
            print(f"      validation file: {'missing' if not f.exists() else str(len(text)) + ' bytes'}; {dict(kinds)}")
            seen = set()
            for line in text.splitlines():
                m = re.search(r"(VUID-[\w-]+|UNASSIGNED-[\w-]+|SYNC-HAZARD-[\w-]+|THREADING ERROR)", line)
                if m and m.group(1) not in seen: seen.add(m.group(1)); print("        " + line[:600])
