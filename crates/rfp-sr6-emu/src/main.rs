//! `rfp-sr6-emu`: a live SR6 running Tempest TCode v0.4. See README.md.

use std::process::ExitCode;

#[cfg(not(target_os = "linux"))]
fn main() -> ExitCode {
    eprintln!("rfp-sr6-emu runs on Linux only");
    ExitCode::FAILURE
}

#[cfg(target_os = "linux")]
fn main() -> ExitCode {
    use rfp_sr6_emu::options::{self, Parsed, USAGE};

    let options = match options::parse(std::env::args().skip(1)) {
        Ok(Parsed::Run(options)) => *options,
        Ok(Parsed::Help) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("error: {error}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rfp-sr6-emu: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "linux")]
fn run(options: rfp_sr6_emu::options::Options) -> std::io::Result<()> {
    use std::io::Write;

    use nix::sys::{
        signal::{SigSet, Signal},
        signalfd::{SfdFlags, SignalFd},
    };
    use rfp_sr6_emu::{emulator::Emulator, funlink};

    // SIGINT and SIGTERM end the run through a signalfd, so the report is written.
    let mut signals = SigSet::empty();
    signals.add(Signal::SIGINT);
    signals.add(Signal::SIGTERM);
    signals.thread_block()?;
    let signal_fd = SignalFd::with_flags(&signals, SfdFlags::SFD_NONBLOCK | SfdFlags::SFD_CLOEXEC)?;

    let funlink = options.funlink.clone().map(|name| {
        let id = options
            .funlink_id
            .clone()
            .unwrap_or_else(|| "rfp-sr6-emu".to_owned());
        let mut ports = funlink::Ports::from_environment();
        ports.beacon = options.funlink_port.unwrap_or(ports.beacon);
        ports.mdns = options.funlink_mdns_port.unwrap_or(ports.mdns);
        (name, id, ports)
    });
    let mut emulator = Emulator::start(options)?;
    // Announced once the transports are bound, so the record names their ports.
    let announcer = match funlink {
        Some((name, id, ports)) => Some(funlink::Announcer::start(
            funlink::Record::new(&name, &id, &emulator.ports()),
            ports,
        )?),
        None => None,
    };
    let mut stdout = std::io::stdout();
    writeln!(stdout, "{}", emulator.ready_line())?;
    stdout.flush()?;
    let result = emulator.run(&mut || matches!(signal_fd.read_signal(), Ok(Some(_))));
    // Goodbye on SIGINT, SIGTERM or the end of --duration.
    if let Some(announcer) = announcer {
        announcer.stop();
    }
    result
}
