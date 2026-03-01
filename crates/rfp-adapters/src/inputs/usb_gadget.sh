#!/bin/sh
# Creates RustyFunPlayer's USB serial device, run as root: through polkit by
# the app, or by the NixOS module at boot. The kernel then plays both ends of
# a USB link. Programs open the host end, /dev/ttyACM*, which udev lists like
# any USB serial adapter; RustyFunPlayer reads the gadget end, /dev/ttyGS*.
#
# Usage: usb_gadget.sh [UID] [DEVICE_NAME] [ensure|replace]. Given a UID, that user may open both ends.
# Prints the gadget end on success. Exit status 3 means the kernel cannot
# emulate a USB link, 4 that it has no serial gadget.
set -u
PATH=/run/current-system/sw/bin:/usr/sbin:/usr/bin:/sbin:/bin
LC_ALL=C
export PATH LC_ALL

uid=${1:-}
case $uid in
'' | *[!0-9]*) [ -z "$uid" ] || { echo "Invalid user ID" >&2; exit 2; } ;;
esac

manufacturer=RustyFunPlayer
product='Virtual TCode device'
name=${2:-}
# Accept one basename, outside the kernel's tty namespace.
valid_name() {
    case $1 in
        [!a-zA-Z0-9]* | *[!a-zA-Z0-9._-]* | tty*) return 1 ;;
    esac
    [ "${#1}" -le 64 ]
}
if ! valid_name "$name"; then
    echo "Invalid USB device name" >&2
    exit 2
fi
gadget=/sys/kernel/config/usb_gadget/rustyfunplayer
action=${3:-ensure}
case $action in
ensure | replace) ;;
*) echo "Invalid USB gadget action" >&2; exit 2 ;;
esac

# /run is root-owned. Serialize creation/replacement across app instances
# and the boot service, without following a user-controlled lock path.
exec 9>/run/rustyfunplayer-usb-gadget.lock
flock -x 9 || exit 1

# Keep only the link this helper created. The record is in a root-owned
# directory, and both the basename and the link target are checked again.
dev=/dev
record=/run/rustyfunplayer-usb-alias
old_name=
old_target=
if [ -f "$record" ]; then
    read -r old_name old_target <"$record" || exit 1
fi
owns_old_link() {
    [ -n "$old_name" ] && valid_name "$old_name" &&
        case $old_target in
            "$dev"/ttyACM[0-9]*) [ "$(readlink "$dev/$old_name")" = "$old_target" ] ;;
            *) return 1 ;;
        esac
}
if [ -n "$name" ] && { [ -e "$dev/$name" ] || [ -L "$dev/$name" ]; } &&
    { [ "$name" != "$old_name" ] || ! owns_old_link; }; then
    echo "USB device path /dev/$name already exists" >&2
    exit 5
fi

write_alias_record() {
    pending_record=$(mktemp "$record.XXXXXX") || return 1
    if printf '%s %s\n' "$name" "$host" >"$pending_record" &&
        chmod 0644 "$pending_record" &&
        mv -T -- "$pending_record" "$record"; then
        return 0
    fi
    rm -f -- "$pending_record"
    return 1
}

install_alias() {
    if [ -z "$name" ]; then
        if owns_old_link; then
            rm -- "$dev/$old_name" || return 1
        fi
        rm -f -- "$record"
        return
    fi
    if [ "$name" = "$old_name" ] && owns_old_link; then
        [ "$old_target" = "$host" ] && return 0
        rm -- "$dev/$old_name" || return 1
    fi
    # -T forbids treating an existing directory or link as a destination
    # directory. No force flag: link creation fails if the path now exists.
    ln -sT -- "$host" "$dev/$name" || return 1
    if ! write_alias_record; then
        rm -- "$dev/$name"
        return 1
    fi
    if [ "$old_name" != "$name" ] && owns_old_link; then
        rm -- "$dev/$old_name" || return 1
    fi
}

