import base64, http.server, threading, json, os, pathlib, re, shutil, socket, sqlite3, subprocess, sys, tempfile, time

side, app, out, scenario = sys.argv[1], pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3]), pathlib.Path(sys.argv[4])
WIDTH, HEIGHT = 1100, 760
IMPORT_TITLE = "Import from Another Browser"
repo = pathlib.Path.cwd()
out.mkdir(parents=True, exist_ok=True)
prepare, steps = [], []
for line in scenario.read_text().splitlines():
    if not line.strip():
        continue
    first, _, rest = line.strip().partition(" ")
    if first == "prepare":
        prepare.append(rest.split(" ", 1))
    else:
        verb, _, value = rest.partition(" ")
        steps.append((float(first), verb, value))

data = pathlib.Path(tempfile.mkdtemp(prefix="ff-", dir=pathlib.Path.home()))
home = data / "home"
config = home / ".config"
config.mkdir(parents=True)
arc = None
received = []


class Wiki(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        sent = self.headers.get("Authorization", "")
        received.append({"path": self.path.split("?")[0], "sign-in": base64.b64decode(sent.removeprefix("Basic ")).decode() if sent else ""})
        body = json.dumps({"accountId": "made-up", "displayName": "Made-up Person", "results": []}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


wiki = http.server.ThreadingHTTPServer(("127.0.0.1", 8081 if side == "before" else 8082), Wiki)
threading.Thread(target=wiki.serve_forever, daemon=True).start()


def in_home(name):
    return config / "arc" / name.removeprefix("User Data").lstrip("/") if name.startswith("User Data") else config / name


PAGES = [("Walnut bread recipe", "https://kitchen.example/walnut-bread", 6), ("Repairing a bicycle wheel", "https://workshop.example/bicycle-wheel", 5),
         ("Autumn garden plan", "https://garden.example/autumn-plan", 4), ("Train times to the coast", "https://trains.example/coast", 7),
         ("Library opening hours", "https://library.example/hours", 3), ("Choosing a tent for two", "https://outdoors.example/two-person-tent", 4)]


def fill_history(path):
    now = int((time.time() + 11_644_473_600) * 1_000_000)
    with sqlite3.connect(path) as db:
        db.execute("delete from visits")
        db.execute("delete from urls")
        for page, (title, url, visits) in enumerate(PAGES, 1):
            times = [now - (n * 26 + page * 3) * 3_600_000_000 for n in range(visits)]
            db.execute("insert into urls(id, url, title, visit_count, typed_count, last_visit_time, hidden) values (?, ?, ?, ?, 0, ?, 0)", (page, url, title, visits, times[0]))
            db.executemany("insert into visits(url, visit_time, transition) values (?, ?, 805306368)", [(page, at) for at in times])


setup = ["setup"] in prepare
for entry in []:
    target = in_home(entry.name)
    shutil.copytree(entry, target) if entry.is_dir() else shutil.copy(entry, target)
for action, name in (wanted for wanted in prepare if len(wanted) == 2):
    path = in_home(name)
    if action == "cut":
        whole = path.read_bytes()
        path.write_bytes(whole[: len(whole) // 2])
    elif action == "pages":
        fill_history(path)
    elif action == "drop":
        shutil.rmtree(path) if path.is_dir() else path.unlink()
    else:
        raise SystemExit(f"no preparation called {action}")

seed = json.loads(subprocess.run(["node", "--input-type=module", "-e",
    f"import {{buildSessionSeed}} from {json.dumps(str(repo / 'scripts/agent/film-flow-lib.mjs'))};"
    "console.log(JSON.stringify(buildSessionSeed({scenario:{route:'ardia://newtab',seed:{settings:{tabLayout:'sidebar'}}},mode:'light'})))"],
    check=True, capture_output=True, text=True).stdout)
seed["windows"][0]["frame"] = [0, 0, WIDTH, HEIGHT]
(data / "session.json").write_text(json.dumps(seed))
if not setup:
    (data / "onboarding.json").write_text('{"version":1,"completedAt":1}')
(data / "telemetry.json").write_text('{"sharing":false,"installId":null,"decidedAt":1,"askDoneAt":1}')
read, write = os.pipe()
children = [subprocess.Popen(["Xvfb", "-displayfd", str(write), "-screen", "0", f"{WIDTH}x{HEIGHT}x24", "-nolisten", "tcp"], pass_fds=[write], stderr=subprocess.DEVNULL)]
display = ":" + os.read(read, 16).decode().strip()
env = {k: v for k, v in os.environ.items() if not k.startswith("WAYLAND")} | {
    "DISPLAY": display, "HOME": str(home), "ARDIA_DATA_DIR": str(data), "XDG_SESSION_TYPE": "x11", "XDG_CONFIG_HOME": str(config),
    "XDG_DATA_HOME": str(home / ".local/share"), "XDG_CACHE_HOME": str(home / ".cache"), "XDG_STATE_HOME": str(home / ".local/state")}
pointer = [WIDTH // 2, HEIGHT // 2]


def x(*args, check=True):
    return subprocess.run(["xdotool", *map(str, args)], env=env, check=check, capture_output=True, text=True).stdout.split()


def grab(path, area=(0, 0, WIDTH, HEIGHT)):
    left, top, width, height = area
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "x11grab", "-draw_mouse", "1", "-video_size", f"{width}x{height}", "-i", f"{display}+{left},{top}", "-frames:v", "1", str(path)], check=True)


def import_window():
    for window in x("search", "--onlyvisible", "--name", IMPORT_TITLE, check=False):
        shape = dict(line.split("=") for line in x("getwindowgeometry", "--shell", window))
        left, top = max(0, int(shape["X"])), max(0, int(shape["Y"]))
        return left, top, min(int(shape["WIDTH"]), WIDTH - left), min(int(shape["HEIGHT"]), HEIGHT - top)
    return None


def words(area):
    found = []
    with tempfile.TemporaryDirectory() as folder:
        for look in ("format=gray,scale=iw*3:ih*3:flags=lanczos", "format=gray,negate,scale=iw*3:ih*3:flags=lanczos"):
            grab(f"{folder}/w.png", area)
            subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", f"{folder}/w.png", "-vf", look, f"{folder}/o.png"], check=True)
            text = subprocess.run(["tesseract", f"{folder}/o.png", "-", "--psm", "11", "tsv"], capture_output=True, text=True, check=True).stdout
            for row in text.splitlines()[1:]:
                cell = row.split("\t")
                if len(cell) > 11 and cell[11].strip():
                    px, py, pw, ph = (int(v) / 3 for v in cell[6:10])
                    found.append((cell[11].strip(".,:!… "), area[0] + px, area[1] + py, pw, ph))
    return found


def locate(phrase, area):
    wanted, seen = phrase.split(), words(area)
    for at in range(len(seen)):
        run = seen[at : at + len(wanted)]
        if [word[0] for word in run] == wanted and max(w[2] for w in run) - min(w[2] for w in run) < 8:
            right = run[-1][1] + run[-1][3]
            return round((run[0][1] + right) / 2), round(run[0][2] + run[0][4] / 2)
    raise LookupError(f"{phrase!r} isn't on screen; it reads: {' '.join(word[0] for word in seen)[:900]}")


def click(at):
    start = tuple(pointer)
    for n in range(1, 21):
        t = 1 - (1 - n / 20) ** 3
        x("mousemove", round(start[0] + (at[0] - start[0]) * t), round(start[1] + (at[1] - start[1]) * t))
        time.sleep(0.015)
    pointer[:] = at
    time.sleep(0.15)
    x("click", 1)


def ask(method, **params):
    with socket.socket(socket.AF_UNIX) as line:
        line.settimeout(10)
        line.connect(str(data / "ArdiaControl.sock"))
        line.sendall(json.dumps({"id": 1, "method": method, "params": params}).encode() + b"\n")
        reader = line.makefile()
        while True:
            answer = json.loads(reader.readline())
            if answer.get("id") == 1:
                return answer.get("result", answer)


def until(what, test, seconds):
    end = time.monotonic() + seconds
    while not test():
        if time.monotonic() > end:
            raise RuntimeError(f"{what} didn't happen in {seconds} s")
        time.sleep(0.15)


def act(verb, value):
    if verb == "open-import":
        x("key", "ctrl+l")
        time.sleep(0.8)
        x("type", "--delay", "45", "Import Browser Data")
        time.sleep(1)
        grab(out / f"{side}-command-bar.png")
        x("key", "Return")
        try:
            until("the import window", import_window, 5)
            return "keyboard"
        except RuntimeError:
            x("key", "Escape")
            answer = ask("eval_command", command="importBrowserData")
            until("the import window", import_window, 5)
            return f"CONTROL SOCKET: {answer}"
    if verb == "click":
        area = import_window() or (0, 0, WIDTH, HEIGHT)
        at = locate(value, area)
        click(at)
        return f"mouse at {at}"
    if verb == "click-main":
        at = locate(value, (0, 0, WIDTH, HEIGHT))
        click(at)
        return f"mouse at {at}"
    if verb == "click-at":
        at = tuple(map(int, value.split(",")))
        click(at)
        return f"mouse at {at}"
    if verb == "key":
        x("key", value)
        return "keyboard"
    if verb == "search":
        x("key", "ctrl+l")
        time.sleep(0.9)
        x("type", "--delay", "110", value)
        return "keyboard"
    if verb == "see":
        return f"on screen at {locate(value, (0, 0, WIDTH, HEIGHT))}"
    if verb == "settings":
        return f"control socket: {ask('open_url', url='ardia://settings/automations')}"
    if verb == "wheel":
        x("click", "--repeat", value, "--delay", 60, 5)
        return "mouse wheel"
    if verb == "row":
        whole = (0, 0, WIDTH, HEIGHT)
        level = locate(value, whole)[1]
        near = [w for w in words(whole) if w[0].startswith("Connect") and w[0] != "Connected" and abs(w[2] + w[4] / 2 - level) < 22]
        if not near:
            raise LookupError(f"no Connect button beside {value}")
        at = round(near[0][1] + near[0][3] / 2), round(near[0][2] + near[0][4] / 2)
        click(at)
        return f"mouse at {at}"
    if verb == "type":
        x("type", "--delay", "45", value.replace("PORT", str(wiki.server_port)))
        return "keyboard"
    if verb == "hold":
        return "nothing"
    raise SystemExit(f"no step called {verb}")


result = {"side": side, "scenario": scenario.stem, "prepared": prepare, "files": sorted(str(p.relative_to(config)) for p in config.rglob("*") if p.is_file()), "steps": []}
log = open(out / f"{side}-app.log", "w")
try:
    openbox = config / "openbox"
    openbox.mkdir()
    (openbox / "rc.xml").write_text('<?xml version="1.0"?><openbox_config xmlns="http://openbox.org/3.4/rc"><placement><policy>Smart</policy><center>yes</center></placement></openbox_config>')
    children.append(subprocess.Popen(["openbox"], env=env, stderr=subprocess.DEVNULL))
    launcher = next(app.glob("*/bin/ardia"))
    children.append(subprocess.Popen([str(launcher), *([] if setup else ["--no-onboarding"]), "--ozone-platform=x11", "--password-store=basic"], env=env, stdout=log, stderr=log, start_new_session=True))
    until("the control socket", (data / "ArdiaControl.sock").exists, 90)
    until("the first window", lambda: isinstance(ask("status"), dict) and ask("status").get("started"), 60)
    time.sleep(8)
    x("mousemove", *pointer)
    grab(out / f"{side}-00-start.png")
    result["windows"] = {name: x("getwindowgeometry", "--shell", name) for name in x("search", "--onlyvisible", "--name", ".", check=False)}
    recorder = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "x11grab", "-draw_mouse", "1", "-framerate", "30", "-video_size", f"{WIDTH}x{HEIGHT}", "-i", display,
        "-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-pix_fmt", "yuv420p", str(out / f"{side}.mp4")], stdin=subprocess.PIPE)
    began = time.monotonic()
    due = 0.0
    caption = ""
    captions = []
    for number, (seconds, verb, value) in enumerate(steps, 1):
        time.sleep(max(0, began + due - time.monotonic()))
        started = time.monotonic() - began
        if verb == "say":
            captions.append([due, value])
            continue
        try:
            did = act(verb, value)
        except (LookupError, RuntimeError, subprocess.CalledProcessError) as problem:
            did = f"FAILED: {problem}"
        took = time.monotonic() - began - started
        due += seconds
        time.sleep(max(0, began + due - 0.4 - time.monotonic()))
        grab(out / f"{side}-{number:02}-{re.sub(r'[^a-z0-9]+', '-', f'{verb} {value}'.lower()).strip('-')}.png")
        result["steps"].append({"step": f"{verb} {value}".strip(), "did": did, "at": round(started, 2), "took": round(took, 2), "late": round(max(0, started - (due - seconds)), 2)})
    time.sleep(max(0, began + due - time.monotonic()))
    recorder.communicate(b"q", timeout=20)
    result["captions"] = captions
    result["seconds"] = due
    result["tabs"] = ask("list_tabs")
finally:
    for child in reversed(children):
        child.terminate()
    time.sleep(3)
    pages = []
    for file in data.rglob("History"):
        if config in file.parents:
            continue
        try:
            pages += [[str(file.relative_to(data)), *row] for row in sqlite3.connect(f"file:{file}?mode=ro", uri=True).execute("select url, title, visit_count, (select count(*) from visits where url = urls.id) from urls")]
        except sqlite3.Error as problem:
            pages.append([str(file.relative_to(data)), str(problem)])
    result["the http server received"] = received
    (out / f"{side}.json").write_text(json.dumps(result, ensure_ascii=False, indent=1))
    print(json.dumps({k: v for k, v in result.items() if k != "files"}, ensure_ascii=False, indent=1))
