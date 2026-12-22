import functools, http.server, sys, time
class Handler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, form, *args):
        print(f"{time.strftime('%H:%M:%S')} {form % args}", file=log, flush=True)
log = open(sys.argv[2], "a")
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Handler, directory=sys.argv[1]))
print(server.server_port, flush=True)
server.serve_forever()
