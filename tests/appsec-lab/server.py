#!/usr/bin/env python3
"""
Local-only AppSec RBAC & concurrency testbed for DuoPointer multi-browser + mitmweb demo.
Strictly bound to 127.0.0.1:8899 (no external network access).
"""

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

STATE_LOCK = threading.Lock()
USER_BALANCE = 100
COUPON_REDEEMS = 0

HTML_TEMPLATE = """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{page_title}</title>
<style>
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{
    font-family: 'Inter', -apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif;
    background: #0d1117;
    color: #e6edf3;
    padding: 10px 12px;
    font-size: 12px;
    overflow: hidden;
  }}
  .topbar {{
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: 8px;
    border-bottom: 1px solid #21262d;
    margin-bottom: 8px;
  }}
  .brand {{
    font-weight: 700;
    font-size: 13px;
    letter-spacing: 0.3px;
    display: flex;
    align-items: center;
    gap: 8px;
  }}
  .badge {{
    font-family: ui-monospace, monospace;
    font-size: 10px;
    font-weight: 700;
    padding: 2px 7px;
    border-radius: 999px;
    background: {badge_bg};
    color: {badge_fg};
    border: 1px solid {badge_border};
  }}
  .meta {{
    font-family: ui-monospace, monospace;
    font-size: 10.5px;
    color: #8b949e;
  }}
  .grid {{
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    margin-bottom: 8px;
  }}
  button {{
    background: #161b22;
    color: #e6edf3;
    border: 1px solid #30363d;
    border-radius: 6px;
    padding: 7px 9px;
    font-size: 11px;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    transition: background 0.12s, border-color 0.12s;
  }}
  button:hover {{
    background: #1f2937;
    border-color: {accent};
  }}
  button.active {{
    border-color: {accent};
    background: #1c2433;
  }}
  .method {{
    font-family: ui-monospace, monospace;
    font-size: 9.5px;
    padding: 1px 5px;
    border-radius: 4px;
    background: #21262d;
    color: {accent};
  }}
  .panel {{
    background: #090d13;
    border: 1px solid #21262d;
    border-radius: 6px;
    padding: 8px 10px;
    height: 185px;
    overflow: hidden;
  }}
  .panel-hdr {{
    display: flex;
    justify-content: space-between;
    font-family: ui-monospace, monospace;
    font-size: 10.5px;
    color: #8b949e;
    margin-bottom: 5px;
    padding-bottom: 4px;
    border-bottom: 1px solid #1b2028;
  }}
  .status-ok {{ color: #3fb950; font-weight: 700; }}
  .status-warn {{ color: #f85149; font-weight: 700; }}
  pre {{
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 10.5px;
    line-height: 1.38;
    color: #c9d1d9;
    white-space: pre-wrap;
    word-break: break-word;
  }}
</style>
</head>
<body>
  <div class="topbar">
    <div class="brand">
      <span>AcmePay Lab</span>
      <span class="badge">{role_badge}</span>
    </div>
    <div class="meta" id="balance">{meta_text}</div>
  </div>

  <div class="grid">
    {buttons_html}
  </div>

  <div class="panel">
    <div class="panel-hdr">
      <span id="req-line">Ready — proxied via 127.0.0.1:8080 (mitmweb)</span>
      <span id="resp-status" class="status-ok">IDLE</span>
    </div>
    <pre id="resp-body">{{ "session": "{session_name}", "role": "{role}", "proxy": "127.0.0.1:8080" }}</pre>
  </div>

<script>
async function callApi(btn, method, path, bodyObj) {{
  document.querySelectorAll('button').forEach(b => b.classList.remove('active'));
  btn.classList.add('active');
  document.getElementById('req-line').textContent = method + ' ' + path;
  const opts = {{ method, headers: {{ 'X-Session-Role': '{role}' }} }};
  if (bodyObj) {{
    opts.headers['Content-Type'] = 'application/json';
    opts.body = JSON.stringify(bodyObj);
  }}
  try {{
    const res = await fetch(path, opts);
    const data = await res.json();
    const st = document.getElementById('resp-status');
    st.textContent = res.status + ' ' + (res.status === 200 ? 'OK' : 'FORBIDDEN');
    st.className = (res.status === 200 && data.finding) || res.status === 403 ? 'status-warn' : 'status-ok';
    document.getElementById('resp-body').textContent = JSON.stringify(data, null, 2);
    if (data.balance !== undefined) {{
      document.getElementById('balance').textContent = 'user_b@acmepay.local · Balance: $' + data.balance;
    }}
  }} catch (e) {{
    document.getElementById('resp-body').textContent = String(e);
  }}
}}
</script>
</body>
</html>
"""


