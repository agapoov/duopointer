#!/usr/bin/env bash
# Isolated unit tests for duopointer-x11-mpx.sh using a stateful mock xinput.
# Never touches the live X11 server or host desktop session.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TARGET="${SCRIPT_DIR}/duopointer-x11-mpx.sh"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

STATE_FILE="${TMP_DIR}/xinput_state.txt"
MOCK_XINPUT="${TMP_DIR}/mock-xinput"

cat >"$MOCK_XINPUT" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

STATE_FILE="${MOCK_XINPUT_STATE:?}"

render_list() {
    awk -F'\t' '
    $2 == "master_pointer"  { mp[$1] = $4; mpa[$1] = $3; mpo[++nmp] = $1 }
    $2 == "master_keyboard" { mk[$1] = $4; mka[$1] = $3; mko[++nmk] = $1 }
    $2 == "slave_pointer"   { sp_id[++nsp] = $1; sp_att[nsp] = $3; sp_name[nsp] = $4 }
    $2 == "slave_keyboard"  { sk_id[++nsk] = $1; sk_att[nsk] = $3; sk_name[nsk] = $4 }
    $2 == "floating_slave"  { fl_id[++nfl] = $1; fl_name[nfl] = $4 }
    END {
        for (i = 1; i <= nmp; i++) {
            id = mpo[i]
            printf "⎡ %-40s\tid=%s\t[master pointer  (%s)]\n", mp[id], id, mpa[id]
            for (j = 1; j <= nsp; j++) {
                if (sp_att[j] == id) {
                    printf "⎜   ↳ %-36s\tid=%s\t[slave  pointer  (%s)]\n", sp_name[j], sp_id[j], id
                }
            }
        }
        for (i = 1; i <= nmk; i++) {
            id = mko[i]
            printf "⎣ %-40s\tid=%s\t[master keyboard (%s)]\n", mk[id], id, mka[id]
            for (j = 1; j <= nsk; j++) {
                if (sk_att[j] == id) {
                    printf "    ↳ %-36s\tid=%s\t[slave  keyboard (%s)]\n", sk_name[j], sk_id[j], id
                }
            }
        }
        for (i = 1; i <= nfl; i++) {
            printf "∼ %-40s\tid=%s\t[floating slave]\n", fl_name[i], fl_id[i]
        }
    }
    ' "$STATE_FILE"
}

case "${1:-}" in
    list)
        render_list
        ;;
    create-master)
        name="${2:?missing master name}"
        max_id="$(awk -F'\t' 'BEGIN{m=0} $1+0>m{m=$1+0} END{print m}' "$STATE_FILE")"
        ptr_id=$((max_id + 1))
        kbd_id=$((max_id + 2))
        printf '%d\tmaster_pointer\t%d\t%s pointer\n' "$ptr_id" "$kbd_id" "$name" >>"$STATE_FILE"
        printf '%d\tmaster_keyboard\t%d\t%s keyboard\n' "$kbd_id" "$ptr_id" "$name" >>"$STATE_FILE"
        ;;
    reattach)
        sid="${2:?missing slave id}"
        mid="${3:?missing master id}"
        awk -F'\t' -v OFS='\t' -v sid="$sid" -v mid="$mid" '
        $1 == sid {
            if ($2 == "floating_slave") $2 = "slave_pointer"
            $3 = mid
        }
        { print }
        ' "$STATE_FILE" >"${STATE_FILE}.tmp"
        mv "${STATE_FILE}.tmp" "$STATE_FILE"
        ;;
    remove-master)
        mid="${2:?missing master id}"
        mode="${3:-Floating}"
        ret_ptr="${4:-0}"
        ret_kbd="${5:-0}"
        pair_id="$(awk -F'\t' -v mid="$mid" '$1 == mid { print $3; exit }' "$STATE_FILE")"
        awk -F'\t' -v OFS='\t' -v mid="$mid" -v pid="$pair_id" -v mode="$mode" -v rp="$ret_ptr" -v rk="$ret_kbd" '
        $1 == mid || $1 == pid { next }
        ($3 == mid || $3 == pid) {
            if (mode == "AttachToMaster") {
                if ($2 == "slave_pointer") $3 = rp
                else if ($2 == "slave_keyboard") $3 = rk
            } else {
                $2 = "floating_slave"
                $3 = "0"
            }
        }
        { print }
        ' "$STATE_FILE" >"${STATE_FILE}.tmp"
        mv "${STATE_FILE}.tmp" "$STATE_FILE"
        ;;
    *)
        printf 'mock-xinput: unsupported command: %s\n' "$*" >&2
        exit 1
        ;;
