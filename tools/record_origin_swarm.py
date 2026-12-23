#!/usr/bin/env python3
"""
16-Agent OriginPro-style Scientific Swarm Demo across TWO real Chromium windows:
- Window 1 (left, 600x610): Interactive XRD Dataset Spreadsheet (table.html)
- Window 2 (right, 600x610): Live 4-Chart Scientific Plotter (charts.html)
- Spawns 16 independent Python sub-agent worker threads (AI 01..AI 16), each with
  its own Unix socket connection to /tmp/duopointer-gateway.sock, operating in parallel!
- Records crisp PNG, HD MP4, and GitHub-ready GIF into media/.
"""
import json
import math
import os
import shutil
import socket
import subprocess
import threading
import time

PROJ = "/home/meowness/Documents/my_projects/duopointer"
COMP_BIN = f"{PROJ}/compositor/target/debug/duopointer-compositor"
SOCK = "/tmp/duopointer-gateway.sock"
FRAMES_DIR = "/tmp/duopointer-origin-frames"
MEDIA_DIR = f"{PROJ}/media"
PROF1 = "/tmp/duopointer-cr-prof1"
PROF2 = "/tmp/duopointer-cr-prof2"

COLORS = [
    "#3b82f6", "#ef4444", "#10b981", "#a855f7",
    "#f59e0b", "#ec4899", "#06b6d4", "#84cc16",
    "#6366f1", "#f97316", "#14b8a6", "#e11d48",
    "#8b5cf6", "#0ea5e9", "#22c55e", "#eab308",
]

