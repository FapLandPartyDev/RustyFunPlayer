//! The status item in the macOS menu bar: the counterpart of the Linux
//! status notifier item.
//!
//! A primary click on the item toggles the popover. A secondary click, or a
//! click with Control held, opens a menu with the Linux menu's entries.
#![allow(
    unsafe_code,
    reason = "AppKit's target-action callbacks need an Objective-C class and selectors"
)]

use std::cell::OnceCell;

use gpui::DisplayId;
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSEventMask, NSEventModifierFlags, NSEventType, NSImage, NSMenu, NSMenuItem,
    NSSquareStatusItemLength, NSStatusBar, NSStatusItem,
};
use objc2_core_graphics::{CGDisplayBounds, CGMainDisplayID};
use objc2_foundation::{NSData, NSSize, NSString, ns_string};
use tokio::sync::mpsc;

use super::{ENTRIES, TrayEvent, menu_bar};
use crate::i18n::tr;

/// The icon's size in points; the PNG holds twice as many pixels for
/// Retina displays.
const ICON_POINTS: f64 = 16.0;

/// What the item's target reaches when AppKit calls it.
struct Ivars {
    events: mpsc::UnboundedSender<TrayEvent>,
    item: OnceCell<Retained<NSStatusItem>>,
    menu: OnceCell<Retained<NSMenu>>,
}

define_class!(
    // SAFETY:
    // - NSObject has no subclassing requirements.
    // - `Target` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustyFunPlayerStatusItemTarget"]
    #[ivars = Ivars]
    struct Target;

    impl Target {
        #[unsafe(method(itemClicked:))]
        fn item_clicked(&self, _sender: Option<&AnyObject>) {
            let mtm = self.mtm();
            let secondary = NSApplication::sharedApplication(mtm)
                .currentEvent()
                .is_some_and(|event| {
                    event.r#type() == NSEventType::RightMouseUp
                        || event.modifierFlags().contains(NSEventModifierFlags::Control)
                });
            if secondary {
                self.show_menu(mtm);
            } else {
                let _ = self.ivars().events.send(TrayEvent::Controls(None));
            }
        }

        #[unsafe(method(entryChosen:))]
        fn entry_chosen(&self, sender: Option<&NSMenuItem>) {
            let Some(id) = sender.and_then(|item| i32::try_from(item.tag()).ok()) else {
                return;
            };
            if let Some(event) = super::entry_event(id) {
                let _ = self.ivars().events.send(event);
            }
        }
    }

    unsafe impl NSObjectProtocol for Target {}
);

impl Target {
    fn new(events: mpsc::UnboundedSender<TrayEvent>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(Ivars {
            events,
            item: OnceCell::new(),
            menu: OnceCell::new(),
        });
        // SAFETY: NSObject's `init` takes no arguments and returns the
        // initialized object.
        unsafe { msg_send![super(this), init] }
    }

    /// Opens the menu under the item. A status item with a menu opens it on
    /// a click instead of sending its action, so the menu is attached only
    /// while it shows.
    fn show_menu(&self, mtm: MainThreadMarker) {
        let (Some(item), Some(menu)) = (self.ivars().item.get(), self.ivars().menu.get()) else {
            return;
        };
        let Some(button) = item.button(mtm) else {
            return;
        };
        item.setMenu(Some(menu));
        // SAFETY: `performClick:` accepts a nil sender. It returns after the
        // menu closes.
        unsafe { button.performClick(None) };
        item.setMenu(None);
    }
}

/// The menu with the entries of the Linux menu.
fn menu(target: &Target, mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str(crate::APP_NAME));
    menu.setAutoenablesItems(false);
    for (id, label, event) in ENTRIES {
        if event.is_none() {
            menu.addItem(&NSMenuItem::separatorItem(mtm));
            continue;
        }
        // SAFETY: the target class defines `entryChosen:`, taking the
        // chosen menu item.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                mtm.alloc(),
                &NSString::from_str(&label()),
                Some(sel!(entryChosen:)),
                ns_string!(""),
            )
        };
        item.setTag(id as isize);
        // SAFETY: the target outlives the menu: both live in `Backend`,
        // which removes the item before releasing them.
        unsafe { item.setTarget(Some(target)) };
        menu.addItem(&item);
    }
    menu
}

