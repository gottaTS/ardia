import http.server, json, os, pathlib, signal, socket, sqlite3, subprocess, sys, tempfile, threading, time

app, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
kit = pathlib.Path(__file__).parent
PAGE = "https://example.com/typed-check"
LINK, TYPED = 0x30000000, 0x30000001
data = pathlib.Path(tempfile.mkdtemp(prefix="tc-", dir=pathlib.Path.home()))
home = data / "home"
plugin = data / "config/plugins/typed-check"
plugin.mkdir(parents=True)
(plugin / "plugin.json").write_text(json.dumps({"manifest": 3, "id": "typed-check", "name": "Typed Check", "version": "1.0.0", "description": "Checks typed counts", "main": "main.ts", "capabilities": {"fs": True, "browser": True}}))
(plugin / "main.ts").write_text((kit / "main.ts").read_text().replace("FOLDER", str(data)))
(data / "PluginsV3").mkdir()
access = ["privateWindows", "subprocesses", "ardiaData", "engine", "uiOverrides", "windowRoot", "tabViewport", "webviewOrigins", "extensions", "scripts"]
(data / "PluginsV3/grants.json").write_text(json.dumps({"version": 1, "plugins": {"typed-check": {"approved": "check", "enabled": True, **{name: True for name in access}}}}))
(data / "onboarding.json").write_text('{"version":1,"completedAt":1}')
(data / "telemetry.json").write_text('{"sharing":false,"installId":null,"decidedAt":1,"askDoneAt":1}')


class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"<!doctype html><title>Really clicked</title><h1>Clicked page</h1>" if self.path == "/clicked" else b"<!doctype html><title>Really loaded</title><a href=/clicked style='position:fixed;inset:0;background:#cde'>Next page</a>"
        self.send_response(200)
        self.send_header("content-type", "text/html")
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
threading.Thread(target=server.serve_forever, daemon=True).start()
LOADED = f"http://127.0.0.1:{server.server_port}/clicked"
read, write = os.pipe()
screen = subprocess.Popen(["Xvfb", "-displayfd", str(write), "-screen", "0", "1100x760x24", "-nolisten", "tcp"], pass_fds=[write], stderr=subprocess.DEVNULL)
env = {k: v for k, v in os.environ.items() if not k.startswith("WAYLAND")} | {
    "DISPLAY": ":" + os.read(read, 16).decode().strip(), "HOME": str(home), "ARDIA_DATA_DIR": str(data), "XDG_SESSION_TYPE": "x11",
    "XDG_CONFIG_HOME": str(home / ".config"), "XDG_DATA_HOME": str(home / ".local/share"), "XDG_CACHE_HOME": str(home / ".cache"), "XDG_STATE_HOME": str(home / ".local/state")}


def ask(method, **params):
    with socket.socket(socket.AF_UNIX) as line:
        line.settimeout(10)
        line.connect(str(data / "ArdiaControl.sock"))
        line.sendall(json.dumps({"id": 1, "method": method, "params": params}).encode() + b"\n")
        for raw in line.makefile():
            answer = json.loads(raw)
            if answer.get("id") == 1:
                return answer.get("result", answer)


def until(what, test, seconds):
    end = time.monotonic() + seconds
    while True:
        try:
            if test():
                return
        except (OSError, ValueError, sqlite3.Error):
            pass
        if (data / "failed.json").exists():
            raise SystemExit(f"the check plugin failed: {(data / 'failed.json').read_text()}")
        if time.monotonic() > end:
            raise SystemExit(f"{what} didn't happen in {seconds} s")
        time.sleep(0.25)


def start(step):
    (data / "step").write_text(step)
    (data / "ArdiaControl.sock").unlink(missing_ok=True)
    log = open(out / f"{step}-app.log", "w")
    ardia = subprocess.Popen([str(next(app.glob("*/bin/ardia"))), "--no-onboarding", "--ozone-platform=x11", "--password-store=basic"], env=env, stdout=log, stderr=log, start_new_session=True)
    until(f"start for {step}", lambda: ask("status").get("started"), 90)
    return ardia