# 8 AI agents working on the left Chromium spreadsheet (x: 80..595, y: 220..620)
# 8 AI agents working on the right Chromium 4-chart plotter (x: 685..1225, y: 220..620)
AGENT_SPECS = []
for i in range(8):
    col_x = 130.0 + (i % 4) * 115.0
    row_y = 260.0 + (i // 4) * 180.0
    AGENT_SPECS.append({
        "id": i + 1, "name": f"AI {i+1:02d}", "color": COLORS[i],
        "cx": col_x, "cy": row_y, "rx": 52.0, "ry": 78.0,
        "speed": (1.2 + (i % 3) * 0.45) * (1 if i % 2 == 0 else -1),
        "phase": i * 0.85,
    })

# 2 agents per chart quadrant in right Chromium window (652..1252, 52..662)
CHART_CENTERS = [
    (800.0, 310.0), (800.0, 310.0),   # Graph 1
    (1100.0, 310.0), (1100.0, 310.0), # Graph 2
    (800.0, 535.0), (800.0, 535.0),   # Graph 3
    (1100.0, 535.0), (1100.0, 535.0), # Graph 4
]
for j in range(8):
    idx = 8 + j
    cx, cy = CHART_CENTERS[j]
    AGENT_SPECS.append({
        "id": idx + 1, "name": f"AI {idx+1:02d}", "color": COLORS[idx],
        "cx": cx, "cy": cy, "rx": 95.0, "ry": 65.0,
        "speed": (1.3 + (j % 4) * 0.35) * (1 if j % 2 == 0 else -1),
        "phase": j * 1.1 + 0.4,
    })


def send(sock: socket.socket, payload: dict) -> None:
    sock.sendall((json.dumps(payload) + "\n").encode("utf-8"))
    buf = b""
    while not buf.endswith(b"\n"):
        chunk = sock.recv(256)
        if not chunk:
            break
        buf += chunk


def agent_worker(spec: dict, stop_evt: threading.Event) -> None:
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(SOCK)
    send(sock, {
        "cmd": "create_agent", "id": spec["id"], "name": spec["name"],
        "color": spec["color"], "x": spec["cx"], "y": spec["cy"],
    })
    send(sock, {"cmd": "move", "id": spec["id"], "x": spec["cx"], "y": spec["cy"]})
    send(sock, {"cmd": "button", "id": spec["id"], "button": "left", "pressed": True})

    t0 = time.monotonic()
    while not stop_evt.is_set():
        t = time.monotonic() - t0
        ang = t * spec["speed"] * 1.6 + spec["phase"]
        x = spec["cx"] + math.cos(ang) * spec["rx"]
        y = spec["cy"] + math.sin(ang * 1.3) * spec["ry"]
        send(sock, {"cmd": "move", "id": spec["id"], "x": x, "y": y})
        time.sleep(0.03)

    send(sock, {"cmd": "button", "id": spec["id"], "button": "left", "pressed": False})
    send(sock, {"cmd": "remove_agent", "id": spec["id"]})
    sock.close()


def main() -> None:
    os.makedirs(MEDIA_DIR, exist_ok=True)
    for d in (FRAMES_DIR, PROF1, PROF2):
        if os.path.exists(d):
            shutil.rmtree(d)
        os.makedirs(d, exist_ok=True)

    env = os.environ.copy()
    env.setdefault("DISPLAY", ":0.0")

    comp = subprocess.Popen(
        [COMP_BIN],
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=open("/tmp/duopointer-origin.log", "w"),
    )
    time.sleep(1.3)

    cr_env = env.copy()
    cr_env["WAYLAND_DISPLAY"] = "duopointer-0"

    cr1 = subprocess.Popen(
        [
            "chromium", "--ozone-platform=wayland", "--disable-gpu", "--no-first-run",
            f"--user-data-dir={PROF1}", "--window-size=600,610",
            f"file://{PROJ}/tests/origin-swarm/table.html",
        ],
        env=cr_env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(1.5)
    cr2 = subprocess.Popen(
        [
            "chromium", "--ozone-platform=wayland", "--disable-gpu", "--no-first-run",
            f"--user-data-dir={PROF2}", "--window-size=600,610",
            f"file://{PROJ}/tests/origin-swarm/charts.html",
        ],
        env=cr_env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(4.0)

    ctrl = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    ctrl.connect(SOCK)

    stop_evt = threading.Event()
    threads = [threading.Thread(target=agent_worker, args=(s, stop_evt)) for s in AGENT_SPECS]
    for th in threads:
        th.start()

    time.sleep(0.4)
    send(ctrl, {"cmd": "record", "dir": FRAMES_DIR, "enabled": True})
    time.sleep(2.2)
    send(ctrl, {"cmd": "screenshot", "path": f"{FRAMES_DIR}/hero.ppm"})
    time.sleep(2.2)
    send(ctrl, {"cmd": "record", "dir": FRAMES_DIR, "enabled": False})

    stop_evt.set()
    for th in threads:
        th.join(timeout=3)
    ctrl.close()

    time.sleep(0.2)
    for p in (cr1, cr2, comp):
        p.terminate()
        try:
            p.wait(timeout=2)
        except subprocess.TimeoutExpired:
            p.kill()

    hero_ppm = f"{FRAMES_DIR}/hero.ppm"
    hero_png = f"{MEDIA_DIR}/duopointer-16agents-dualbrowser.png"
    if os.path.exists(hero_ppm):
        subprocess.run(["ffmpeg", "-y", "-i", hero_ppm, hero_png], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        print(f"[origin-swarm] saved screenshot: {hero_png}")

    mp4_path = f"{MEDIA_DIR}/duopointer-16agents-dualbrowser.mp4"
    gif_path = f"{MEDIA_DIR}/duopointer-16agents-dualbrowser.gif"
    frames = sorted(f for f in os.listdir(FRAMES_DIR) if f.startswith("frame_") and f.endswith(".ppm"))
    print(f"[origin-swarm] captured {len(frames)} frames")
    if frames:
        subprocess.run(
            ["ffmpeg", "-y", "-framerate", "15", "-i", f"{FRAMES_DIR}/frame_%05d.ppm",
             "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2",
             "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", mp4_path],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        subprocess.run(
            ["ffmpeg", "-y", "-framerate", "15", "-i", f"{FRAMES_DIR}/frame_%05d.ppm",
             "-vf", "fps=14,scale=960:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse",
             gif_path],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        print(f"[origin-swarm] saved video: {mp4_path}")
        print(f"[origin-swarm] saved gif:   {gif_path}")


if __name__ == "__main__":
    main()