esac
EOF
chmod +x "$MOCK_XINPUT"

init_dual_mouse_state() {
    cat >"$STATE_FILE" <<'EOF'
2	master_pointer	3	Virtual core pointer
3	master_keyboard	2	Virtual core keyboard
4	slave_pointer	2	Virtual core XTEST pointer
5	slave_keyboard	3	Virtual core XTEST keyboard
8	slave_pointer	2	YICHIP Wireless Device Consumer Control
9	slave_pointer	2	YICHIP Wireless Device Mouse
13	slave_pointer	2	UNIW0001:00 093A:0255 Touchpad
16	slave_keyboard	3	AT Translated Set 2 keyboard
20	slave_pointer	2	ydotoold virtual device
EOF
}

run_mpx() {
    DISPLAY=:99 XDG_SESSION_TYPE=x11 XDG_CURRENT_DESKTOP=XFCE \
        XINPUT_BIN="$MOCK_XINPUT" MOCK_XINPUT_STATE="$STATE_FILE" \
        "$TARGET" "$@"
}

assert_contains() {
    local haystack="$1"
    local needle="$2"
    local label="$3"
    if [[ "$haystack" != *"$needle"* ]]; then
        printf 'FAIL [%s]: expected output to contain: %s\nActual output:\n%s\n' "$label" "$needle" "$haystack" >&2
        exit 1
    fi
}

echo "1. Testing syntax check (bash -n)..."
bash -n "$TARGET"

echo "2. Testing status on clean dual-pointer setup..."
init_dual_mouse_state
out="$(run_mpx status)"
assert_contains "$out" "MPX State: INACTIVE" "status inactive"
assert_contains "$out" "YICHIP Wireless Device Mouse" "status lists mouse"
assert_contains "$out" "UNIW0001:00 093A:0255 Touchpad" "status lists touchpad"
assert_contains "$out" "Ready for MPX: 2 physical pointers" "status detects 2 physical pointers"

echo "3. Testing auto-select enable..."
out="$(run_mpx enable)"
assert_contains "$out" 'Enabled X11 MPX:' "enable succeeds"
assert_contains "$out" 'id=13' "enable auto-selects second physical pointer (Touchpad)"

out="$(run_mpx status)"
assert_contains "$out" 'MPX State: ACTIVE' "status shows ACTIVE"
assert_contains "$out" 'DuoPointer pointer' "status shows DuoPointer master"

echo "4. Testing safety guards (XTEST, master, keyboard, stranding single pointer)..."
if run_mpx enable 4 >/dev/null 2>&1; then
    echo "FAIL: should reject XTEST pointer" >&2; exit 1
fi
if run_mpx enable 2 >/dev/null 2>&1; then
    echo "FAIL: should reject master pointer" >&2; exit 1
fi
if run_mpx enable 16 >/dev/null 2>&1; then
    echo "FAIL: should reject keyboard" >&2; exit 1
fi
if run_mpx enable 9 >/dev/null 2>&1; then
    echo "FAIL: should refuse to strand Virtual core pointer with 0 physical pointers" >&2; exit 1
fi

echo "5. Testing disable cleanly restores slaves and removes master..."
out="$(run_mpx disable)"
assert_contains "$out" 'Restored pointer  id=13' "disable restores Touchpad"
assert_contains "$out" 'Removed master "DuoPointer"' "disable removes master"

out="$(run_mpx status)"
assert_contains "$out" "MPX State: INACTIVE" "status back to INACTIVE"
assert_contains "$out" "Ready for MPX: 2 physical pointers" "both pointers back on core master"

echo "6. Testing idempotent disable..."
out="$(run_mpx disable)"
assert_contains "$out" "already disabled" "idempotent disable"

echo "7. Testing explicit enable <id> + floating slave --recover..."
out="$(run_mpx enable 9)"
assert_contains "$out" 'id=9' "explicit enable attaches id=9"
printf '25\tfloating_slave\t0\tOrphaned USB Mouse\n' >>"$STATE_FILE"
out="$(run_mpx disable --recover)"
assert_contains "$out" 'Restored pointer  id=9' "disable restores id=9"
assert_contains "$out" 'Recovered floating slave id=25' "disable --recover rescues floating slave"

echo "ALL TESTS PASSED."
