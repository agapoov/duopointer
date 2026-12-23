#!/usr/bin/env python3
"""
DuoPointer AI Agent Swarm Demo
Connects to /tmp/duopointer-gateway.sock and spawns N independent colored AI cursors
moving and clicking in parallel (inspired by multi-agent computer-use workflows).
"""
import json
import math
import socket
import sys
import time

SOCKET_PATH = "/tmp/duopointer-gateway.sock"

AGENTS = [
    {"id": 1, "name": "AI 01", "color": "#3b82f6", "cx": 300, "cy": 240, "rx": 140, "ry": 90, "speed": 1.4, "phase": 0.0},
    {"id": 2, "name": "AI 02", "color": "#ef4444", "cx": 640, "cy": 260, "rx": 160, "ry": 110, "speed": -1.1, "phase": 1.2},
    {"id": 3, "name": "AI 03", "color": "#10b981", "cx": 960, "cy": 280, "rx": 130, "ry": 120, "speed": 1.8, "phase": 2.4},
    {"id": 4, "name": "AI 04", "color": "#a855f7", "cx": 380, "cy": 480, "rx": 190, "ry": 85, "speed": -1.6, "phase": 3.6},
    {"id": 5, "name": "AI 05", "color": "#f59e0b", "cx": 760, "cy": 500, "rx": 150, "ry": 100, "speed": 1.2, "phase": 4.8},
    {"id": 6, "name": "AI 06", "color": "#ec4899", "cx": 560, "cy": 360, "rx": 240, "ry": 150, "speed": 0.9, "phase": 5.5},
]


def send_cmd(sock: socket.socket, payload: dict) -> None:
    line = json.dumps(payload) + "\n"
    sock.sendall(line.encode("utf-8"))
    # Drain one line reply
    buf = b""
    while not buf.endswith(b"\n"):
        chunk = sock.recv(256)
        if not chunk:
            break
        buf += chunk


def main() -> None:
    duration = float(sys.argv[1]) if len(sys.argv) > 1 else 20.0
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(SOCKET_PATH)
    print(f"[swarm] connected to {SOCKET_PATH}, spawning {len(AGENTS)} AI agents for {duration}s...")

    for a in AGENTS:
        send_cmd(sock, {
            "cmd": "create_agent",
            "id": a["id"],
            "name": a["name"],
            "color": a["color"],
            "x": a["cx"],
            "y": a["cy"],
        })

    t0 = time.monotonic()
    step = 0
    try:
        while time.monotonic() - t0 < duration:
            t = time.monotonic() - t0
            for a in AGENTS:
                ang = t * a["speed"] + a["phase"]
                x = a["cx"] + math.cos(ang) * a["rx"]
                y = a["cy"] + math.sin(ang * 1.5) * a["ry"]
                send_cmd(sock, {"cmd": "move", "id": a["id"], "x": x, "y": y})

                # Periodically simulate concurrent click/drag pulses
                if step % 60 == (a["id"] * 7) % 60:
                    send_cmd(sock, {"cmd": "button", "id": a["id"], "button": "left", "pressed": True})
                elif step % 60 == (a["id"] * 7 + 25) % 60:
                    send_cmd(sock, {"cmd": "button", "id": a["id"], "button": "left", "pressed": False})

            step += 1
            time.sleep(0.016)
    except KeyboardInterrupt:
        pass
    finally:
        for a in AGENTS:
            send_cmd(sock, {"cmd": "button", "id": a["id"], "button": "left", "pressed": False})
            send_cmd(sock, {"cmd": "remove_agent", "id": a["id"]})
        sock.close()
        print("[swarm] cleaned up agents.")


if __name__ == "__main__":
    main()