/// The symbolic icon as a template image, which AppKit tints for the menu
/// bar's appearance.
fn template_image() -> Option<Retained<NSImage>> {
    let png = menu_bar::template_png((ICON_POINTS * 2.0) as u32)?;
    let data = NSData::with_bytes(&png);
    let image = NSImage::initWithData(NSImage::alloc(), &data)?;
    image.setSize(NSSize::new(ICON_POINTS, ICON_POINTS));
    image.setTemplate(true);
    Some(image)
}

/// A shown status item and the target of its actions.
struct StatusItem {
    item: Retained<NSStatusItem>,
    _target: Retained<Target>,
}

impl StatusItem {
    fn show(events: mpsc::UnboundedSender<TrayEvent>, mtm: MainThreadMarker) -> Option<Self> {
        let target = Target::new(events, mtm);
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSSquareStatusItemLength);
        let Some(button) = item.button(mtm) else {
            NSStatusBar::systemStatusBar().removeStatusItem(&item);
            log::warn!("The menu bar offers no status item button");
            return None;
        };
        match template_image() {
            Some(image) => button.setImage(Some(&image)),
            None => {
                log::warn!("Cannot render the status item icon");
                button.setTitle(&NSString::from_str(crate::APP_NAME));
            }
        }
        button.setToolTip(Some(&NSString::from_str(&tr().msg_ui_tray_tooltip())));
        // SAFETY: the target class defines `itemClicked:`, taking the
        // sender. The button keeps a weak reference to the target, which
        // `StatusItem` keeps alive until the item is removed.
        unsafe {
            button.setTarget(Some(&target));
            button.setAction(Some(sel!(itemClicked:)));
        }
        button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
        let _ = target.ivars().menu.set(menu(&target, mtm));
        let _ = target.ivars().item.set(item.clone());
        Some(Self {
            item,
            _target: target,
        })
    }

    /// The item's button in global display coordinates.
    fn frame(&self, mtm: MainThreadMarker) -> Option<menu_bar::Rect> {
        let button = self.item.button(mtm)?;
        let window = button.window()?;
        let frame = window.convertRectToScreen(button.convertRect_toView(button.bounds(), None));
        // AppKit measures from the primary display's bottom left, upward.
        let primary = CGDisplayBounds(CGMainDisplayID());
        Some(menu_bar::Rect {
            x: frame.origin.x,
            y: primary.size.height - frame.origin.y - frame.size.height,
            width: frame.size.width,
            height: frame.size.height,
        })
    }
}

impl Drop for StatusItem {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

/// The status item while the tray setting is on; it leaves the menu bar
/// when dropped.
pub(super) struct Backend {
    item: Option<StatusItem>,
}

impl Backend {
    pub(super) fn start(
        events: mpsc::UnboundedSender<TrayEvent>,
        _: &tokio::runtime::Handle,
    ) -> Self {
        let item = match MainThreadMarker::new() {
            Some(mtm) => StatusItem::show(events, mtm),
            None => {
                log::warn!("The menu bar status item can only start on the main thread");
                None
            }
        };
        Self { item }
    }

    /// Where the popover opens under the item: the item's display and the
    /// origin relative to it.
    pub(super) fn popover_origin(
        &self,
        displays: &[DisplayId],
        size: (f32, f32),
    ) -> Option<(DisplayId, (f32, f32))> {
        let mtm = MainThreadMarker::new()?;
        let frame = self.item.as_ref()?.frame(mtm)?;
        let bounds = displays.iter().filter_map(|&display| {
            let id = u32::try_from(u64::from(display)).ok()?;
            let bounds = CGDisplayBounds(id);
            Some((
                display,
                menu_bar::Rect {
                    x: bounds.origin.x,
                    y: bounds.origin.y,
                    width: bounds.size.width,
                    height: bounds.size.height,
                },
            ))
        });
        let (display, bounds) = menu_bar::display_under(frame, bounds)?;
        Some((display, menu_bar::popover_origin(frame, bounds, size)))
    }
}
