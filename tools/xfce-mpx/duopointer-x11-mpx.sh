#!/usr/bin/env bash
# DuoPointer X11 MPX (Multi-Pointer X) utility for XFCE and other X11 desktops.
# Manages a secondary XInput 2 master pointer using xinput(1) safely so the
# user can never lose their primary cursor.
#
# Usage:
#   duopointer-x11-mpx.sh status
#   duopointer-x11-mpx.sh enable [--force] [device_id]
#   duopointer-x11-mpx.sh disable [--recover]
#   duopointer-x11-mpx.sh help

set -euo pipefail

readonly MASTER_NAME="${DUOPOINTER_MASTER_NAME:-DuoPointer}"
readonly XINPUT_BIN="${XINPUT_BIN:-xinput}"
readonly CORE_POINTER_NAME="Virtual core pointer"
readonly CORE_KEYBOARD_NAME="Virtual core keyboard"

die() {
    printf 'Error: %s\n' "$*" >&2
    exit 1
}

warn() {
    printf 'Warning: %s\n' "$*" >&2
}

usage() {
    cat <<EOF
DuoPointer X11 MPX (Multi-Pointer X) Utility

Usage:
  $(basename "$0") status
  $(basename "$0") enable [--force] [device_id]
  $(basename "$0") disable [--recover]
  $(basename "$0") help

Commands:
  status               Inspect XInput 2 master/slave pointers and MPX state.
  enable [device_id]   Create the '${MASTER_NAME}' master pointer and attach
                       [device_id] (or auto-select a secondary physical mouse).
                       Refuses to strand '${CORE_POINTER_NAME}' with zero
                       physical pointers unless --force is passed.
  disable [--recover]  Restore all slave devices from '${MASTER_NAME}' back to
                       '${CORE_POINTER_NAME}' / '${CORE_KEYBOARD_NAME}' and
                       remove the secondary master. Pass --recover to also
                       reattach any floating slave devices to the core pointer.

Environment variables:
  DUOPOINTER_MASTER_NAME   Secondary master name (default: DuoPointer)
  XINPUT_BIN               Path to xinput binary (default: xinput)
EOF
}

check_x11_session() {
    if [[ -z "${DISPLAY:-}" ]]; then
        die "DISPLAY is not set. Run this command inside an active X11 session."
    fi
    if [[ "${XDG_SESSION_TYPE:-}" == "wayland" ]]; then
        warn "XDG_SESSION_TYPE=wayland detected. X11 MPX only affects XWayland/X11 servers; for native Wayland see docs/wm-matrix.md."
    fi
}

has_xinput() {
    command -v "$XINPUT_BIN" >/dev/null 2>&1
}

print_xinput_install_hint() {
    cat >&2 <<'EOF'
Install xinput for your distribution:
  Debian / Ubuntu / Kali : sudo apt install xinput
  Fedora / RHEL          : sudo dnf install xinput
  Arch Linux             : sudo pacman -S xorg-xinput
EOF
}

require_xinput() {
    if ! has_xinput; then
        printf "Error: '%s' not found in PATH.\n" "$XINPUT_BIN" >&2
        print_xinput_install_hint
        exit 1
    fi
}

# Parse `xinput list` output into tab-separated records:
#   id<TAB>role<TAB>attach<TAB>name
# Roles: master_pointer, master_keyboard, slave_pointer, slave_keyboard, floating_slave
parse_xinput_list() {
    awk '
    {
        line = $0
        if (!match(line, /id=[0-9]+/)) next
        id = substr(line, RSTART + 3, RLENGTH - 3)
        name = substr(line, 1, RSTART - 1)
        rest = substr(line, RSTART + RLENGTH)

        # Strip leading whitespace and xinput UTF-8 tree characters
        while (sub(/^([[:space:]]+|⎡|⎜|⎣|↳|∼)/, "", name)) {}
        sub(/[[:space:]]+$/, "", name)

        role = "unknown"
        attach = "0"
        if (rest ~ /\[master[[:space:]]+pointer[[:space:]]*\([0-9]+\)\]/) {
            role = "master_pointer"
            if (match(rest, /\([0-9]+\)/)) attach = substr(rest, RSTART + 1, RLENGTH - 2)
        } else if (rest ~ /\[master[[:space:]]+keyboard[[:space:]]*\([0-9]+\)\]/) {
            role = "master_keyboard"
            if (match(rest, /\([0-9]+\)/)) attach = substr(rest, RSTART + 1, RLENGTH - 2)
        } else if (rest ~ /\[slave[[:space:]]+pointer[[:space:]]*\([0-9]+\)\]/) {
            role = "slave_pointer"
            if (match(rest, /\([0-9]+\)/)) attach = substr(rest, RSTART + 1, RLENGTH - 2)
        } else if (rest ~ /\[slave[[:space:]]+keyboard[[:space:]]*\([0-9]+\)\]/) {
            role = "slave_keyboard"
            if (match(rest, /\([0-9]+\)/)) attach = substr(rest, RSTART + 1, RLENGTH - 2)
        } else if (rest ~ /\[floating[[:space:]]+slave\]/) {
            role = "floating_slave"
            attach = "0"
        }

        printf "%s\t%s\t%s\t%s\n", id, role, attach, name
    }
    '
}

