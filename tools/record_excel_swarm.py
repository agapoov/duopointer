#!/usr/bin/env python3
"""
Purposeful Multi-Agent Excel + Live Synced Charts Demo:
- Starts a tiny local HTTP server so both Chromium windows share origin & BroadcastChannel
- Window 1 (left, 600x610): Empty Excel sheet (Book1.xlsx)
- Window 2 (right, 600x610): Live synced charts that GROW in real time as agents fill cells!
- 6 structured AI agents (AI 01..AI 06) walk cleanly row-by-row down Columns A..F,
  clicking each empty cell to populate real XRD calibration numbers (no random circles!)
- 2 analyst AI agents (AI 07..AI 08) in Window 2 click chart toggles (Markers, Area Fill)
  and sweep the inspection crosshair across the growing curves!
"""
import http.server
import json
import os
import shutil
import socket
import socketserver
import subprocess
import threading
import time

PROJ = "/home/meowness/Documents/my_projects/duopointer"
COMP_BIN = f"{PROJ}/compositor/target/debug/duopointer-compositor"
SOCK = "/tmp/duopointer-gateway.sock"
FRAMES_DIR = "/tmp/duopointer-excel-frames"
MEDIA_DIR = f"{PROJ}/media"
PROF = "/tmp/duopointer-cr-excel-prof"
PORT = 18765

# Left Chromium window is at (24, 52), size 600x610.
# Chromium top chrome (~86px) + ribbon (34) + formula (30) + thead (26) => Row 1 center y ≈ 244, row height = 32px
# Columns: # (32px), A..E (5 cols ~101px each), F (62px)
COL_X = [105.0, 200.0, 295.0, 390.0, 485.0, 582.0]
COL_COLORS = ["#2563eb", "#dc2626", "#059669", "#9333ea", "#d97706", "#db2777"]
ROW0_Y = 244.0
ROW_H = 32.0


def send(sock: socket.socket, payload: dict) -> None:
    sock.sendall((json.dumps(payload) + "\n").encode("utf-8"))
    buf = b""
    while not buf.endswith(b"\n"):
        chunk = sock.recv(256)
        if not chunk:
            break
        buf += chunk


def glide(sock: socket.socket, aid: int, x0: float, y0: float, x1: float, y1: float, steps: int = 6) -> None:
    for i in range(1, steps + 1):
        t = i / steps
        send(sock, {"cmd": "move", "id": aid, "x": x0 + (x1 - x0) * t, "y": y0 + (y1 - y0) * t})
        time.sleep(0.022)


