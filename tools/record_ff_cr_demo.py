#!/usr/bin/env python3
"""
Side-by-Side REAL FIREFOX + REAL CHROMIUM Multi-Cursor Showcase:
- Left Window (600x610): REAL Mozilla Firefox (MOZ_ENABLE_WAYLAND=1, software WebRender)
- Right Window (600x610): REAL Chromium (--ozone-platform=wayland)
- 6 AI agents work SIMULTANEOUSLY across BOTH browsers (impossible with 1 mouse!):
    Firefox:  AI 01 drags [AUTH FIX] TODO->DONE, AI 02 drags [API TEST] TODO->DONE, AI 03 draws neon curve
    Chromium: AI 04 drags [BUILD CI] TODO->DONE, AI 05 drags [DEPLOY]   TODO->DONE, AI 06 draws neon wave
  Both browsers remain FOCUSED simultaneously!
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
FRAMES_DIR = "/tmp/duopointer-ffcr-frames"
MEDIA_DIR = f"{PROJ}/media"
FF_PROF = "/tmp/duopointer-ff-arena-prof"
CR_PROF = "/tmp/duopointer-cr-arena-prof"


def send(sock: socket.socket, payload: dict) -> None:
    sock.sendall((json.dumps(payload) + "\n").encode("utf-8"))
    buf = b""
    while not buf.endswith(b"\n"):
        chunk = sock.recv(256)
        if not chunk:
            break
        buf += chunk


def drag_worker(aid: int, name: str, color: str, x0: float, y0: float, x1: float, y1: float, delay: float) -> None:
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(SOCK)
    send(sock, {"cmd": "create_agent", "id": aid, "name": name, "color": color, "x": x0, "y": y0})
    send(sock, {"cmd": "move", "id": aid, "x": x0, "y": y0})
    time.sleep(delay)
    send(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": True})
    steps = 45
    for i in range(1, steps + 1):
        t = i / steps
        # Smooth ease-in-out
        e = t * t * (3.0 - 2.0 * t)
        x = x0 + (x1 - x0) * e
        y = y0 + (y1 - y0) * e + math.sin(t * math.pi) * 18.0 * (1 if aid % 2 == 0 else -1)
        send(sock, {"cmd": "move", "id": aid, "x": x, "y": y})
        time.sleep(0.055)
    time.sleep(0.4)
    send(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": False})
    sock.close()


def draw_worker(aid: int, name: str, color: str, x_start: float, x_end: float, y_mid: float) -> None:
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(SOCK)
    send(sock, {"cmd": "create_agent", "id": aid, "name": name, "color": color, "x": x_start, "y": y_mid})
    send(sock, {"cmd": "move", "id": aid, "x": x_start, "y": y_mid})
    time.sleep(0.25)
    send(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": True})
    steps = 55
    for i in range(1, steps + 1):
        t = i / steps
        x = x_start + (x_end - x_start) * t
        y = y_mid + math.sin(t * math.pi * 3.0) * 42.0
        send(sock, {"cmd": "move", "id": aid, "x": x, "y": y})
        time.sleep(0.048)
    time.sleep(0.3)
    send(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": False})
    sock.close()


def main() -> None:
    os.makedirs(MEDIA_DIR, exist_ok=True)
    for d in (FRAMES_DIR, FF_PROF, CR_PROF):
        if os.path.exists(d):
            shutil.rmtree(d)
        os.makedirs(d, exist_ok=True)

    # Configure Firefox software WebRender so it renders cleanly to wl_shm
    with open(f"{FF_PROF}/user.js", "w") as f:
        f.write('user_pref("gfx.webrender.software", true);\n')
        f.write('user_pref("browser.toolbars.bookmarks.visibility", "never");\n')
        f.write('user_pref("browser.shell.checkDefaultBrowser", false);\n')
        f.write('user_pref("datareporting.policy.firstRunURL", "");\n')
        f.write('user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);\n')

    env = os.environ.copy()
    env.setdefault("DISPLAY", ":0.0")

    comp = subprocess.Popen(
        [COMP_BIN], env=env,
        stdout=subprocess.DEVNULL,
        stderr=open("/tmp/duopointer-ffcr.log", "w"),
    )
    time.sleep(1.3)

    w_env = env.copy()
    w_env["WAYLAND_DISPLAY"] = "duopointer-0"

    ff_env = w_env.copy()
    ff_env["MOZ_ENABLE_WAYLAND"] = "1"
    ff_env["GDK_BACKEND"] = "wayland"

    url_ff = f"file://{PROJ}/tests/firefox-chromium-arena/index.html?browser=MOZILLA%20FIREFOX"
    url_cr = f"file://{PROJ}/tests/firefox-chromium-arena/index.html?browser=CHROMIUM"

    ff = subprocess.Popen(
        ["firefox", "--no-remote", "--profile", FF_PROF, "--width", "622", "--height", "646", url_ff],
        env=ff_env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(2.5)
    cr = subprocess.Popen(
        [
            "chromium", "--ozone-platform=wayland", "--disable-gpu", "--no-first-run",
            f"--user-data-dir={CR_PROF}", "--window-size=622,646", url_cr,
        ],
        env=w_env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    time.sleep(4.5)

    ctrl = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    ctrl.connect(SOCK)
    send(ctrl, {"cmd": "record", "dir": FRAMES_DIR, "enabled": True})

    # Edge-to-edge 50/50 split: Firefox at (12, 36) 622x646, Chromium at (646, 36) 622x646
    threads = [
        # Firefox (left)
        threading.Thread(target=drag_worker, args=(1, "AI 01", "#3b82f6", 125, 329, 445, 320, 0.15)),
        threading.Thread(target=drag_worker, args=(2, "AI 02", "#ef4444", 125, 414, 445, 420, 0.25)),
        threading.Thread(target=draw_worker, args=(3, "AI 03", "#10b981", 65, 575, 575)),
        # Chromium (right)
        threading.Thread(target=drag_worker, args=(4, "AI 04", "#a855f7", 755, 274, 1085, 270, 0.15)),
        threading.Thread(target=drag_worker, args=(5, "AI 05", "#f59e0b", 755, 359, 1085, 370, 0.25)),
        threading.Thread(target=draw_worker, args=(6, "AI 06", "#ec4899", 700, 1210, 565)),
    ]

    for th in threads:
        th.start()

    time.sleep(1.8)
    send(ctrl, {"cmd": "screenshot", "path": f"{FRAMES_DIR}/hero.ppm"})
    for th in threads:
        th.join(timeout=8)

    time.sleep(0.3)
    send(ctrl, {"cmd": "record", "dir": FRAMES_DIR, "enabled": False})
    ctrl.close()

    for p in (ff, cr, comp):
        p.terminate()
        try:
            p.wait(timeout=2)
        except subprocess.TimeoutExpired:
            p.kill()

    hero_ppm = f"{FRAMES_DIR}/hero.ppm"
    hero_png = f"{MEDIA_DIR}/duopointer-firefox-chromium.png"
    if os.path.exists(hero_ppm):
        subprocess.run(["ffmpeg", "-y", "-i", hero_ppm, "-vf", "crop=1280:720:0:0", hero_png], check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        print(f"[ff-cr] saved screenshot: {hero_png}")

    mp4_path = f"{MEDIA_DIR}/duopointer-firefox-chromium.mp4"
    gif_path = f"{MEDIA_DIR}/duopointer-firefox-chromium.gif"
    frames = sorted(f for f in os.listdir(FRAMES_DIR) if f.startswith("frame_") and f.endswith(".ppm"))
    print(f"[ff-cr] captured {len(frames)} frames")
    if frames:
        subprocess.run(
            ["ffmpeg", "-y", "-framerate", "14", "-i", f"{FRAMES_DIR}/frame_%05d.ppm",
             "-vf", "crop=1280:720:0:0",
             "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", mp4_path],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        subprocess.run(
            ["ffmpeg", "-y", "-framerate", "14", "-i", f"{FRAMES_DIR}/frame_%05d.ppm",
             "-vf", "crop=1280:720:0:0,fps=14,scale=960:-1:flags=lanczos,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse",
             gif_path],
            check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        print(f"[ff-cr] saved video: {mp4_path}")
        print(f"[ff-cr] saved gif:   {gif_path}")


if __name__ == "__main__":
    main()
