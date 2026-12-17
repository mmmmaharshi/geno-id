import argparse
import functools
import http.server
import json
import os
import platform
import socketserver
import sys
import threading

from playwright.sync_api import sync_playwright

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PORT = 8765


class Handler(http.server.SimpleHTTPRequestHandler):
    extensions_map = {
        **http.server.SimpleHTTPRequestHandler.extensions_map,
        ".wasm": "application/wasm",
        ".js": "text/javascript",
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=["chromium", "firefox", "webkit"])
    parser.add_argument("--out", default="results/browser-matrix-local.json")
    parser.add_argument("--executable", default=os.environ.get("GENOID_BROWSER_EXECUTABLE", ""))
    parser.add_argument("--port", type=int, default=PORT)
    args = parser.parse_args()

    engines = [args.engine] if args.engine else ["chromium", "firefox", "webkit"]
    handler = functools.partial(Handler, directory=ROOT)
    socketserver.TCPServer.allow_reuse_address = True
    httpd = socketserver.TCPServer(("127.0.0.1", args.port), handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    results = []
    try:
        with sync_playwright() as p:
            for name in engines:
                entry = {"engine": name, "platform": platform.system()}
                browser = None
                try:
                    launch = {"headless": True}
                    if args.executable:
                        launch["executable_path"] = args.executable
                    browser = getattr(p, name).launch(**launch)
                    page = browser.new_page()
                    errors = []
                    page.on("pageerror", lambda e: errors.append(str(e)))
                    page.goto(f"http://127.0.0.1:{args.port}/results/browser-bench.html")
                    page.wait_for_function(
                        "window.__done === true || window.__error !== undefined",
                        timeout=180000,
                    )
                    data = page.evaluate(
                        "window.__results || { error: window.__error }"
                    )
                    entry.update(data or {})
                    entry["pageErrors"] = errors
                except Exception as e:
                    entry["error"] = str(e)
                finally:
                    if browser is not None:
                        browser.close()
                results.append(entry)
                print(json.dumps(entry, indent=2))
    finally:
        httpd.shutdown()
        httpd.server_close()

    out = args.out if os.path.isabs(args.out) else os.path.join(ROOT, args.out)
    os.makedirs(os.path.dirname(out), exist_ok=True)
    report = {
        "platform": platform.system(),
        "commit": os.environ.get("GITHUB_SHA", "local"),
        "results": results,
    }
    with open(out, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(f"wrote {out}")
    if any("error" in entry for entry in results):
        sys.exit(1)


if __name__ == "__main__":
    main()
