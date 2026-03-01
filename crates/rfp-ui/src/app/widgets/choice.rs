//! Dropdown menus over a fixed set of choices. Each caller keeps its own
//! trigger button, so every dropdown retains its established look.

use gpui::{App, SharedString, Window};
use gpui_component::menu::{PopupMenu, PopupMenuItem};

/// Adds one item per choice to `menu`, checking those `checked` accepts, and
/// calls `select` with the clicked choice.
pub(in crate::app) fn choice_items<T: Clone + 'static, L: Into<SharedString>>(
    menu: PopupMenu,
    choices: impl IntoIterator<Item = (T, L)>,
    checked: impl Fn(&T) -> bool,
    select: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    choices.into_iter().fold(menu, |menu, (value, label)| {
        let select = select.clone();
        let item = PopupMenuItem::new(label).checked(checked(&value));
        menu.item(item.on_click(move |_, window, cx| select(value.clone(), window, cx)))
    })
}
