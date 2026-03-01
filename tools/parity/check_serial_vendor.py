#!/usr/bin/env python3
"""Verify the documented native serial changes against the original package."""

import json
from pathlib import Path

from vendor_files import verify_package

ROOT = Path(__file__).resolve().parents[2]


def patched(crate, path, data):
    if crate != "serialport":
        raise ValueError("Unexpected serial package")
    if path == "src/posix/enumerate.rs":
        original = (
            b"            for path in sys_path.read_dir()"
            b""".expect("/sys/class/tty/ doesn't exist on this system") {\n"""
        )
        if data.count(original) != 1:
            raise ValueError("Original Linux serial enumeration guard changed")
        data = data.replace(
            original,
            b"""            // RustyFunPlayer patch: missing sysfs is an empty device list.
            let entries = match sys_path.read_dir() {
                Ok(entries) => entries,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(vec),
                Err(error) => return Err(error.into()),
            };
            for path in entries {
""",
        )
    elif path == "src/posix/poll.rs":
        original = b"Some(e) if e == events => return Ok(()),"
        if data.count(original) != 1:
            raise ValueError("Original serial readiness guard changed")
        data = data.replace(
            original,
            b"""Some(e)
            if e.contains(events)
                && !e.intersects(PollFlags::POLLERR | PollFlags::POLLNVAL) =>
        {
            return Ok(());
        }""",
        )
        data = b"// RustyFunPlayer patch: service ready I/O on hangup; keep ERR/NVAL precedence.\n" + data
    elif path == "src/posix/ioctl.rs":
        original = b"""    unsafe { raw::iossiospeed(fd, baud_rate) }
        .map(|_| ())
        .map_err(|e| e.into())
"""
        if data.count(original) != 1:
            raise ValueError("Original macOS serial speed ioctl changed")
        data = data.replace(
            original,
            b"""    match unsafe { raw::iossiospeed(fd, baud_rate) } {
        Ok(_) => Ok(()),
        // RustyFunPlayer patch: pseudo-terminals reject IOSSIOSPEED with ENOTTY.
        // Their termios speed field accepts any rate, so store it there instead.
        Err(nix::errno::Errno::ENOTTY) => {
            let mut termios = std::mem::MaybeUninit::uninit();
            nix::errno::Errno::result(unsafe { libc::tcgetattr(fd, termios.as_mut_ptr()) })?;
            let mut termios = unsafe { termios.assume_init() };
            nix::errno::Errno::result(unsafe { libc::cfsetspeed(&mut termios, *baud_rate) })?;
            nix::errno::Errno::result(unsafe { libc::tcsetattr(fd, libc::TCSANOW, &termios) })?;
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
""",
        )
    elif path == "src/posix/tty.rs":
        imports = b"use nix::fcntl::{fcntl, FcntlArg, OFlag};"
        marker = b"    /// Returns the exclusivity of the port\n"
        if data.count(imports) != 1 or data.count(marker) != 1:
            raise ValueError("Original serial descriptor configuration changed")
        data = data.replace(
            imports,
            b"// RustyFunPlayer patch: expose nonblocking mode and native RTS query "
            + b"for connection-owned I/O.\n"
            + imports,
        ).replace(
            marker,
            b"""    /// Sets native nonblocking mode without changing other descriptor flags.
    ///
    /// Read/write readiness waits still use the configured timeout. With this
    /// mode enabled, callers must handle partial I/O and `WouldBlock`, and can
    /// enforce one deadline across an entire frame. Cloned ports share this mode.
    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
        let mut flags = OFlag::from_bits_truncate(fcntl(self.fd, FcntlArg::F_GETFL)?);
        flags.set(OFlag::O_NONBLOCK, nonblocking);
        fcntl(self.fd, FcntlArg::F_SETFL(flags))?;
        Ok(())
    }

    /// Reads native RTS state before the connection constructor applies it.
    pub fn read_request_to_send(&mut self) -> Result<bool> {
        self.read_pin(ioctl::SerialLines::REQUEST_TO_SEND)
    }

"""
            + marker,
        )
    return data


def main():
    pin = json.loads((ROOT / "vendor/serialport.json").read_text())
    if pin["Crate"] != "serialport" or pin["Version"] != "4.10.1":
        raise ValueError("Serial package pin differs")
    count = verify_package(ROOT, pin, patched)
    print(f"Verified {count} serial package files with only the documented serial changes")


if __name__ == "__main__":
    main()
