# AZ-4005: serves this folder and appends what a page reports to results.txt. Ends by itself.
# usage: serve.py [SECONDS]   (default 3600; port 8765)
import http.server
import os
import sys
import threading
import time
import urllib.parse

os.chdir(os.path.dirname(os.path.abspath(__file__)))


class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {**http.server.SimpleHTTPRequestHandler.extensions_map,
                      ".wasm": "application/wasm", ".js": "text/javascript"}

    def do_POST(self):
        query = urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query)
        dev = query.get("dev", ["unnamed"])[0][:20]
        length = min(int(self.headers.get("content-length", 0)), 1000)
        line = self.rfile.read(length).decode(errors="replace").replace("\n", " ")
        load = os.getloadavg()[0]
        with open("results.txt", "a") as out:
            out.write(f"{time.strftime('%H:%M:%S')} {dev} load={load:.1f} {line}\n")
        self.send_response(204)
        self.end_headers()


server = http.server.ThreadingHTTPServer(("0.0.0.0", 8765), Handler)
threading.Timer(float(sys.argv[1]) if len(sys.argv) > 1 else 3600, server.shutdown).start()
server.serve_forever()
