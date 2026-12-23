#!/usr/bin/env python3
"""
Full-width Chromium showcase recorder for DuoPointer:
- Runs duopointer-compositor with --win-size 1230x630
- Launches unmodified Chromium (--ozone-platform=wayland) with tests/web-testbed/index.html
- Spawns 6 AI agents:
    AI 01..AI 04 simultaneously drag all 4 HTML5 sliders (Channel 1..4)
    AI 05..AI 06 simultaneously drag Node A and Node B in the drag canvas
- Records crisp PNG screenshot, H.264 MP4 video, and GitHub-ready GIF into media/
"""
import json
import math
import os
import shutil
import socket
import subprocess
import time

PROJ = "/home/meowness/Documents/my_projects/duopointer"
COMP_BIN = f"{PROJ}/compositor/target/debug/duopointer-compositor"
SOCK = "/tmp/duopointer-gateway.sock"
FRAMES_DIR = "/tmp/duopointer-browser-frames"
MEDIA_DIR = f"{PROJ}/media"
PROFILE_DIR = "/tmp/duopointer-cr-profile-demo"

# Window placed at (24, 46) size 1230x630.
# Chromium chrome (~88px) + page header (~44px) + panel padding + h2 (~34px) =>
# Left panel (x: 48..455): 4 slider tracks at approx y = 266, 344, 422, 500
# Middle panel (x: 495..885): Node A starts around (574, 285), Node B around (710, 285)
SLIDER_AGENTS = [
    {"id": 1, "name": "AI 01", "color": "#3b82f6", "x0": 240.0, "y": 284.0, "phase": 0.2, "freq": 1.4},
    {"id": 2, "name": "AI 02", "color": "#ef4444", "x0": 240.0, "y": 358.0, "phase": 1.8, "freq": 1.7},
    {"id": 3, "name": "AI 03", "color": "#10b981", "x0": 240.0, "y": 430.0, "phase": 3.3, "freq": 1.2},
    {"id": 4, "name": "AI 04", "color": "#a855f7", "x0": 240.0, "y": 502.0, "phase": 4.7, "freq": 1.6},
]

NODE_AGENTS = [
    {"id": 5, "name": "AI 05", "color": "#f59e0b", "x0": 565.0, "y0": 290.0, "rx": 60.0, "ry": 75.0, "phase": 0.0, "freq": 1.3},
    {"id": 6, "name": "AI 06", "color": "#ec4899", "x0": 700.0, "y0": 290.0, "rx": 65.0, "ry": 85.0, "phase": 2.2, "freq": -1.5},
]


def send(sock: socket.socket, payload: dict) -> None:
    sock.sendall((json.dumps(payload) + "\n").encode("utf-8"))
    buf = b""
    while not buf.endswith(b"\n"):
        chunk = sock.recv(256)
        if not chunk:
            break
        buf += chunk


def main() -> None:
    os.makedirs(MEDIA_DIR, exist_ok=True)
    for d in (FRAMES_DIR, PROFILE_DIR):
        if os.path.exists(d):
            shutil.rmtree(d)
        os.makedirs(d, exist_ok=True)

    env = os.environ.copy()
    env.setdefault("DISPLAY", ":0.0")

    comp = subprocess.Popen(
        [COMP_BIN, "--win-size", "1230x630", "--debug-dual-input"],
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=open("/tmp/duopointer-browser-rec.log", "w"),
    )
    time.sleep(1.3)

    cr_env = env.copy()
    cr_env["WAYLAND_DISPLAY"] = "duopointer-0"
    cr = subprocess.Popen(
        [
            "chromium",
            "--ozone-platform=wayland",
            "--disable-gpu",
            "--no-first-run",
            f"--user-data-dir={PROFILE_DIR}",
            "--window-size=1230,630",
            f"file://{PROJ}/tests/web-testbed/index.html",
        ],
        env=cr_env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    time.sleep(4.2)

    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(SOCK)

    # Spawn all 6 agents and press down on their sliders / draggable nodes
    for a in SLIDER_AGENTS:
        send(sock, {"cmd": "create_agent", "id": a["id"], "name": a["name"], "color": a["color"], "x": a["x0"], "y": a["y"]})
        send(sock, {"cmd": "move", "id": a["id"], "x": a["x0"], "y": a["y"]})
        send(sock, {"cmd": "button", "id": a["id"], "button": "left", "pressed": True})

    for a in NODE_AGENTS:
        send(sock, {"cmd": "create_agent", "id": a["id"], "name": a["name"], "color": a["color"], "x": a["x0"], "y": a["y0"]})
        send(sock, {"cmd": "move", "id": a["id"], "x": a["x0"], "y": a["y0"]})
        send(sock, {"cmd": "button", "id": a["id"], "button": "left", "pressed": True})

    send(sock, {"cmd": "record", "dir": FRAMES_DIR, "enabled": True})

    t0 = time.monotonic()
    duration = 4.0
    screenshot_taken = False
    while time.monotonic() - t0 < duration:
        t = time.monotonic() - t0
        for a in SLIDER_AGENTS:
            pct = 0.5 + 0.44 * math.sin(t * a["freq"] * 2.0 + a["phase"])
            x = 70.0 + pct * 340.0
            send(sock, {"cmd": "move", "id": a["id"], "x": x, "y": a["y"]})
        for a in NODE_AGENTS:
            x = a["x0"] + math.cos(t * a["freq"] * 1.8 + a["phase"]) * a["rx"]
            y = a["y0"] + 110.0 + math.sin(t * a["freq"] * 1.8 + a["phase"]) * a["ry"]
            send(sock, {"cmd": "move", "id": a["id"], "x": x, "y": y})

        if not screenshot_taken and t > 2.0:
            send(sock, {"cmd": "screenshot", "path": f"{FRAMES_DIR}/hero.ppm"})
            screenshot_taken = True
        time.sleep(0.035)

    send(sock, {"cmd": "record", "dir": FRAMES_DIR, "enabled": False})
    for a in SLIDER_AGENTS + NODE_AGENTS:
        send(sock, {"cmd": "button", "id": a["id"], "button": "left", "pressed": False})
        send(sock, {"cmd": "remove_agent", "id": a["id"]})
    sock.close()

    time.sleep(0.2)
    for p in (cr, comp):
        p.terminate()
        try:
            p.wait(timeout=2)
        except subprocess.TimeoutExpired:
            p.kill()

    hero_ppm = f"{FRAMES_DIR}/hero.ppm"
    hero_png = f"{MEDIA_DIR}/duopointer-browser-testbed.png"
    if os.path.exists(hero_ppm):
        subprocess.run(["ffmpeg", "-y", "-i", hero_ppm, hero_png], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        print(f"[browser-record] saved screenshot: {hero_png}")

    mp4_path = f"{MEDIA_DIR}/duopointer-browser-testbed.mp4"
    gif_path = f"{MEDIA_DIR}/duopointer-browser-testbed.gif"
    frames = sorted(f for f in os.listdir(FRAMES_DIR) if f.startswith("frame_") and f.endswith(".ppm"))
    print(f"[browser-record] captured {len(frames)} frames")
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
        print(f"[browser-record] saved video: {mp4_path}")
        print(f"[browser-record] saved gif:   {gif_path}")


if __name__ == "__main__":
    main()
