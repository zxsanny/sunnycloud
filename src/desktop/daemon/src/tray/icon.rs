//! The icon of the system. It lives on one thread, because neither the icon nor its menu can be shared.

use std::sync::mpsc::{self, Receiver, Sender};

use tokio::sync::mpsc::UnboundedSender;
use tray_icon::menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::picture::{SIDE, logo};
use super::view::{Command, Item, View};
use super::{Event, Show};

type Failure = Box<dyn std::error::Error + Send + Sync>;

/// Shows the icon. What the user chooses, and a failure, arrive at `events`.
pub(super) fn start(first: View, events: UnboundedSender<Event>) -> std::io::Result<Box<dyn Show>> {
    let (sender, views) = mpsc::channel();
    let waker = Waker::default();
    let icon = SystemIcon {
        views: Some(sender),
        waker: waker.clone(),
    };
    std::thread::Builder::new()
        .name("tray".to_owned())
        .spawn(move || {
            let chosen = events.clone();
            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                if let Some(command) = Command::parse(event.id.as_ref()) {
                    // Nobody listens any more when the daemon ends.
                    let _ended = chosen.send(Event::Chosen(command));
                }
            }));
            if let Err(error) = live(&first, &views, &waker) {
                let _ended = events.send(Event::Failed(error.to_string()));
            }
        })?;
    Ok(Box::new(icon))
}

struct SystemIcon {
    /// `None` only while it is dropped.
    views: Option<Sender<View>>,
    waker: Waker,
}

impl Drop for SystemIcon {
    fn drop(&mut self) {
        // The thread sees the closed channel and takes the icon away.
        self.views = None;
        self.waker.wake();
    }
}

impl Show for SystemIcon {
    fn show(&self, view: View) {
        // After a failure the thread is gone; that was reported.
        if self
            .views
            .as_ref()
            .is_some_and(|views| views.send(view).is_ok())
        {
            self.waker.wake();
        }
    }
}

fn live(first: &View, views: &Receiver<View>, waker: &Waker) -> Result<(), Failure> {
    #[cfg(target_os = "linux")]
    note_missing_host()?;
    waker.attach();
    let icon = TrayIconBuilder::new()
        .with_id("sunnycloud")
        .with_title("sunnycloud")
        .with_icon(Icon::from_rgba(logo(), SIDE, SIDE)?)
        .with_tooltip(&first.tooltip)
        .with_menu(Box::new(menu(&first.menu)?))
        .build()?;
    waker.each(views, |view| update(&icon, &view))
}

fn update(icon: &TrayIcon, view: &View) -> Result<(), Failure> {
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

/// Stock GNOME shows no icons. The icon appears by itself when a tray host starts later.
#[cfg(target_os = "linux")]
fn note_missing_host() -> Result<(), Failure> {
    let bus = zbus::blocking::Connection::session()?;
    let bus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
    if !bus.name_has_owner("org.kde.StatusNotifierWatcher".try_into()?)? {
        tracing::warn!("this desktop shows no tray icons; sync runs without one");
    }
    Ok(())
}

/// Tells the thread of the icon that there is a new view.
#[cfg(target_os = "linux")]
#[derive(Clone, Default)]
struct Waker {}

#[cfg(target_os = "linux")]
impl Waker {
    fn wake(&self) {}

    fn attach(&self) {}

    fn each(
        &self,
        views: &Receiver<View>,
        mut show: impl FnMut(View) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        views.iter().try_for_each(&mut show)
    }
}

/// On Windows the thread waits for window messages, so a view comes with one. Holds the id of the thread.
#[cfg(windows)]
#[derive(Clone, Default)]
struct Waker(std::sync::Arc<std::sync::atomic::AtomicU32>);

#[cfg(windows)]
impl Waker {
    fn wake(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};

        let thread = self.0.load(std::sync::atomic::Ordering::Acquire);
        // SAFETY: takes only numbers. It fails before the thread has its first window, and then the thread looks at
        // the views before it waits.
        unsafe { PostThreadMessageW(thread, WM_APP, 0, 0) };
    }

    fn attach(&self) {
        // SAFETY: has no preconditions.
        let thread = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
        self.0.store(thread, std::sync::atomic::Ordering::Release);
    }

    fn each(
        &self,
        views: &Receiver<View>,
        mut show: impl FnMut(View) -> Result<(), Failure>,
    ) -> Result<(), Failure> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, MSG, TranslateMessage,
        };

        // SAFETY: all zeros is a valid MSG.
        let mut message: MSG = unsafe { std::mem::zeroed() };
        loop {
            // An open menu swallows the wake-up, so this looks after every message.
            loop {
                match views.try_recv() {
                    Ok(view) => show(view)?,
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                }
            }
            // SAFETY: `message` is a valid out pointer for the whole call.
            match unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } {
                0 => return Ok(()),
                -1 => return Err(std::io::Error::last_os_error().into()),
                _ => {}
            }
            // SAFETY: `message` was filled by GetMessageW.
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}
