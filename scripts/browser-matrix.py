import functools
import http.server
import json
import os
import socketserver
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
    handler = functools.partial(Handler, directory=ROOT)
    httpd = socketserver.TCPServer(("127.0.0.1", PORT), handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    results = []
    try:
        with sync_playwright() as p:
            for name in ["chromium", "firefox", "webkit"]:
                entry = {"engine": name}
                browser = None
                try:
                    browser = getattr(p, name).launch(headless=True)
                    page = browser.new_page()
                    errors = []
                    page.on("pageerror", lambda e: errors.append(str(e)))
                    page.goto(f"http://127.0.0.1:{PORT}/results/browser-bench.html")
                    page.wait_for_function(
                        "window.__done === true || window.__error !== undefined",
                        timeout=180000,
                    )
                    data = page.evaluate(
                        "window.__results || { error: window.__error }"
                    )
                    entry.update(data or {})
                    entry["pageErrors"] = errors
                except Exception as e:  # keep the other engines
                    entry["error"] = str(e)
                finally:
                    if browser is not None:
                        browser.close()
                results.append(entry)
                print(json.dumps(entry, indent=2))
    finally:
        httpd.shutdown()
    out = {"platform": "windows", "results": results}
    path = os.path.join(ROOT, "results", "browser-matrix-local.json")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(out, f, indent=2)
    print(f"wrote {path}")


if __name__ == "__main__":
    main()
