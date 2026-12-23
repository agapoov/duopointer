#!/usr/bin/env python3
"""
End-to-end visual demo & recorder for DuoPointer:
- Starts duopointer-compositor
- Launches 2 independent Wayland windows side-by-side (Window A & Window B)
- Spawns 8 colored AI agents (AI 01..AI 08) that simultaneously drag all 8 sliders
  across BOTH windows while keeping both windows ACTIVATED
- Saves crisp PNG screenshot, H.264 MP4 video, and GitHub-ready GIF into media/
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
DEMO_BIN = f"{PROJ}/compositor/target/debug/demo_window"
SOCK = "/tmp/duopointer-gateway.sock"
FRAMES_DIR = "/tmp/duopointer-record-frames"
MEDIA_DIR = f"{PROJ}/media"

# Window 1 is at (24, 52) size 600x610; Window 2 is at (652, 52) size 600x610
# Sliders inside each window are at local y = 120, 240, 360, 480 -> global y = 172, 292, 412, 532
AGENTS = [
    # Window A (x: 64..584)
    {"id": 1, "name": "AI 01", "color": "#3b82f6", "win_x": 24,  "y": 172, "phase": 0.0, "freq": 1.3},
    {"id": 2, "name": "AI 02", "color": "#10b981", "win_x": 24,  "y": 292, "phase": 1.4, "freq": 1.7},
    {"id": 3, "name": "AI 03", "color": "#a855f7", "win_x": 24,  "y": 412, "phase": 2.8, "freq": 1.1},
    {"id": 4, "name": "AI 04", "color": "#f59e0b", "win_x": 24,  "y": 532, "phase": 4.2, "freq": 1.5},
    # Window B (x: 692..1212)
    {"id": 5, "name": "AI 05", "color": "#ef4444", "win_x": 652, "y": 172, "phase": 0.7, "freq": 1.6},
    {"id": 6, "name": "AI 06", "color": "#06b6d4", "win_x": 652, "y": 292, "phase": 2.1, "freq": 1.2},
    {"id": 7, "name": "AI 07", "color": "#ec4899", "win_x": 652, "y": 412, "phase": 3.5, "freq": 1.8},
    {"id": 8, "name": "AI 08", "color": "#84cc16", "win_x": 652, "y": 532, "phase": 4.9, "freq": 1.4},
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
    if os.path.exists(FRAMES_DIR):
        shutil.rmtree(FRAMES_DIR)
    os.makedirs(FRAMES_DIR, exist_ok=True)

    env = os.environ.copy()
    env.setdefault("DISPLAY", ":0.0")

    comp = subprocess.Popen(
        [COMP_BIN, "--debug-dual-input"],
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=open("/tmp/duopointer-record.log", "w"),
    )
    time.sleep(1.2)

    client_env = env.copy()
    client_env["WAYLAND_DISPLAY"] = "duopointer-0"

    w1 = subprocess.Popen([DEMO_BIN, "Window A - AI Workspace (Dual-Activated)"], env=client_env)
    w2 = subprocess.Popen([DEMO_BIN, "Window B - AI Analytics (Dual-Activated)"], env=client_env)
    time.sleep(0.9)

    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(SOCK)

    # Spawn 8 agents on their respective sliders and press down simultaneously
    for a in AGENTS:
        x0 = a["win_x"] + 300.0
        send(sock, {"cmd": "create_agent", "id": a["id"], "name": a["name"], "color": a["color"], "x": x0, "y": a["y"]})
        send(sock, {"cmd": "move", "id": a["id"], "x": x0, "y": a["y"]})
        send(sock, {"cmd": "button", "id": a["id"], "button": "left", "pressed": True})

    # Start frame recording
    send(sock, {"cmd": "record", "dir": FRAMES_DIR, "enabled": True})

    t0 = time.monotonic()
    duration = 3.5
    screenshot_taken = False
    while time.monotonic() - t0 < duration:
        t = time.monotonic() - t0
        for a in AGENTS:
            # Smooth sinusoidal drag across each slider track
            pct = 0.5 + 0.42 * math.sin(t * a["freq"] * 2.0 + a["phase"])
            x = a["win_x"] + 45.0 + pct * 510.0
            y = a["y"] + 8.0 * math.cos(t * 3.0 + a["phase"])
            send(sock, {"cmd": "move", "id": a["id"], "x": x, "y": y})
        if not screenshot_taken and t > 1.6:
            send(sock, {"cmd": "screenshot", "path": f"{FRAMES_DIR}/hero.ppm"})
            screenshot_taken = True
        time.sleep(0.03)

    send(sock, {"cmd": "record", "dir": FRAMES_DIR, "enabled": False})
    for a in AGENTS:
        send(sock, {"cmd": "button", "id": a["id"], "button": "left", "pressed": False})
        send(sock, {"cmd": "remove_agent", "id": a["id"]})
    sock.close()

    time.sleep(0.2)
    for p in (w1, w2, comp):
        p.terminate()
        try:
            p.wait(timeout=2)
        except subprocess.TimeoutExpired:
            p.kill()

    # Convert hero screenshot to PNG
    hero_ppm = f"{FRAMES_DIR}/hero.ppm"
    hero_png = f"{MEDIA_DIR}/duopointer-8agents-dualwindow.png"
    if os.path.exists(hero_ppm):
        subprocess.run(["ffmpeg", "-y", "-i", hero_ppm, hero_png], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        print(f"[record] saved screenshot: {hero_png}")

    # Encode MP4 and GIF from recorded frames
    mp4_path = f"{MEDIA_DIR}/duopointer-8agents-dualwindow.mp4"
    gif_path = f"{MEDIA_DIR}/duopointer-8agents-dualwindow.gif"
    frames = sorted(f for f in os.listdir(FRAMES_DIR) if f.startswith("frame_") and f.endswith(".ppm"))
    print(f"[record] captured {len(frames)} frames")
    if frames:
        subprocess.run(
            ["ffmpeg", "-y", "-framerate", "15", "-i", f"{FRAMES_DIR}/frame_%05d.ppm",
             "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2",
             "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", mp4_path],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        subprocess.run(
            ["ffmpeg", "-y", "-framerate", "15", "-i", f"{FRAMES_DIR}/frame_%05d.ppm",
             "-vf", "fps=15,scale=960:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse",
             gif_path],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        print(f"[record] saved video: {mp4_path}")
        print(f"[record] saved gif:   {gif_path}")


if __name__ == "__main__":
    main()