# Read-only fallback via libXi.so.6 (XIQueryDevice) when xinput(1) is not installed.
query_devices_libxi_readonly() {
    command -v python3 >/dev/null 2>&1 || return 1
    python3 - <<'PY'
import ctypes
import sys

try:
    x11 = ctypes.CDLL("libX11.so.6")
    xi = ctypes.CDLL("libXi.so.6")
except OSError:
    sys.exit(1)

x11.XOpenDisplay.restype = ctypes.c_void_p
x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
x11.XCloseDisplay.argtypes = [ctypes.c_void_p]

class XIDeviceInfo(ctypes.Structure):
    _fields_ = [
        ("deviceid", ctypes.c_int),
        ("name", ctypes.c_char_p),
        ("use", ctypes.c_int),
        ("attachment", ctypes.c_int),
        ("enabled", ctypes.c_int),
        ("num_classes", ctypes.c_int),
        ("classes", ctypes.c_void_p),
    ]

xi.XIQueryDevice.restype = ctypes.POINTER(XIDeviceInfo)
xi.XIQueryDevice.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.POINTER(ctypes.c_int)]
xi.XIFreeDeviceInfo.argtypes = [ctypes.POINTER(XIDeviceInfo)]

dpy = x11.XOpenDisplay(None)
if not dpy:
    sys.exit(1)

role_map = {
    1: "master_pointer",
    2: "master_keyboard",
    3: "slave_pointer",
    4: "slave_keyboard",
    5: "floating_slave",
}

try:
    count = ctypes.c_int(0)
    devs = xi.XIQueryDevice(dpy, 0, ctypes.byref(count))  # XIAllDevices = 0
    if not devs:
        sys.exit(1)
    try:
        for i in range(count.value):
            d = devs[i]
            role = role_map.get(d.use, "unknown")
            attach = 0 if role == "floating_slave" else d.attachment
            name = (d.name or b"").decode("utf-8", errors="replace").replace("\t", " ")
            print(f"{d.deviceid}\t{role}\t{attach}\t{name}")
    finally:
        xi.XIFreeDeviceInfo(devs)
finally:
    x11.XCloseDisplay(dpy)
PY
}

# Fetch normalized device table (id, role, attach, name).
get_devices_table() {
    local allow_fallback="${1:-false}"
    if has_xinput; then
        local raw
        raw="$("$XINPUT_BIN" list)" || die "Failed to run '$XINPUT_BIN list'."
        printf '%s\n' "$raw" | parse_xinput_list
        return 0
    fi

    if [[ "$allow_fallback" == "true" ]]; then
        if query_devices_libxi_readonly; then
            return 0
        fi
    fi

    require_xinput
}

# Heuristic: returns 0 if a slave pointer name looks like a real user pointing
# device (not XTEST, Consumer/System Control, or virtual uinput daemons).
is_physical_pointer_name() {
    local name="$1"
    case "$name" in
        *XTEST*|*"Consumer Control"*|*"System Control"*|*"Power Button"*|*"Sleep Button"*|*ydotoold*)
            return 1
            ;;
        *)
            return 0
            ;;
    esac
}

find_device_id_by_role_and_name() {
    local table="$1"
    local target_role="$2"
    local target_name="$3"
    awk -F'\t' -v role="$target_role" -v name="$target_name" \
        '$2 == role && $4 == name { print $1; exit }' <<<"$table"
}

