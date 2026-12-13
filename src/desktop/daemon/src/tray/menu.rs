//! The icon, its tooltip and its menu as a view says, for every system.

use tray_icon::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::picture::{SIDE, logo};
use super::view::{Item, View};

pub(super) type Failure = Box<dyn std::error::Error + Send + Sync>;

pub(super) fn icon(first: &View) -> Result<TrayIcon, Failure> {
    let builder = TrayIconBuilder::new()
        .with_id("sunnycloud")
        .with_icon(Icon::from_rgba(logo(), SIDE, SIDE)?)
        .with_tooltip(&first.tooltip)
        .with_menu(Box::new(menu(&first.menu)?));
    // The menu bar of macOS would write the title beside the icon.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_title("sunnycloud");
    Ok(builder.build()?)
}

pub(super) fn update(icon: &TrayIcon, view: &View) -> Result<(), Failure> {
    icon.set_tooltip(Some(&view.tooltip))?;
    icon.set_menu(Some(Box::new(menu(&view.menu)?)));
    Ok(())
}

fn menu(items: &[Item]) -> Result<Menu, Failure> {
    let menu = Menu::new();
    for item in items {
        menu.append(built(item)?.as_ref())?;
    }
    Ok(menu)
}

fn built(item: &Item) -> Result<Box<dyn IsMenuItem>, Failure> {
    // `&` marks the letter of a shortcut.
    let plain = |text: &str| text.replace('&', "&&");
    Ok(match item {
        Item::Text(text) => Box::new(MenuItem::new(plain(text), false, None)),
        Item::Separator => Box::new(PredefinedMenuItem::separator()),
        Item::Choice {
            text,
            command,
            is_enabled,
        } => Box::new(MenuItem::with_id(
            command.id(),
            plain(text),
            *is_enabled,
            None,
        )),
        Item::More { text, items } => {
            let more = Submenu::new(plain(text), true);
            for item in items {
                more.append(built(item)?.as_ref())?;
            }
            Box::new(more)
        }
    })
}