def stop(ardia):
    print("quit:", ask("quit"))
    try:
        ardia.wait(30)
    except subprocess.TimeoutExpired:
        os.killpg(ardia.pid, signal.SIGTERM)
        ardia.wait(30)
        print("quit by signal")


def stored():
    file = next(f for f in data.rglob("History") if home not in f.parents)
    db = sqlite3.connect(f"file:{file}?mode=ro", uri=True)
    pages = {u: {"n": n, "y": y} for u, n, y in db.execute("select url, visit_count, typed_count from urls")}
    for u, *visit in db.execute("select u.url, v.visit_time, v.transition, v.incremented_omnibox_typed_score, v.visit_duration, exists(select 1 from context_annotations c where c.visit_id = v.id) from visits v join urls u on u.id = v.url order by v.visit_time"):
        pages[u].setdefault("visits", []).append(visit)
    return pages


failures = []


def expect(ok, what, got):
    print("PASS" if ok else "FAIL", what, "" if ok else f"got {got}")
    if not ok:
        failures.append(what)


def row(rows, url):
    return next((r for r in rows if r["u"] == url), {})


try:
    ardia = start("load")
    ask("new_tab", url=LOADED.replace("clicked", "loaded"))
    until("the first page's title", lambda: any(t.get("title") == "Really loaded" for t in ask("list_tabs")), 45)
    time.sleep(2)
    for spot in ((620, 420), (700, 500), (620, 420)):
        subprocess.run(["xdotool", "mousemove", *map(str, spot), "click", "1"], env=env, check=True)
        time.sleep(2)
        if any(t.get("title") == "Really clicked" for t in ask("list_tabs")):
            break
    until("the clicked page's title", lambda: any(t.get("title") == "Really clicked" for t in ask("list_tabs")), 20)
    time.sleep(12)
    stop(ardia)
    loaded_before = stored().get(LOADED)
    print("loaded page before:", loaded_before)
    ardia = start("import")
    until("the import", (data / "import.json").exists, 60)
    print("waiting 15 seconds for the commit")
    time.sleep(15)
    stop(ardia)
    on_disk = stored()
    ardia = start("query")
    until("the query after the restart", (data / "query.json").exists, 60)
    stop(ardia)
    done = json.loads((data / "import.json").read_text())
    after = json.loads((data / "query.json").read_text())
    (out / "replies.json").write_text(json.dumps({"import": done, "query": after, "stored": on_disk, "loaded_before": loaded_before}, indent=1))
    first, second, restarted, again = (row(r, PAGE) for r in (done["untyped"], done["typed"], after["restarted"], after["again"]))
    expect(first.get("n") == 2 and first.get("y") == 0, "imported without y: n is 2 and y is 0", first)
    expect(second.get("y") == 1, "imported again with y: y is 1", second)
    expect(restarted.get("y") == 1, "after a restart y is still 1", restarted)
    expect(restarted.get("n") == 2, "n did not change", restarted)
    expect(again.get("y") == 1 and again.get("n") == 2, "a third import changes nothing", again)
    kinds = [visit[1] for visit in on_disk.get(PAGE, {}).get("visits", [])]
    expect(kinds == [LINK, TYPED], "the database holds one link visit and one typed visit", [hex(k) for k in kinds])
    expect(bool(loaded_before) and any(sent["u"] == LOADED for sent in done["sent"]), "the really loaded page was offered to the repair", done["sent"])
    expect(bool(loaded_before) and loaded_before["visits"][0][4] == 1, "a real page load has context annotations", loaded_before)
    expect(bool(loaded_before) and loaded_before["visits"][0][1] & 0xFF == 0 and loaded_before["y"] == 0, "the loaded page was reached by a clicked link, so only the repair rule protects it", loaded_before)
    kept = on_disk.get(LOADED, {})
    expect(bool(loaded_before) and loaded_before["visits"][0] in kept.get("visits", []) and kept.get("y") == loaded_before["y"], "the really loaded page's visit and typed count are untouched", kept)
finally:
    for child in (screen,):
        child.terminate()
print(f"{len(failures)} failed" if failures else "ALL PASSED")
sys.exit(1 if failures else 0)