cmd_status() {
    check_x11_session

    local used_fallback="false"
    if ! has_xinput; then
        used_fallback="true"
    fi

    local table
    table="$(get_devices_table "true")"

    printf 'DuoPointer X11 MPX Status\n'
    printf '  DISPLAY      : %s\n' "${DISPLAY}"
    printf '  Desktop      : %s (%s)\n' "${XDG_CURRENT_DESKTOP:-unknown}" "${XDG_SESSION_TYPE:-x11}"
    if [[ "$used_fallback" == "true" ]]; then
        printf '  Query source : libXi (read-only fallback; %s not installed)\n' "$XINPUT_BIN"
    else
        printf '  Query source : %s\n' "$XINPUT_BIN"
    fi
    printf '\n'

    local duo_ptr_id
    duo_ptr_id="$(find_device_id_by_role_and_name "$table" "master_pointer" "${MASTER_NAME} pointer")"
    if [[ -n "$duo_ptr_id" ]]; then
        printf 'MPX State: ACTIVE (master "%s pointer", id=%s)\n\n' "$MASTER_NAME" "$duo_ptr_id"
    else
        printf 'MPX State: INACTIVE (single master pointer)\n\n'
    fi

    printf 'Master Pointers & Attached Slave Pointers:\n'
    local id role attach name
    local master_ids=()
    local master_names=()
    while IFS=$'\t' read -r id role attach name; do
        [[ -z "$id" ]] && continue
        if [[ "$role" == "master_pointer" ]]; then
            master_ids+=("$id")
            master_names+=("$name")
        fi
    done <<<"$table"

    local i m_id m_name
    for i in "${!master_ids[@]}"; do
        m_id="${master_ids[$i]}"
        m_name="${master_names[$i]}"
        printf '  [master pointer id=%s] %s\n' "$m_id" "$m_name"
        local found_slave="false"
        while IFS=$'\t' read -r id role attach name; do
            [[ -z "$id" ]] && continue
            if [[ "$role" == "slave_pointer" && "$attach" == "$m_id" ]]; then
                found_slave="true"
                local tag="physical"
                if ! is_physical_pointer_name "$name"; then
                    tag="virtual/aux"
                fi
                printf '    |- id=%-3s (%-11s) %s\n' "$id" "$tag" "$name"
            fi
        done <<<"$table"
        if [[ "$found_slave" == "false" ]]; then
            printf '    |- (no attached slave pointers)\n'
        fi
    done

    local floating_printed="false"
    while IFS=$'\t' read -r id role attach name; do
        [[ -z "$id" ]] && continue
        if [[ "$role" == "floating_slave" ]]; then
            if [[ "$floating_printed" == "false" ]]; then
                printf '\nFloating Slaves:\n'
                floating_printed="true"
            fi
            printf '  [floating id=%s] %s\n' "$id" "$name"
        fi
    done <<<"$table"

    if [[ -z "$duo_ptr_id" ]]; then
        local core_ptr_id
        core_ptr_id="$(find_device_id_by_role_and_name "$table" "master_pointer" "$CORE_POINTER_NAME")"
        local candidates=()
        while IFS=$'\t' read -r id role attach name; do
            [[ -z "$id" ]] && continue
            if [[ "$role" == "slave_pointer" && "$attach" == "$core_ptr_id" ]] && is_physical_pointer_name "$name"; then
                candidates+=("$id:$name")
            fi
        done <<<"$table"

        printf '\n'
        if (( ${#candidates[@]} >= 2 )); then
            local rec_id="${candidates[1]%%:*}"
            local rec_name="${candidates[1]#*:}"
            printf 'Ready for MPX: %d physical pointers on "%s".\n' "${#candidates[@]}" "$CORE_POINTER_NAME"
            printf '  Run: %s enable %s   # attaches "%s"\n' "$(basename "$0")" "$rec_id" "$rec_name"
        else
            printf 'Note: Found %d physical pointer(s) on "%s". Connect a second mouse or specify a device ID manually.\n' \
                "${#candidates[@]}" "$CORE_POINTER_NAME"
        fi
    else
        printf '\nTo restore a single cursor:\n  %s disable\n' "$(basename "$0")"
    fi

    if [[ "$used_fallback" == "true" ]]; then
        printf '\n'
        warn "'$XINPUT_BIN' is not installed. 'enable' and 'disable' require xinput."
        print_xinput_install_hint
    fi
}

cmd_enable() {
    check_x11_session
    require_xinput

    local force="false"
    local target_id=""
    while (( $# > 0 )); do
        case "$1" in
            --force)
                force="true"
                shift
                ;;
            -h|--help)
                usage
                exit 0
                ;;
            -*)
                die "Unknown option for enable: $1"
                ;;
            *)
                if [[ -n "$target_id" ]]; then
                    die "Too many arguments to enable. Expected at most one [device_id]."
                fi
                target_id="$1"
                shift
                ;;
        esac
    done

    local table
    table="$(get_devices_table "false")"

    local core_ptr_id
    core_ptr_id="$(find_device_id_by_role_and_name "$table" "master_pointer" "$CORE_POINTER_NAME")"
    [[ -n "$core_ptr_id" ]] || die "Could not find '${CORE_POINTER_NAME}' in xinput list."

    # Collect physical pointers currently attached to Virtual core pointer
    local core_phys_ids=()
    local id role attach name
    while IFS=$'\t' read -r id role attach name; do
        [[ -z "$id" ]] && continue
        if [[ "$role" == "slave_pointer" && "$attach" == "$core_ptr_id" ]] && is_physical_pointer_name "$name"; then
            core_phys_ids+=("$id")
        fi
    done <<<"$table"

    if [[ -z "$target_id" ]]; then
        if (( ${#core_phys_ids[@]} < 2 )); then
            die "Auto-select requires at least 2 physical pointers on '${CORE_POINTER_NAME}' (found ${#core_phys_ids[@]}). Pass an explicit device_id or connect a second mouse."
        fi
        # Keep index 0 on Virtual core pointer; move index 1 to DuoPointer
        target_id="${core_phys_ids[1]}"
    fi

    if [[ ! "$target_id" =~ ^[0-9]+$ ]]; then
        die "Invalid device_id '$target_id' (must be a positive integer)."
    fi

    # Look up target device metadata
    local target_line
    target_line="$(awk -F'\t' -v tid="$target_id" '$1 == tid { print; exit }' <<<"$table")"
    [[ -n "$target_line" ]] || die "Device id=${target_id} not found in xinput list."

    local t_id t_role t_attach t_name
    IFS=$'\t' read -r t_id t_role t_attach t_name <<<"$target_line"

    if [[ "$t_role" != "slave_pointer" && "$t_role" != "floating_slave" ]]; then
        die "Device id=${t_id} ('${t_name}') is a '${t_role}', not a slave pointer."
    fi
    if [[ "$t_name" == *XTEST* ]]; then
        die "Refusing to reattach XTEST device id=${t_id} ('${t_name}')."
    fi

    # Safety check: do not strand Virtual core pointer with 0 physical pointers
    if [[ "$t_attach" == "$core_ptr_id" && "$force" == "false" ]] && is_physical_pointer_name "$t_name"; then
        if (( ${#core_phys_ids[@]} <= 1 )); then
            die "Refusing to move the only physical pointer (id=${t_id}, '${t_name}') off '${CORE_POINTER_NAME}'. Connect a second pointer or pass --force."
        fi
    fi

    # Create secondary master if not already present
    local duo_ptr_id
    duo_ptr_id="$(find_device_id_by_role_and_name "$table" "master_pointer" "${MASTER_NAME} pointer")"
    if [[ -z "$duo_ptr_id" ]]; then
        "$XINPUT_BIN" create-master "$MASTER_NAME"
        table="$(get_devices_table "false")"
        duo_ptr_id="$(find_device_id_by_role_and_name "$table" "master_pointer" "${MASTER_NAME} pointer")"
        [[ -n "$duo_ptr_id" ]] || die "Created master '${MASTER_NAME}' but could not locate '${MASTER_NAME} pointer'."
    fi

    "$XINPUT_BIN" reattach "$t_id" "$duo_ptr_id"

    printf 'Enabled X11 MPX:\n'
    printf '  Master pointer : "%s pointer" (id=%s)\n' "$MASTER_NAME" "$duo_ptr_id"
    printf '  Attached slave : "%s" (id=%s)\n' "$t_name" "$t_id"
    printf '  Restore single : %s disable\n' "$(basename "$0")"
}

cmd_disable() {
    check_x11_session
    require_xinput

    local recover="false"
    while (( $# > 0 )); do
        case "$1" in
            --recover)
                recover="true"
                shift
                ;;
            -h|--help)
                usage
                exit 0
                ;;
            *)
                die "Unknown argument for disable: $1"
                ;;
        esac
    done

    local table
    table="$(get_devices_table "false")"

    local core_ptr_id core_kbd_id
    core_ptr_id="$(find_device_id_by_role_and_name "$table" "master_pointer" "$CORE_POINTER_NAME")"
    core_kbd_id="$(find_device_id_by_role_and_name "$table" "master_keyboard" "$CORE_KEYBOARD_NAME")"
    [[ -n "$core_ptr_id" ]] || die "Could not find '${CORE_POINTER_NAME}' in xinput list."
    [[ -n "$core_kbd_id" ]] || die "Could not find '${CORE_KEYBOARD_NAME}' in xinput list."

    local duo_ptr_id duo_kbd_id
    duo_ptr_id="$(find_device_id_by_role_and_name "$table" "master_pointer" "${MASTER_NAME} pointer")"
    duo_kbd_id="$(find_device_id_by_role_and_name "$table" "master_keyboard" "${MASTER_NAME} keyboard")"

    local restored=0
    local id role attach name

    if [[ -n "$duo_ptr_id" || -n "$duo_kbd_id" ]]; then
        # Step 1: Explicitly reattach every slave device back to core masters first
        while IFS=$'\t' read -r id role attach name; do
            [[ -z "$id" ]] && continue
            if [[ -n "$duo_ptr_id" && "$role" == "slave_pointer" && "$attach" == "$duo_ptr_id" ]]; then
                "$XINPUT_BIN" reattach "$id" "$core_ptr_id"
                printf 'Restored pointer  id=%s ("%s") -> %s (id=%s)\n' "$id" "$name" "$CORE_POINTER_NAME" "$core_ptr_id"
                restored=$((restored + 1))
            elif [[ -n "$duo_kbd_id" && "$role" == "slave_keyboard" && "$attach" == "$duo_kbd_id" ]]; then
                "$XINPUT_BIN" reattach "$id" "$core_kbd_id"
                printf 'Restored keyboard id=%s ("%s") -> %s (id=%s)\n' "$id" "$name" "$CORE_KEYBOARD_NAME" "$core_kbd_id"
                restored=$((restored + 1))
            fi
        done <<<"$table"

        # Step 2: Remove the secondary master with AttachToMaster as a belt-and-suspenders fallback
        local remove_id="${duo_ptr_id:-$duo_kbd_id}"
        "$XINPUT_BIN" remove-master "$remove_id" AttachToMaster "$core_ptr_id" "$core_kbd_id"
        printf 'Removed master "%s" (id=%s); restored %d slave device(s).\n' "$MASTER_NAME" "$remove_id" "$restored"
    else
        printf 'MPX master "%s" is not active (already disabled).\n' "$MASTER_NAME"
    fi

    if [[ "$recover" == "true" ]]; then
        table="$(get_devices_table "false")"
        local recovered=0
        while IFS=$'\t' read -r id role attach name; do
            [[ -z "$id" ]] && continue
            if [[ "$role" == "floating_slave" ]]; then
                "$XINPUT_BIN" reattach "$id" "$core_ptr_id"
                printf 'Recovered floating slave id=%s ("%s") -> %s (id=%s)\n' "$id" "$name" "$CORE_POINTER_NAME" "$core_ptr_id"
                recovered=$((recovered + 1))
            fi
        done <<<"$table"
        printf 'Recovery complete: reattached %d floating slave(s).\n' "$recovered"
    fi
}

main() {
    local cmd="${1:-status}"
    shift || true

    case "$cmd" in
        status)
            cmd_status "$@"
            ;;
        enable)
            cmd_enable "$@"
            ;;
        disable)
            cmd_disable "$@"
            ;;
        -h|--help|help)
            usage
            ;;
        *)
            printf 'Error: Unknown command "%s"\n\n' "$cmd" >&2
            usage >&2
            exit 1
            ;;
    esac
}

main "$@"