modprobe dummy_hcd 2>/dev/null
udc=
for candidate in /sys/class/udc/dummy_udc*; do
    if [ -e "$candidate" ]; then
        udc=${candidate##*/}
        break
    fi
done
if [ -z "$udc" ]; then
	echo "This kernel cannot emulate a USB device (dummy_hcd is missing)" >&2
	exit 3
fi

if [ "$action" = replace ]; then
    if [ -d "$gadget" ]; then
        # Never remove another gadget, even if it occupies our fixed name.
        if [ "$(cat "$gadget/strings/0x409/manufacturer" 2>/dev/null)" != "$manufacturer" ] ||
           [ "$(cat "$gadget/strings/0x409/serialnumber" 2>/dev/null)" != rustyfunplayer ] ||
           [ "$(cat "$gadget/idVendor" 2>/dev/null)" != 0x1d6b ] ||
           [ "$(cat "$gadget/idProduct" 2>/dev/null)" != 0x0104 ] ||
           [ "$(cat "$gadget/UDC" 2>/dev/null)" != "$udc" ]; then
            echo "Refusing to replace an unrecognized USB gadget" >&2
            exit 1
        fi
        # Exact paths only. Extra functions/configurations make rmdir fail;
        # never recursively remove a gadget tree.
        if ! { printf '\n' >"$gadget/UDC" &&
            rm "$gadget/configs/c.1/acm.rfp" &&
            rmdir "$gadget/configs/c.1" "$gadget/functions/acm.rfp" \
                "$gadget/strings/0x409" "$gadget"; }; then
            echo "Cannot remove the existing RustyFunPlayer USB gadget" >&2
            exit 1
        fi
    elif [ -d /sys/module/g_serial ]; then
        # g_serial is global. Only unload a module carrying our explicit
        # identity; leave unrelated serial gadgets alone.
        if [ "$(cat /sys/module/g_serial/parameters/iManufacturer 2>/dev/null)" != "$manufacturer" ] ||
           [ "$(cat /sys/module/g_serial/parameters/iSerialNumber 2>/dev/null)" != rustyfunplayer ]; then
            echo "Refusing to replace an unrecognized g_serial device" >&2
            exit 1
        fi
        modprobe -r g_serial || exit 1
    fi
fi

# The gadget end, from configfs, which names the dummy controller and the
# device, or from the older g_serial module, which takes the first controller.
port=
if [ -d "$gadget" ]; then
	port=$(cat "$gadget/functions/acm.rfp/port_num" 2>/dev/null) || exit 1
elif modprobe libcomposite 2>/dev/null; then
	grep -q ' /sys/kernel/config ' /proc/mounts ||
		mount -t configfs none /sys/kernel/config 2>/dev/null
	if mkdir "$gadget" 2>/dev/null; then
		if mkdir "$gadget/functions/acm.rfp" 2>/dev/null &&
			echo 0x1d6b >"$gadget/idVendor" &&
			echo 0x0104 >"$gadget/idProduct" &&
			mkdir -p "$gadget/strings/0x409" "$gadget/configs/c.1" &&
			echo "$manufacturer" >"$gadget/strings/0x409/manufacturer" &&
			printf '%s\n' "$product" >"$gadget/strings/0x409/product" &&
			echo rustyfunplayer >"$gadget/strings/0x409/serialnumber" &&
			ln -s "$gadget/functions/acm.rfp" "$gadget/configs/c.1/" &&
			echo "$udc" >"$gadget/UDC" 2>/dev/null; then
			port=$(cat "$gadget/functions/acm.rfp/port_num")
		else
			# Without serial support in configfs, try g_serial instead.
			rm -f "$gadget/configs/c.1/acm.rfp"
			rmdir "$gadget/configs/c.1" "$gadget/functions/acm.rfp" \
				"$gadget/strings/0x409" "$gadget" 2>/dev/null
		fi
	fi
fi
if [ -z "$port" ]; then
	if ! modprobe g_serial iManufacturer="$manufacturer" iProduct="$product" iSerialNumber=rustyfunplayer 2>/dev/null; then
		echo "This kernel has no USB serial gadget (configfs ACM or g_serial)" >&2
		exit 4
	fi
	port=0
fi
case $port in
    '' | *[!0-9]*) echo "Invalid USB gadget port" >&2; exit 1 ;;
esac
device=$dev/ttyGS$port

# Both ends appear once the emulated host has enumerated the device.
host=
tries=0
while [ "$tries" -lt 50 ]; do
    host=
    for tty in /sys/class/tty/ttyACM*; do
        usb_interface=$(readlink -e "$tty/device") || continue
        case $usb_interface in
            */dummy_hcd.0/*) ;;
            *) continue ;;
        esac
        usb_device=${usb_interface%/*}
        [ "$(cat "$usb_device/manufacturer" 2>/dev/null)" = "$manufacturer" ] || continue
        if [ -d "$gadget" ]; then
            [ "$(cat "$usb_device/serial" 2>/dev/null)" = rustyfunplayer ] &&
                [ "$(cat "$usb_device/idVendor" 2>/dev/null)" = 1d6b ] &&
                [ "$(cat "$usb_device/idProduct" 2>/dev/null)" = 0104 ] || continue
        fi
        [ -c "$dev/${tty##*/}" ] || continue
        host=$dev/${tty##*/}
        break
    done
	[ -c "$device" ] && [ -n "$host" ] && break
	tries=$((tries + 1))
	sleep 0.1
done
if [ ! -c "$device" ] || [ -z "$host" ]; then
	echo "The USB serial device did not appear" >&2
	exit 1
fi

if [ -n "$uid" ]; then
	for node in "$device" "$host"; do
		setfacl -m "u:$uid:rw" -- "$node" 2>/dev/null || chown "$uid" -- "$node" || exit 1
	done
fi
install_alias || { echo "Cannot update the USB device path" >&2; exit 5; }
echo "$device"
