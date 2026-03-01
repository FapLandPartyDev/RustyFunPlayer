//! Scripts a media source may play next, published so that outputs which
//! upload whole scripts can prepare them before they are needed.

use std::sync::Arc;

use rfp_core::keyframes::Keyframes;
use tokio::sync::watch;

/// One playable item, such as an EDI scene, with its scripts as the player
/// will load them.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogScene {
    /// Each script with the name that tells its axis apart within the
    /// catalog, such as an EDI file suffix. The main script uses `""`.
    pub scripts: Vec<(Arc<str>, Arc<Keyframes>)>,
    /// The item's length in seconds.
    pub duration: f64,
    /// Whether the source repeats the item when it ends.
    pub looped: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScriptCatalog {
    pub scenes: Vec<CatalogScene>,
}

pub type CatalogSender = watch::Sender<Option<Arc<ScriptCatalog>>>;
pub type CatalogReceiver = watch::Receiver<Option<Arc<ScriptCatalog>>>;

/// A channel with no catalog published yet.
pub fn channel() -> (CatalogSender, CatalogReceiver) {
    watch::channel(None)
}
