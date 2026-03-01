//! The status notifier item on the session bus.
//!
//! Panels differ in which parts of the StatusNotifierItem specification they
//! read, so the item offers all of them the way libappindicator does: icon
//! files referenced by absolute path, the same icon as pixmaps, every
//! optional property, and a `com.canonical.dbusmenu` menu for hosts that
//! only open menus.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use tokio::sync::mpsc;
use zbus::{OwnedObjectPath, OwnedVariant, Variant};

use super::{ENTRIES, TrayEvent};
use crate::i18n::tr;

const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// The item served on the session bus until dropped.
pub(super) struct Backend {
    service: tokio::task::JoinHandle<()>,
    icons: Option<Arc<Icons>>,
}

impl Backend {
    pub(super) fn start(
        events: mpsc::UnboundedSender<TrayEvent>,
        runtime: &tokio::runtime::Handle,
    ) -> Self {
        let icons = match Icons::create() {
            Ok(icons) => Some(Arc::new(icons)),
            Err(error) => {
                log::warn!("Cannot write the tray icon: {error}");
                None
            }
        };
        let served = icons.clone();
        let service = runtime.spawn(async move {
            let Some(icons) = served else {
                return;
            };
            if let Err(error) = serve(events, icons).await {
                log::warn!("Cannot show the tray icon: {error}");
            }
        });
        Self { service, icons }
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        self.service.abort();
        if let Some(icons) = &self.icons {
            icons.remove();
        }
    }
}

/// Icon files and pixmaps, created once per run.
#[derive(Debug)]
pub(super) struct Icons {
    directory: PathBuf,
    file: PathBuf,
    pixmaps: Vec<Pixmap>,
}

type Pixmap = (i32, i32, Vec<u8>);

