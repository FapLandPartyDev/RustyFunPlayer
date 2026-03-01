use std::{collections::BTreeMap, io};

use x11rb::{
    protocol::{
        Event,
        xinput::{self, ConnectionExt as _, DeviceClassData, Fp3232, ScrollType, XIEventMask},
    },
    rust_connection::RustConnection,
};

use super::raw_events::{ALL_DEVICES, ALL_MASTER_DEVICES, RawEvents};

#[derive(Clone, Copy, Debug)]
pub(in crate::app) enum PointerEvent {
    Button(&'static str, bool),
    Motion { delta: [f64; 2], wheel: [f64; 2] },
    TopologyChanged,
}

#[derive(Clone, Copy)]
enum Axis {
    Motion(usize),
    Scroll { index: usize, scale: f64 },
}

struct Valuator {
    axis: Axis,
    previous: Option<f64>,
}

impl Valuator {
    fn change(&mut self, raw: f64) -> f64 {
        match &mut self.previous {
            Some(previous) => raw - std::mem::replace(previous, raw),
            None => raw,
        }
    }
}

type Valuators = BTreeMap<(u16, usize), Valuator>;

pub(in crate::app) struct Pointer {
    events: RawEvents,
    axes: Valuators,
}

impl Pointer {
    pub fn connect() -> io::Result<Self> {
        let connection = RawEvents::connect(&[
            xinput::EventMask {
                deviceid: ALL_MASTER_DEVICES,
                mask: vec![
                    XIEventMask::RAW_BUTTON_PRESS
                        | XIEventMask::RAW_BUTTON_RELEASE
                        | XIEventMask::RAW_MOTION,
                ],
            },
            xinput::EventMask {
                deviceid: ALL_DEVICES,
                mask: vec![XIEventMask::HIERARCHY | XIEventMask::DEVICE_CHANGED],
            },
        ])?;
        let axes = valuators(&connection)?;
        Ok(Self {
            events: RawEvents::new(connection)?,
            axes,
        })
    }

    pub async fn next(&mut self) -> io::Result<PointerEvent> {
        loop {
            let event = match self.events.next().await? {
                Event::XinputRawButtonPress(event) => self.button(event, true),
                Event::XinputRawButtonRelease(event) => self.button(event, false),
                Event::XinputRawMotion(event) => Some(self.motion(event)),
                Event::XinputHierarchy(_) => {
                    self.axes = valuators(self.events.connection())?;
                    Some(PointerEvent::TopologyChanged)
                }
                Event::XinputDeviceChanged(_) => {
                    self.axes = valuators(self.events.connection())?;
                    None
                }
                _ => None,
            };
            if let Some(event) = event {
                return Ok(event);
            }
        }
    }

    fn button(&self, raw: xinput::RawButtonPressEvent, pressed: bool) -> Option<PointerEvent> {
        let name = match raw.detail {
            1 => "Left",
            2 => "Middle",
            3 => "Right",
            8 => "XButton1",
            9 => "XButton2",
            4..=7 if pressed => {
                let index = usize::from(raw.detail >= 6);
                let has_scroll_axis = self
                    .axes
                    .range((raw.sourceid, 0)..=(raw.sourceid, usize::MAX))
                    .any(|(_, axis)| matches!(axis.axis, Axis::Scroll { index: n, .. } if n == index));
                if has_scroll_axis
                    && raw
                        .flags
                        .contains(xinput::PointerEventFlags::POINTER_EMULATED)
                {
                    return None;
                }
                let mut wheel = [0.0; 2];
                wheel[index] = if matches!(raw.detail, 4 | 7) {
                    1.0
                } else {
                    -1.0
                };
                return Some(PointerEvent::Motion {
                    delta: [0.0; 2],
                    wheel,
                });
            }
            _ => return None,
        };
        Some(PointerEvent::Button(name, pressed))
    }

    fn motion(&mut self, raw: xinput::RawMotionEvent) -> PointerEvent {
        let mut delta = [0.0; 2];
        let mut wheel = [0.0; 2];
        let indices = raw
            .valuator_mask
            .iter()
            .enumerate()
            .flat_map(|(word, mask)| {
                (0..32).filter_map(move |bit| (mask & (1 << bit) != 0).then_some(word * 32 + bit))
            });
        for (index, raw_value) in indices.zip(raw.axisvalues_raw) {
            let raw_value = fixed(raw_value);
            let Some(axis) = self.axes.get_mut(&(raw.sourceid, index)) else {
                continue;
            };
            let change = axis.change(raw_value);
            match axis.axis {
                Axis::Motion(index) => delta[index] = change,
                Axis::Scroll { index, scale } => wheel[index] = change * scale,
            }
        }
        PointerEvent::Motion { delta, wheel }
    }
}

fn valuators(connection: &RustConnection) -> io::Result<Valuators> {
    let mut map = BTreeMap::new();
    let reply = connection
        .xinput_xi_query_device(ALL_DEVICES)
        .map_err(io::Error::other)?
        .reply()
        .map_err(io::Error::other)?;
    for device in reply.infos {
        for class in &device.classes {
            if let DeviceClassData::Valuator(axis) = &class.data {
                let number = usize::from(axis.number);
                if number < 2 {
                    let previous =
                        (axis.mode == xinput::ValuatorMode::ABSOLUTE).then(|| fixed(axis.value));
                    map.insert(
                        (class.sourceid, number),
                        Valuator {
                            axis: Axis::Motion(number),
                            previous,
                        },
                    );
                }
            }
        }
        for class in &device.classes {
            let DeviceClassData::Scroll(scroll) = &class.data else {
                continue;
            };
            let scale = fixed(scroll.increment);
            if scale == 0.0 {
                continue;
            }
            let (index, sign) = match scroll.scroll_type {
                ScrollType::VERTICAL => (0, -1.0),
                ScrollType::HORIZONTAL => (1, 1.0),
                _ => continue,
            };
            let initial = device.classes.iter().find_map(|class| {
                let DeviceClassData::Valuator(axis) = &class.data else {
                    return None;
                };
                (axis.number == scroll.number && axis.mode == xinput::ValuatorMode::ABSOLUTE)
                    .then(|| fixed(axis.value))
            });
            map.insert(
                (class.sourceid, usize::from(scroll.number)),
                Valuator {
                    axis: Axis::Scroll {
                        index,
                        scale: sign / scale,
                    },
                    previous: initial,
                },
            );
        }
    }
    Ok(map)
}

fn fixed(value: Fp3232) -> f64 {
    f64::from(value.integral) + f64::from(value.frac) / 4_294_967_296.0
}
