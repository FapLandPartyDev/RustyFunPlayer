use std::{io, time::Duration};

use rfp_adapters::outputs::serial::{self, DataBits, FlowControl, Parity, StickParity, StopBits};
use serde::{Deserialize, Serialize};

use crate::i18n::tr;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::app) enum SerialParity {
    #[default]
    None,
    Odd,
    Even,
    Mark,
    Space,
}

impl SerialParity {
    pub const ALL: [Self; 5] = [Self::None, Self::Odd, Self::Even, Self::Mark, Self::Space];

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Odd => "Odd",
            Self::Even => "Even",
            Self::Mark => "Mark",
            Self::Space => "Space",
        }
    }

    /// The name shown in the interface. [`Self::label`] is the upstream name
    /// that saved settings use.
    pub fn display_name(self) -> String {
        match self {
            Self::None => tr().msg_output_serial_parity_none(),
            Self::Odd => tr().msg_output_serial_parity_odd(),
            Self::Even => tr().msg_output_serial_parity_even(),
            Self::Mark => tr().msg_output_serial_parity_mark(),
            Self::Space => tr().msg_output_serial_parity_space(),
        }
    }

    pub const fn supported(self) -> bool {
        cfg!(any(target_os = "linux", target_os = "macos"))
            || !matches!(self, Self::Mark | Self::Space)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::app) enum SerialStopBits {
    #[default]
    One,
    Two,
    OnePointFive,
}

impl SerialStopBits {
    pub const ALL: [Self; 3] = [Self::One, Self::Two, Self::OnePointFive];

    pub const fn label(self) -> &'static str {
        match self {
            Self::One => "One",
            Self::Two => "Two",
            Self::OnePointFive => "OnePointFive",
        }
    }

    /// The name shown in the interface. [`Self::label`] is the upstream name
    /// that saved settings use.
    pub fn display_name(self) -> String {
        match self {
            Self::One => tr().msg_output_serial_stop_bits_one(),
            Self::Two => tr().msg_output_serial_stop_bits_two(),
            Self::OnePointFive => tr().msg_output_serial_stop_bits_one_point_five(),
        }
    }

    pub const fn supported(self, data_bits: u8) -> bool {
        !matches!(self, Self::OnePointFive)
            || (cfg!(any(target_os = "linux", target_os = "macos")) && data_bits == 5)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::app) enum SerialHandshake {
    #[default]
    None,
    XonXoff,
    RequestToSend,
    RequestToSendXonXoff,
}

impl SerialHandshake {
    pub const ALL: [Self; 4] = [
        Self::None,
        Self::XonXoff,
        Self::RequestToSend,
        Self::RequestToSendXonXoff,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::XonXoff => "XOnXOff",
            Self::RequestToSend => "RequestToSend",
            Self::RequestToSendXonXoff => "RequestToSendXOnXOff",
        }
    }

    /// The name shown in the interface. [`Self::label`] is the upstream name
    /// that saved settings use.
    pub fn display_name(self) -> String {
        match self {
            Self::None => tr().msg_output_serial_handshake_none(),
            Self::XonXoff => tr().msg_output_serial_handshake_xon_xoff(),
            Self::RequestToSend => tr().msg_output_serial_handshake_rts(),
            Self::RequestToSendXonXoff => tr().msg_output_serial_handshake_rts_xon_xoff(),
        }
    }

    pub const fn supported(self) -> bool {
        cfg!(any(target_os = "linux", target_os = "macos"))
            || !matches!(self, Self::RequestToSendXonXoff)
    }

    pub const fn automatic_rts(self) -> bool {
        matches!(self, Self::RequestToSend | Self::RequestToSendXonXoff)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(in crate::app) struct SerialLine {
    pub parity: SerialParity,
    pub stop_bits: SerialStopBits,
    pub data_bits: u8,
    pub handshake: SerialHandshake,
    pub enable_dtr: bool,
    pub enable_rts: bool,
    pub read_timeout_ms: i32,
    pub write_timeout_ms: i32,
}

impl Default for SerialLine {
    fn default() -> Self {
        Self {
            parity: SerialParity::None,
            stop_bits: SerialStopBits::One,
            data_bits: 8,
            handshake: SerialHandshake::None,
            enable_dtr: true,
            enable_rts: true,
            read_timeout_ms: 250,
            write_timeout_ms: 250,
        }
    }
}

impl SerialLine {
    pub(in crate::app) fn validate(self) -> io::Result<()> {
        if !(5..=8).contains(&self.data_bits)
            || !self.parity.supported()
            || !self.stop_bits.supported(self.data_bits)
            || !self.handshake.supported()
            || self.read_timeout_ms < -1
            || self.write_timeout_ms < -1
            || self.write_timeout_ms == 0
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                tr().msg_output_serial_line_unsupported(),
            ));
        }
        Ok(())
    }

    pub(in crate::app) fn apply(self, settings: &mut serial::SerialSettings, preserve_pins: bool) {
        settings.data_bits = match self.data_bits {
            5 => DataBits::Five,
            6 => DataBits::Six,
            7 => DataBits::Seven,
            _ => DataBits::Eight,
        };
        settings.stop_bits = match self.stop_bits {
            SerialStopBits::One => StopBits::One,
            SerialStopBits::Two | SerialStopBits::OnePointFive => StopBits::Two,
        };
        (settings.parity, settings.stick_parity) = match self.parity {
            SerialParity::None => (Parity::None, None),
            SerialParity::Odd => (Parity::Odd, None),
            SerialParity::Even => (Parity::Even, None),
            SerialParity::Mark => (Parity::None, Some(StickParity::Mark)),
            SerialParity::Space => (Parity::None, Some(StickParity::Space)),
        };
        settings.flow_control = match self.handshake {
            SerialHandshake::None => FlowControl::None,
            SerialHandshake::XonXoff => FlowControl::Software,
            SerialHandshake::RequestToSend | SerialHandshake::RequestToSendXonXoff => {
                FlowControl::Hardware
            }
        };
        settings.combined_flow_control = self.handshake == SerialHandshake::RequestToSendXonXoff;
        settings.dtr = (!preserve_pins).then_some(self.enable_dtr);
        settings.rts = (!preserve_pins).then_some(self.enable_rts);
        settings.read_timeout = u64::try_from(self.read_timeout_ms)
            .ok()
            .map(Duration::from_millis);
        settings.write_timeout = u64::try_from(self.write_timeout_ms)
            .ok()
            .map(Duration::from_millis);
    }
}
