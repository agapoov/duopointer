#!/usr/bin/env python3
"""
Record a realistic 3-window AppSec / Pentest multi-agent demo inside duopointer-compositor:
  - Top-Left:    REAL Mozilla Firefox (Admin session on local AcmePay lab, proxied via mitmweb)
  - Bottom-Left: REAL Chromium (User B test session on local AcmePay lab, proxied via mitmweb)
  - Right:       REAL mitmweb (mitmproxy 12 live HTTP traffic inspector)

3 independent AI cursors (AI 01, AI 02, AI 03) operate all 3 windows simultaneously
with zero focus-stealing while real HTTP requests stream live into mitmweb.
"""

import glob
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
COMP_BIN = os.path.join(ROOT, "compositor", "target", "release", "duopointer-compositor")
LAB_SERVER = os.path.join(ROOT, "tests", "appsec-lab", "server.py")
SOCK_PATH = "/tmp/duopointer-gateway.sock"
OUT_DIR = os.path.join(ROOT, "media")
OUT_MP4 = os.path.join(OUT_DIR, "duopointer-appsec-demo.mp4")
OUT_GIF = os.path.join(OUT_DIR, "duopointer-appsec-demo.gif")
OUT_PNG = os.path.join(OUT_DIR, "duopointer-appsec-demo.png")


def send_cmd(sock: socket.socket, payload: dict):
    sock.sendall((json.dumps(payload) + "\n").encode("utf-8"))
    try:
        sock.recv(1024)
    except Exception:
        pass


def smooth_move(sock: socket.socket, cur_pos: dict, targets: dict, steps: int = 18, dt: float = 0.025):
    starts = {aid: cur_pos[aid] for aid in targets}
    for s in range(1, steps + 1):
        t = s / steps
        # ease-in-out
        e = t * t * (3.0 - 2.0 * t)
        for aid, (tx, ty) in targets.items():
            sx, sy = starts[aid]
            nx = sx + (tx - sx) * e
            ny = sy + (ty - sy) * e
            send_cmd(sock, {"cmd": "move", "id": aid, "x": nx, "y": ny})
            cur_pos[aid] = (nx, ny)
        time.sleep(dt)


