#!/usr/bin/env python3
"""Minimal mock media backend for the New4 Media Island demo.

Serves GET /state and GET /action?cmd=...&value=... on 127.0.0.1:18746
(override with MOCK_BACKEND_PORT). State lives in memory only.
"""
import json
import os
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

SINKS = ["alsa_output.pci-0000_00_1f.3.analog-stereo", "bluez_output.02_00_00_00_00_01.1", "alsa_output.pci-0000_01_00.1.hdmi-stereo"]
STATE = {
    "title": "Demo Track - YouTube", "artist": "Demo Artist", "status": "Playing",
    "position": 0.0, "length": 214.0, "volume": 55.0,
    "sink": SINKS[0], "sinks": SINKS, "art": "",
}
_t0 = time.monotonic()


def snapshot():
    global _t0
    now = time.monotonic()
    if STATE["status"] == "Playing":
        STATE["position"] = (STATE["position"] + now - _t0) % STATE["length"]
    _t0 = now
    return STATE


class Handler(BaseHTTPRequestHandler):
    def _send(self, body, code=200):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        u = urlparse(self.path)
        if u.path == "/state":
            return self._send(snapshot())
        if u.path == "/action":
            q = parse_qs(u.query)
            cmd, val = q.get("cmd", [""])[0], q.get("value", [""])[0]
            s = snapshot()
            if cmd == "play-pause":
                s["status"] = "Paused" if s["status"] == "Playing" else "Playing"
            elif cmd in ("next", "previous"):
                s["position"] = 0.0
            elif cmd == "seek" and val:
                s["position"] = max(0.0, min(float(val), s["length"]))
            elif cmd == "volume" and val:
                s["volume"] = max(0.0, min(float(val), 100.0))
            elif cmd == "mute":
                s["volume"] = 0.0 if s["volume"] > 0 else 50.0
            elif cmd == "sink" and val in SINKS:
                s["sink"] = val
            return self._send({"ok": True, "cmd": cmd})
        self._send({"error": "not found"}, 404)

    def log_message(self, *args):
        pass


if __name__ == "__main__":
    port = int(os.environ.get("MOCK_BACKEND_PORT", "18746"))
    print(f"mock backend on http://127.0.0.1:{port}")
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