impl Icons {
    /// Writes the icon into a private directory under the runtime directory.
    pub(super) fn create() -> std::io::Result<Self> {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let directory = base.join(format!("rustyfunplayer-tray-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let file = directory.join("rustyfunplayer-tray.png");
        crate::assets::app_icon(64)
            .ok_or_else(|| std::io::Error::other("cannot render the application icon"))?
            .save_with_format(&file, image::ImageFormat::Png)
            .map_err(std::io::Error::other)?;
        Ok(Self {
            directory,
            file,
            pixmaps: [16, 22, 24, 32, 48, 64]
                .into_iter()
                .filter_map(pixmap)
                .collect(),
        })
    }

    pub(super) fn remove(&self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// The icon in ARGB32 network byte order.
fn pixmap(size: i32) -> Option<Pixmap> {
    let data = crate::assets::app_icon(size as u32)?
        .pixels()
        .flat_map(|pixel| {
            let [red, green, blue, alpha] = pixel.0;
            [alpha, red, green, blue]
        })
        .collect();
    Some((size, size, data))
}

/// Icon name, icon pixmaps, title and description.
type ToolTip = (String, Vec<Pixmap>, String, String);

struct Item {
    events: mpsc::UnboundedSender<TrayEvent>,
    icon: String,
    icon_directory: String,
    pixmaps: Arc<Vec<Pixmap>>,
}

impl Item {
    fn controls(&self, x: i32, y: i32) {
        // Hosts without a pointer position send zeroes.
        let at = (x != 0 || y != 0).then_some((x, y));
        let _ = self.events.send(TrayEvent::Controls(at));
    }
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    fn activate(&self, x: i32, y: i32) {
        self.controls(x, y);
    }

    fn secondary_activate(&self, x: i32, y: i32) {
        self.controls(x, y);
    }

    fn context_menu(&self, x: i32, y: i32) {
        self.controls(x, y);
    }

    fn scroll(&self, _delta: i32, _orientation: &str) {}

    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> &str {
        "rustyfunplayer"
    }

    #[zbus(property)]
    fn title(&self) -> &str {
        crate::APP_NAME
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "Active"
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    /// An absolute file path works in hosts that resolve theme names, hosts
    /// that load files, and the libappindicator convention many follow.
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        &self.icon
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> &str {
        &self.icon_directory
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<Pixmap> {
        self.pixmaps.as_ref().clone()
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn overlay_icon_pixmap(&self) -> Vec<Pixmap> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Vec<Pixmap> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_movie_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(MENU_PATH).unwrap_or_default()
    }

    #[zbus(property)]
    fn tool_tip(&self) -> ToolTip {
        (
            self.icon.clone(),
            Vec::new(),
            crate::APP_NAME.into(),
            tr().msg_ui_tray_tooltip(),
        )
    }
}

type Properties = HashMap<String, OwnedVariant>;
type Layout = (i32, Properties, Vec<OwnedVariant>);

fn value(value: impl Into<Variant<'static>>) -> OwnedVariant {
    // Plain strings, booleans and numbers always convert.
    OwnedVariant::try_from(value.into()).unwrap_or_else(|_| OwnedVariant::from(0_i32))
}

fn entry_properties(id: i32) -> Properties {
    let mut properties = Properties::new();
    match ENTRIES.iter().find(|entry| entry.0 == id) {
        Some((_, _, None)) => {
            properties.insert("type".into(), value("separator"));
        }
        Some((_, label, Some(_))) => {
            properties.insert("label".into(), value(label()));
            properties.insert("enabled".into(), value(true));
            properties.insert("visible".into(), value(true));
        }
        None => {
            properties.insert("children-display".into(), value("submenu"));
        }
    }
    properties
}

fn layout() -> Layout {
    let children = ENTRIES
        .iter()
        .map(|&(id, ..)| {
            let child: Layout = (id, entry_properties(id), Vec::new());
            OwnedVariant::try_from(Variant::from(child))
                .unwrap_or_else(|_| OwnedVariant::from(0_i32))
        })
        .collect();
    (0, entry_properties(0), children)
}

struct Menu {
    events: mpsc::UnboundedSender<TrayEvent>,
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl Menu {
    fn get_layout(&self, _parent: i32, _depth: i32, _properties: Vec<String>) -> (u32, Layout) {
        (1, layout())
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _properties: Vec<String>,
    ) -> Vec<(i32, Properties)> {
        let ids = if ids.is_empty() {
            ENTRIES.iter().map(|entry| entry.0).collect()
        } else {
            ids
        };
        ids.into_iter()
            .map(|id| (id, entry_properties(id)))
            .collect()
    }

    fn get_property(&self, id: i32, name: String) -> OwnedVariant {
        entry_properties(id)
            .remove(&name)
            .unwrap_or_else(|| value(""))
    }

    fn event(&self, id: i32, event: String, _data: OwnedVariant, _timestamp: u32) {
        if event == "clicked"
            && let Some((_, _, Some(action))) = ENTRIES.iter().find(|entry| entry.0 == id)
        {
            let _ = self.events.send(*action);
        }
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedVariant, u32)>) -> Vec<i32> {
        for (id, event, data, timestamp) in events {
            self.event(id, event, data, timestamp);
        }
        Vec::new()
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> (Vec<i32>, Vec<i32>) {
        (Vec::new(), Vec::new())
    }

    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn text_direction(&self) -> &str {
        "ltr"
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        "normal"
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Serves the item until the task is aborted, registering again whenever a
/// panel provides a new watcher.
async fn serve(events: mpsc::UnboundedSender<TrayEvent>, icons: Arc<Icons>) -> zbus::Result<()> {
    use futures_util::StreamExt;

    let name = format!("org.kde.StatusNotifierItem-{}-1", std::process::id());
    let item = Item {
        events: events.clone(),
        icon: icons.file.to_string_lossy().into_owned(),
        icon_directory: icons.directory.to_string_lossy().into_owned(),
        pixmaps: Arc::new(icons.pixmaps.clone()),
    };
    let connection = zbus::connection::Builder::session()
        .name(name.as_str())
        .serve_at(ITEM_PATH, item)
        .serve_at(MENU_PATH, Menu { events })
        .build()
        .await?;
    let bus = zbus::fdo::DBusProxy::new(&connection).await?;
    let mut watchers = bus
        .receive_name_owner_changed_with_args(&[(0, WATCHER)])
        .await?;
    loop {
        if let Err(error) = connection
            .call_method(
                Some(WATCHER),
                "/StatusNotifierWatcher",
                Some(WATCHER),
                "RegisterStatusNotifierItem",
                &(name.as_str(),),
            )
            .await
        {
            log::info!("No status notifier host yet: {error}");
        }
        loop {
            let Some(signal) = watchers.next().await else {
                return Ok(());
            };
            if signal.args().is_ok_and(|args| args.new_owner.is_some()) {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixmaps_are_argb_and_antialiased() {
        let Some((width, height, data)) = pixmap(22) else {
            panic!("the application icon must render");
        };
        assert_eq!((width, height), (22, 22));
        assert_eq!(data.len(), 22 * 22 * 4);
        // Transparent corner, opaque center.
        assert_eq!(data[0], 0);
        let center = ((11 * 22 + 11) * 4) as usize;
        assert_eq!(data[center], 255);
        let alphas: std::collections::BTreeSet<u8> = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[0])
            .collect();
        assert!(alphas.len() > 2, "edges blend");
    }

    #[test]
    fn the_menu_layout_lists_every_entry() {
        let (id, properties, children) = layout();
        assert_eq!(id, 0);
        assert!(properties.contains_key("children-display"));
        assert_eq!(children.len(), ENTRIES.len());
        assert!(entry_properties(3).contains_key("type"));
        assert!(entry_properties(1).contains_key("label"));
    }

    #[test]
    fn menu_clicks_send_their_action() {
        let (send, mut receive) = mpsc::unbounded_channel();
        let menu = Menu { events: send };
        menu.event(2, "clicked".into(), value(0_i32), 0);
        menu.event(4, "hovered".into(), value(0_i32), 0);
        menu.event(3, "clicked".into(), value(0_i32), 0);
        assert_eq!(receive.try_recv(), Ok(TrayEvent::OpenWindow));
        assert!(receive.try_recv().is_err());
    }

    #[test]
    fn icons_are_written_as_png() -> std::io::Result<()> {
        let icons = Icons::create()?;
        let bytes = std::fs::read(&icons.file)?;
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        icons.remove();
        assert!(!icons.directory.exists());
        Ok(())
    }
}