def click_all(sock: socket.socket, ids: list[int], hold: float = 0.08):
    for aid in ids:
        send_cmd(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": True})
    time.sleep(hold)
    for aid in ids:
        send_cmd(sock, {"cmd": "button", "id": aid, "button": "left", "pressed": False})


def find_wayland_socket(timeout: float = 8.0) -> str:
    runtime = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
    deadline = time.time() + timeout
    while time.time() < deadline:
        matches = sorted(glob.glob(os.path.join(runtime, "duopointer-*")))
        for m in matches:
            if not m.endswith(".lock"):
                return os.path.basename(m)
        time.sleep(0.15)
    raise RuntimeError("duopointer Wayland socket did not appear")


def main():
    os.makedirs(OUT_DIR, exist_ok=True)
    frame_dir = tempfile.mkdtemp(prefix="dp-appsec-frames-")
    ff_prof = tempfile.mkdtemp(prefix="dp-appsec-ff-")
    cr_user_prof = tempfile.mkdtemp(prefix="dp-appsec-cr-user-")
    cr_mitm_prof = tempfile.mkdtemp(prefix="dp-appsec-cr-mitm-")

    procs = []
    try:
        # 1. Start local vulnerable AppSec lab server (127.0.0.1:8899)
        lab_proc = subprocess.Popen(
            [sys.executable, LAB_SERVER],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        procs.append(lab_proc)

        # 2. Start real mitmweb (proxy :8080, web UI :8081, token=demo, filter UI to /api/v1 lab traffic)
        mitm_proc = subprocess.Popen(
            [
                "mitmweb",
                "--no-web-open-browser",
                "--listen-host", "127.0.0.1",
                "--listen-port", "8080",
                "--web-host", "127.0.0.1",
                "--web-port", "8081",
                "--set", "view_filter=~u /api/v1/",
                "--set", "web_password=demo",
            ],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        procs.append(mitm_proc)
        time.sleep(1.5)

        # 3. Start duopointer-compositor with 1600x900 HD 3-window pentest tiling layout
        comp_env = os.environ.copy()
        comp_proc = subprocess.Popen(
            [COMP_BIN, "--output-size", "1600x900", "--layout", "pentest"],
            env=comp_env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        procs.append(comp_proc)

        wl_display = find_wayland_socket()
        print(f"[demo] WAYLAND_DISPLAY={wl_display}", flush=True)

        # Wait for gateway socket
        for _ in range(50):
            if os.path.exists(SOCK_PATH):
                break
            time.sleep(0.1)

        wl_env = os.environ.copy()
        wl_env["WAYLAND_DISPLAY"] = wl_display
        wl_env.pop("DISPLAY", None)

        # 4. Configure Firefox profile to proxy 127.0.0.1 through mitmweb (:8080) + software WebRender + hide bookmarks bar
        with open(os.path.join(ff_prof, "user.js"), "w") as f:
            f.write(
                'user_pref("gfx.webrender.software", true);\n'
                'user_pref("network.proxy.type", 1);\n'
                'user_pref("network.proxy.http", "127.0.0.1");\n'
                'user_pref("network.proxy.http_port", 8080);\n'
                'user_pref("network.proxy.allow_hijacking_localhost", true);\n'
                'user_pref("network.proxy.no_proxies_on", "");\n'
                'user_pref("browser.toolbars.bookmarks.visibility", "never");\n'
                'user_pref("browser.shell.checkDefaultBrowser", false);\n'
                'user_pref("browser.startup.homepage_override.mstone", "ignore");\n'
                'user_pref("datareporting.policy.firstRunURL", "");\n'
                'user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);\n'
                'user_pref("browser.tabs.inTitlebar", 0);\n'
            )

        # Window 1 (Top-Left): Real Mozilla Firefox — Admin Session (edge-to-edge 798x426)
        ff_env = wl_env.copy()
        ff_env["MOZ_ENABLE_WAYLAND"] = "1"
        ff_proc = subprocess.Popen(
            [
                "firefox",
                "--no-remote",
                "--profile", ff_prof,
                "--width", "798",
                "--height", "426",
                "http://127.0.0.1:8899/?role=admin",
            ],
            env=ff_env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        procs.append(ff_proc)
        time.sleep(3.2)

        # Window 2 (Bottom-Left): Real Chromium — User B Session (edge-to-edge 798x426)
        cr_user_proc = subprocess.Popen(
            [
                "chromium",
                "--ozone-platform=wayland",
                "--disable-gpu",
                "--no-first-run",
                "--no-default-browser-check",
                f"--user-data-dir={cr_user_prof}",
                "--proxy-server=http://127.0.0.1:8080",
                "--proxy-bypass-list=<-loopback>",
                "--window-size=798,426",
                "--app=http://127.0.0.1:8899/?role=user",
            ],
            env=wl_env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        procs.append(cr_user_proc)
        time.sleep(2.5)

        # Window 3 (Right): Real mitmweb Live Proxy UI (edge-to-edge 800x876)
        cr_mitm_proc = subprocess.Popen(
            [
                "chromium",
                "--ozone-platform=wayland",
                "--disable-gpu",
                "--no-first-run",
                "--no-default-browser-check",
                f"--user-data-dir={cr_mitm_prof}",
                "--window-size=800,876",
                "--app=http://127.0.0.1:8081/?token=demo",
            ],
            env=wl_env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        procs.append(cr_mitm_proc)
        time.sleep(3.0)

        # Connect to Agent Input Gateway
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.connect(SOCK_PATH)

        # Spawn 3 specialized AI agents with distinct colors
        cur_pos = {
            1: (200.0, 258.0),
            2: (220.0, 626.0),
            3: (1150.0, 232.0),
        }
        send_cmd(sock, {"cmd": "create_agent", "id": 1, "name": "ADMIN-AI", "color": "#38bdf8", "x": 200.0, "y": 258.0})
        send_cmd(sock, {"cmd": "create_agent", "id": 2, "name": "TESTER-AI", "color": "#fb7185", "x": 220.0, "y": 626.0})
        send_cmd(sock, {"cmd": "create_agent", "id": 3, "name": "PROXY-AI", "color": "#34d399", "x": 1150.0, "y": 232.0})
        time.sleep(0.4)

        # Start recording frames
        send_cmd(sock, {"cmd": "record", "dir": frame_dir, "enabled": True})
        time.sleep(0.3)

        # Step 1: Simultaneously trigger Admin Invoice #1042 (Firefox) + User B IDOR Check Invoice #1042 (Chromium)
        smooth_move(sock, cur_pos, {
            1: (200.0, 258.0),   # Firefox Admin: Invoice #1042
            2: (220.0, 626.0),   # Chromium User B: Check Invoice #1042 (IDOR)
            3: (1150.0, 232.0),  # mitmweb: hover top API flow
        }, steps=18)
        click_all(sock, [1, 2])
        time.sleep(0.8)

        # Step 2: PROXY-AI clicks the captured IDOR flow in mitmweb while ADMIN-AI checks Payout Queue & TESTER-AI checks Admin Users (403)
        smooth_move(sock, cur_pos, {
            1: (590.0, 258.0),   # Firefox Admin: Payout Queue
            2: (640.0, 626.0),   # Chromium User B: Check Admin Users (403)
            3: (1150.0, 260.0),  # mitmweb: click captured /api/v1/invoices/1042 flow (IDOR!)
        }, steps=20)
        click_all(sock, [1, 2, 3])
        time.sleep(0.9)

        # Step 3: PROXY-AI clicks Response tab in mitmweb while TESTER-AI triggers Redeem VIP500 (1st) & ADMIN-AI checks Admin Users
        smooth_move(sock, cur_pos, {
            1: (200.0, 294.0),   # Firefox Admin: Admin Users
            2: (220.0, 662.0),   # Chromium User B: Redeem VIP500 (1st -> $600)
            3: (1440.0, 206.0),  # mitmweb: click Response tab to inspect JSON body
        }, steps=18)
        click_all(sock, [1, 2, 3])
        time.sleep(0.9)

        # Step 4: TESTER-AI triggers Redeem VIP500 again (repeat credit $600 -> $1100!), ADMIN-AI checks Audit Log, PROXY-AI selects POST /coupons/redeem flow
        smooth_move(sock, cur_pos, {
            1: (590.0, 294.0),   # Firefox Admin: Audit Log
            2: (220.0, 662.0),   # Chromium User B: Redeem VIP500 (2nd -> finding!)
            3: (1080.0, 326.0),  # mitmweb: click newly captured POST /api/v1/coupons/redeem flow
        }, steps=18)
        click_all(sock, [1, 2, 3])
        time.sleep(0.9)

        # Step 5: TESTER-AI checks Payout Queue (BAC leak), ADMIN-AI re-checks Invoice #1042, PROXY-AI clicks latest flow
        smooth_move(sock, cur_pos, {
            1: (200.0, 258.0),   # Firefox Admin: Invoice #1042
            2: (640.0, 662.0),   # Chromium User B: Check Payout Queue (BAC)
            3: (1080.0, 360.0),  # mitmweb: click latest captured flow (Response tab stays open!)
        }, steps=18)
        click_all(sock, [1, 2, 3])
        time.sleep(1.0)

        # Stop recording
        send_cmd(sock, {"cmd": "record", "dir": frame_dir, "enabled": False})
        time.sleep(0.3)
        sock.close()

        frames = sorted(glob.glob(os.path.join(frame_dir, "frame_*.ppm")))
        print(f"[demo] captured {len(frames)} frames", flush=True)
        if len(frames) < 5:
            raise RuntimeError(f"Too few frames captured: {len(frames)}")

        # Encode crisp 1600x900 HD MP4 + 1200x675 GIF
        subprocess.run(
            [
                "ffmpeg", "-y",
                "-framerate", "15",
                "-i", os.path.join(frame_dir, "frame_%05d.ppm"),
                "-vf", "crop=1600:900:0:0,format=yuv420p",
                "-c:v", "libx264", "-preset", "medium", "-crf", "20",
                OUT_MP4,
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        subprocess.run(
            [
                "ffmpeg", "-y",
                "-i", OUT_MP4,
                "-vf", "fps=12,scale=1120:-1:flags=lanczos,split[s0][s1];[s0]palettegen=max_colors=128[p];[s1][p]paletteuse=dither=bayer",
                OUT_GIF,
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        print(f"[demo] DONE: {OUT_MP4}, {OUT_GIF}, {OUT_PNG}", flush=True)
    finally:
        for p in reversed(procs):
            try:
                p.terminate()
                p.wait(timeout=3)
            except Exception:
                try:
                    p.kill()
                except Exception:
                    pass
        for d in (frame_dir, ff_prof, cr_user_prof, cr_mitm_prof):
            shutil.rmtree(d, ignore_errors=True)


if __name__ == "__main__":
    main()
