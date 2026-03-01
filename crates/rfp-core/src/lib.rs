//! Deterministic RustyFunPlayer behavior, independent of rendering and transport scheduling.

/// Declares internal stages that differential probes also call. They are
/// crate-private unless the non-default `oracle` feature exports them.
macro_rules! oracle_modules {
    ($($module:ident),* $(,)?) => {$(
        #[cfg(feature = "oracle")]
        pub mod $module;
        #[cfg(not(feature = "oracle"))]
        pub(crate) mod $module;
    )*};
}
pub(crate) use oracle_modules;

pub mod axis;
pub mod device;
mod formatting;
pub mod keyframes;
pub mod math;
pub mod media;
pub mod number;
pub mod output;
pub mod playback;
pub mod script;
mod search;
pub mod tcode;
pub mod text;
pub mod time;
