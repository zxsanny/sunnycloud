use std::io;

/// Opens a URL in the user's browser. A trait so tests never start a real browser.
pub trait BrowserLauncher: Send + Sync {
    fn open(&self, url: &str) -> io::Result<()>;
}

/// The default browser of the desktop.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemBrowser;

impl BrowserLauncher for SystemBrowser {
    fn open(&self, url: &str) -> io::Result<()> {
        crate::launch::open(url)
    }
}