class AppSecLabHandler(BaseHTTPRequestHandler):
    def log_message(self, format, *args):
        pass

    def _send_json(self, code: int, payload: dict):
        body = json.dumps(payload).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        parsed = urlparse(self.path)
        qs = parse_qs(parsed.query)
        role_hdr = self.headers.get("X-Session-Role", "")
        cookie = self.headers.get("Cookie", "")

        if parsed.path == "/favicon.ico":
            self.send_response(204)
            self.end_headers()
            return

        if parsed.path == "/":
            role = qs.get("role", ["admin"])[0]
            if role == "admin":
                buttons = """
    <button id="btn-1" onclick="callApi(this,'GET','/api/v1/invoices/1042')"><span>Invoice #1042</span><span class="method">GET</span></button>
    <button id="btn-2" onclick="callApi(this,'GET','/api/v1/payouts?limit=5')"><span>Payout Queue</span><span class="method">GET</span></button>
    <button id="btn-3" onclick="callApi(this,'GET','/api/v1/admin/users')"><span>Admin Users</span><span class="method">GET</span></button>
    <button id="btn-4" onclick="callApi(this,'GET','/api/v1/audit/recent')"><span>Audit Log</span><span class="method">GET</span></button>
"""
                html = HTML_TEMPLATE.format(
                    page_title="AcmePay — Admin Session (Firefox)",
                    role_badge="ADMIN SESSION",
                    badge_bg="#0c2d48",
                    badge_fg="#38bdf8",
                    badge_border="#0284c7",
                    accent="#38bdf8",
                    meta_text="admin@acmepay.local · Cookie: adm_9f8a2c",
                    buttons_html=buttons,
                    session_name="adm_9f8a2c",
                    role="admin",
                )
                sess_cookie = "session=adm_9f8a2c; Path=/"
            else:
                buttons = """
    <button id="btn-1" onclick="callApi(this,'GET','/api/v1/invoices/1042')"><span>Check Invoice #1042</span><span class="method">IDOR</span></button>
    <button id="btn-2" onclick="callApi(this,'GET','/api/v1/admin/users')"><span>Check Admin Users</span><span class="method">RBAC</span></button>
    <button id="btn-3" onclick="callApi(this,'POST','/api/v1/coupons/redeem',{code:'VIP500'})"><span>Redeem VIP500</span><span class="method">RACE</span></button>
    <button id="btn-4" onclick="callApi(this,'GET','/api/v1/payouts?limit=5')"><span>Check Payout Queue</span><span class="method">BAC</span></button>
"""
                html = HTML_TEMPLATE.format(
                    page_title="AcmePay — Standard User (Chromium)",
                    role_badge="USER B · TEST SESSION",
                    badge_bg="#3b0d1a",
                    badge_fg="#fb7185",
                    badge_border="#e11d48",
                    accent="#fb7185",
                    meta_text=f"user_b@acmepay.local · Balance: ${USER_BALANCE}",
                    buttons_html=buttons,
                    session_name="usr_3b1e7d",
                    role="user",
                )
                sess_cookie = "session=usr_3b1e7d; Path=/"

            data = html.encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Set-Cookie", sess_cookie)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return

        is_admin = role_hdr == "admin" or "adm_9f8a2c" in cookie

        if parsed.path == "/api/v1/invoices/1042":
            # Intentional lab IDOR: missing ownership check
            payload = {
                "invoice_id": 1042,
                "owner": "admin@acmepay.local",
                "amount_usd": 42500,
                "iban": "DE89 3704 0044 0532 0130 00",
                "status": "APPROVED",
            }
            if not is_admin:
                payload["finding"] = "IDOR: missing owner check on /invoices/{id}"
            self._send_json(200, payload)
            return

        if parsed.path == "/api/v1/admin/users":
            if not is_admin:
                self._send_json(
                    403,
                    {
                        "error": "Forbidden",
                        "required_role": "admin",
                        "caller_role": "user",
                    },
                )
            else:
                self._send_json(
                    200,
                    {
                        "users": [
                            {"id": 1, "email": "admin@acmepay.local", "role": "admin"},
                            {"id": 2, "email": "user_b@acmepay.local", "role": "user"},
                        ]
                    },
                )
            return

        if parsed.path == "/api/v1/payouts":
            payload = {
                "pending_count": 3,
                "total_usd": 128400,
                "next_batch": "2026-12-24T06:00:00Z",
            }
            if not is_admin:
                payload["finding"] = "BAC: missing role guard on /api/v1/payouts"
            self._send_json(200, payload)
            return

        if parsed.path == "/api/v1/audit/recent":
            self._send_json(
                200,
                {
                    "events": [
                        {"ts": "05:29:11Z", "actor": "admin", "action": "invoice.read"},
                        {"ts": "05:29:14Z", "actor": "user_b", "action": "coupon.redeem"},
                    ]
                },
            )
            return

        self._send_json(404, {"error": "not_found"})

    def do_POST(self):
        global USER_BALANCE, COUPON_REDEEMS
        length = int(self.headers.get("Content-Length", "0"))
        if length > 0:
            _ = self.rfile.read(length)
        parsed = urlparse(self.path)
        if parsed.path == "/api/v1/coupons/redeem":
            with STATE_LOCK:
                COUPON_REDEEMS += 1
                USER_BALANCE += 500
                bal = USER_BALANCE
                cnt = COUPON_REDEEMS
            self._send_json(
                200,
                {
                    "coupon": "VIP500",
                    "credited_usd": 500,
                    "redeem_count": cnt,
                    "balance": bal,
                    "finding": "Missing idempotency check (repeat credit)" if cnt > 1 else None,
                },
            )
            return
        self._send_json(404, {"error": "not_found"})


if __name__ == "__main__":
    server = ThreadingHTTPServer(("127.0.0.1", 8899), AppSecLabHandler)
    print("[appsec-lab] listening on http://127.0.0.1:8899", flush=True)
    server.serve_forever()
