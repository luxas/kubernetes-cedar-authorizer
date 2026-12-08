#!/usr/bin/env python3
"""Serve _out/ on 127.0.0.1 in-process, fetch the main pages over HTTP, print status and size,
then exit (no background process to clean up). Usage: check_serve.py <proof-site dir>"""
import functools, http.server, sys, threading, urllib.request
from pathlib import Path

out = Path(sys.argv[1]) / "_out"
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(out))
handler.log_message = lambda *a, **k: None
srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
port = srv.server_address[1]
threading.Thread(target=srv.serve_forever, daemon=True).start()
bad = 0
for p in ["index.html", "facts.html", "graph.svg", "graph.txt", "blueprint/index.html",
          "blueprint/Dependency-Graph/", "blueprint/Blueprint-Summary/"]:
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/{p}") as r:
            body = r.read()
            print(f"{r.status} {len(body):>9} {p}")
    except Exception as e:
        bad += 1
        print(f"FAIL {p}: {e}")
srv.shutdown()
sys.exit(1 if bad else 0)