def excel_column_agent(col_idx: int, start_delay: float) -> None:
    aid = col_idx + 1
    x = COL_X[col_idx]
    y = ROW0_Y
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(SOCK)
    send(sock, {
        "cmd": "create_agent", "id": aid, "name": f"AI {aid:02d}",
        "color": COL_COLORS[col_idx], "x": x, "y": y - 24.0,
    })
    time.sleep(start_delay)

    cur_y = y - 24.0
    for r in range(14):
        target_y = ROW0_Y + r * ROW_H
        glide(sock, aid, x, cur_y, x, target_y, steps=5)
        cur_y = target_y
        # Clean deliberate click to fill cell
        send(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": True})
        time.sleep(0.06)
        send(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": False})
        time.sleep(0.11)

    send(sock, {"cmd": "remove_agent", "id": aid})
    sock.close()


def chart_analyst_agent(aid: int, name: str, color: str, actions: list) -> None:
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(SOCK)
    x0, y0 = actions[0][0], actions[0][1]
    send(sock, {"cmd": "create_agent", "id": aid, "name": name, "color": color, "x": x0, "y": y0})
    cur_x, cur_y = x0, y0
    for (tx, ty, do_click, pause) in actions:
        glide(sock, aid, cur_x, cur_y, tx, ty, steps=12)
        cur_x, cur_y = tx, ty
        if do_click:
            send(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": True})
            time.sleep(0.08)
            send(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": False})
        time.sleep(pause)
    send(sock, {"cmd": "remove_agent", "id": aid})
    sock.close()


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=f"{PROJ}/tests/origin-swarm", **kwargs)
    def log_message(self, format, *args):
        pass


def main() -> None:
    os.makedirs(MEDIA_DIR, exist_ok=True)
    for d in (FRAMES_DIR, PROF):
        if os.path.exists(d):
            shutil.rmtree(d)
        os.makedirs(d, exist_ok=True)

    socketserver.TCPServer.allow_reuse_address = True
    httpd = socketserver.TCPServer(("127.0.0.1", PORT), QuietHandler)
    srv_thread = threading.Thread(target=httpd.serve_forever, daemon=True)
    srv_thread.start()

    env = os.environ.copy()
    env.setdefault("DISPLAY", ":0.0")

    comp = subprocess.Popen(
        [COMP_BIN], env=env,
        stdout=subprocess.DEVNULL,
        stderr=open("/tmp/duopointer-excel.log", "w"),
    )
    time.sleep(1.3)

    cr_env = env.copy()
    cr_env["WAYLAND_DISPLAY"] = "duopointer-0"

    cr1 = subprocess.Popen(
        [
            "chromium", "--ozone-platform=wayland", "--disable-gpu", "--no-first-run",
            f"--user-data-dir={PROF}", "--window-size=600,610",
            f"http://127.0.0.1:{PORT}/excel_sheet.html",
        ],
        env=cr_env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(1.8)
    cr2 = subprocess.Popen(
        [
            "chromium", "--ozone-platform=wayland", "--disable-gpu", "--no-first-run",
            f"--user-data-dir={PROF}", "--new-window", "--window-size=600,610",
            f"http://127.0.0.1:{PORT}/excel_charts.html",
        ],
        env=cr_env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(3.5)

    ctrl = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    ctrl.connect(SOCK)
    send(ctrl, {"cmd": "record", "dir": FRAMES_DIR, "enabled": True})

    # Launch 6 structured Excel column agents (staggered slightly so motion looks organic & readable)
    threads = [
        threading.Thread(target=excel_column_agent, args=(c, c * 0.14))
        for c in range(6)
    ]
    # Launch 2 chart analyst agents in right window (x: 652..1252, y: 52..662)
    # Right window chip buttons: Markers ~(1130, 195), Area Fill ~(1195, 195); line chart ~(750..1180, 310)
    threads.append(threading.Thread(
        target=chart_analyst_agent,
        args=(7, "AI 07", "#0ea5e9", [
            (920, 310, False, 0.5),
            (1130, 196, True, 0.9),   # Click "Markers"
            (1195, 196, True, 0.9),   # Click "Area Fill"
            (960, 310, True, 1.0),    # Inspect peak on chart
        ]),
    ))
    threads.append(threading.Thread(
        target=chart_analyst_agent,
        args=(8, "AI 08", "#14b8a6", [
            (760, 320, True, 0.6),
            (880, 320, True, 0.7),
            (980, 320, True, 0.7),
            (1080, 320, True, 0.9),
        ]),
    ))

    for th in threads:
        th.start()

    time.sleep(2.8)
    send(ctrl, {"cmd": "screenshot", "path": f"{FRAMES_DIR}/hero.ppm"})
    for th in threads:
        th.join(timeout=8)

    time.sleep(0.3)
    send(ctrl, {"cmd": "record", "dir": FRAMES_DIR, "enabled": False})
    ctrl.close()

    for p in (cr2, cr1, comp):
        p.terminate()
        try:
            p.wait(timeout=2)
        except subprocess.TimeoutExpired:
            p.kill()
    httpd.shutdown()

    hero_ppm = f"{FRAMES_DIR}/hero.ppm"
    hero_png = f"{MEDIA_DIR}/duopointer-excel-swarm.png"
    if os.path.exists(hero_ppm):
        subprocess.run(["ffmpeg", "-y", "-i", hero_ppm, hero_png], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        print(f"[excel-swarm] saved screenshot: {hero_png}")

    mp4_path = f"{MEDIA_DIR}/duopointer-excel-swarm.mp4"
    gif_path = f"{MEDIA_DIR}/duopointer-excel-swarm.gif"
    frames = sorted(f for f in os.listdir(FRAMES_DIR) if f.startswith("frame_") and f.endswith(".ppm"))
    print(f"[excel-swarm] captured {len(frames)} frames")
    if frames:
        subprocess.run(
            ["ffmpeg", "-y", "-framerate", "14", "-i", f"{FRAMES_DIR}/frame_%05d.ppm",
             "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2",
             "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", mp4_path],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        subprocess.run(
            ["ffmpeg", "-y", "-framerate", "14", "-i", f"{FRAMES_DIR}/frame_%05d.ppm",
             "-vf", "fps=14,scale=960:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse",
             gif_path],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        print(f"[excel-swarm] saved video: {mp4_path}")
        print(f"[excel-swarm] saved gif:   {gif_path}")


if __name__ == "__main__":
    main()
