//! The web app `serve` hands to 11 (`HttpServer::with_spa`, AZ-3935): every file under `web_root`, read once at
//! start and served from memory. The api image ships the bundle at the default `/usr/share/sunnycloud/web`
//! (`containerization.md`, api image). Where that folder does not exist (a host-process API behind a proxy that
//! serves the files itself) the API answers `/api` only, as before. A folder that exists but cannot be served whole
//! refuses the start.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use sunnycloud_http_api::SpaBundle;

use super::start::refusal;
use crate::error::CliError;

/// The bundle is held in memory; a folder above this is not a web app bundle (the real one is about 0.5 MB).
const MAX_BUNDLE_BYTES: u64 = 64 * 1024 * 1024;
const INDEX: &str = "/index.html";
const REFUSED: &str = "web_root_refused";
const KEY: &str = "web_root";

type Files = BTreeMap<String, (&'static str, Vec<u8>)>;

/// The files of a bundle by their URL path (leading slash), with their media type.
#[derive(Debug)]
pub(super) struct WebFiles {
    index: Vec<u8>,
    files: Files,
    bytes: u64,
}

impl WebFiles {
    pub(super) fn into_spa(self) -> SpaBundle {
        let mut bundle = SpaBundle::new(self.index);
        for (path, (content_type, body)) in self.files {
            bundle = bundle.with_asset(&path, content_type, body);
        }
        bundle
    }
}

/// `None` when `root` does not exist; otherwise every file under it, or the refusal that names what is wrong.
pub(super) fn load(root: &str) -> Result<Option<WebFiles>, CliError> {
    load_capped(root, MAX_BUNDLE_BYTES)
}

/// The start line of the bundle step. An absent folder at the default path is the host-process API (INFO); at
/// another path it is most likely a typo in `web_root` (WARN). The path is the operator's own setting, not user
/// data, so it is named in the message.
pub(super) fn announce(root: &str, web: Option<&WebFiles>) {
    match web {
        Some(web) => tracing::info!(
            "serve start: web app bundle loaded from web_root {root} ({} files, {} bytes)",
            web.files.len(),
            web.bytes
        ),
        None if is_default(root) => tracing::info!(
            "serve start: no web app bundle at web_root {root} (the default); only /api is served"
        ),
        None => tracing::warn!(
            "serve start: web_root {root} does not exist; no web app is served, only /api"
        ),
    }
}

fn is_default(root: &str) -> bool {
    sc_config::TABLE
        .iter()
        .find(|spec| spec.key == KEY)
        .and_then(|spec| spec.default)
        .is_some_and(|default| Path::new(default) == Path::new(root))
}

fn load_capped(root: &str, cap: u64) -> Result<Option<WebFiles>, CliError> {
    let root = Path::new(root);
    if !root.is_absolute() {
        return Err(refusal(
            REFUSED,
            format!("web_root `{}` is not an absolute path", root.display()),
        ));
    }
    match fs::metadata(root) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(refusal(
                REFUSED,
                format!("cannot read web_root `{}`: {error}", root.display()),
            ));
        }
        Ok(meta) if !meta.is_dir() => {
            return Err(refusal(
                REFUSED,
                format!(
                    "web_root `{}` is not a folder; point it at the web app bundle or at a path that does not exist",
                    root.display()
                ),
            ));
        }
        Ok(_) => {}
    }
    let (files, bytes) = read_tree(root, cap)?;
    let Some((_, index)) = files.get(INDEX) else {
        return Err(refusal(
            REFUSED,
            format!(
                "web_root `{}` has no index.html; it must hold the built web app (src/web `bun run build`)",
                root.display()
            ),
        ));
    };
    Ok(Some(WebFiles {
        index: index.clone(),
        files,
        bytes,
    }))
}

/// Every file with its size checked against what is left of `cap` before it is read.
fn read_tree(root: &Path, cap: u64) -> Result<(Files, u64), CliError> {
    let unreadable = |path: &Path, error: std::io::Error| {
        refusal(
            REFUSED,
            format!("cannot read `{}` under web_root: {error}", path.display()),
        )
    };
    let mut files = BTreeMap::new();
    let mut total: u64 = 0;
    let mut folders: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).map_err(|error| unreadable(&folder, error))? {
            let entry = entry.map_err(|error| unreadable(&folder, error))?;
            let path = entry.path();
            let kind = entry
                .file_type()
                .map_err(|error| unreadable(&path, error))?;
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() {
                let size = entry
                    .metadata()
                    .map_err(|error| unreadable(&path, error))?
                    .len();
                if size > cap.saturating_sub(total) {
                    return Err(refusal(
                        REFUSED,
                        format!(
                            "`{}` under web_root is {size} bytes, which takes the bundle past {cap} bytes; web_root \
                             must hold the built web app only",
                            path.display()
                        ),
                    ));
                }
                let body = fs::read(&path).map_err(|error| unreadable(&path, error))?;
                total = total.saturating_add(u64::try_from(body.len()).unwrap_or(u64::MAX));
                let url = url_path(root, &path)?;
                let media_type = content_type(&url);
                files.insert(url, (media_type, body));
            } else {
                return Err(refusal(
                    REFUSED,
                    format!(
                        "`{}` under web_root is neither a file nor a folder (a link is not served)",
                        path.display()
                    ),
                ));
            }
        }
    }
    Ok((files, total))
}

/// `/assets/app.js` for `<root>/assets/app.js`; a name that is not UTF-8 refuses.
fn url_path(root: &Path, path: &Path) -> Result<String, CliError> {
    let relative = path.strip_prefix(root).map_err(|_| {
        refusal(
            REFUSED,
            format!(
                "`{}` is outside web_root `{}`",
                path.display(),
                root.display()
            ),
        )
    })?;
    let mut url = String::new();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(refusal(
                REFUSED,
                format!("`{}` under web_root is not a plain path", path.display()),
            ));
        };
        let name = name.to_str().ok_or_else(|| {
            refusal(
                REFUSED,
                format!(
                    "`{}` under web_root has a name that is not UTF-8",
                    path.display()
                ),
            )
        })?;
        url.push('/');
        url.push_str(name);
    }
    Ok(url)
}

/// The media types of what a Vite build writes; the API sends `nosniff`, so the type must be right
/// (`application/wasm` lets the Worker compile while streaming, 16 §5).
fn content_type(path: &str) -> &'static str {
    let extension = path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::exit::Exit;

    /// A fresh folder under the system temporary folder, removed on drop.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Folder {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let name = format!(
                "sunnycloud-web-root-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            fs::create_dir_all(&path).expect("temporary folder");
            Folder(path)
        }

        fn write(&self, relative: &str, body: &[u8]) -> &Folder {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().expect("a parent folder")).expect("parent folder");
            fs::write(path, body).expect("file written");
            self
        }

        fn text(&self) -> &str {
            self.0.to_str().expect("UTF-8 temporary path")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("cannot remove {}: {error}", self.0.display());
            }
        }
    }

    fn refused(result: Result<Option<WebFiles>, CliError>) -> String {
        let error = result.expect_err("refused");
        assert_eq!(error.code(), REFUSED);
        assert_eq!(error.exit(), Exit::Failed);
        error.to_string()
    }

    #[test]
    fn a_bundle_folder_gives_every_file_by_its_url_path_and_media_type() {
        // Arrange
        let folder = Folder::new();
        folder
            .write("index.html", b"<!doctype html>")
            .write("favicon.svg", b"<svg/>")
            .write("assets/index-a1.js", b"js")
            .write("assets/index-a1.css", b"css")
            .write("assets/sync_core_wasm_bg-b2.wasm", b"\0asm")
            .write("assets/manrope-c3.woff2", b"font");

        // Act
        let loaded = load(folder.text()).expect("loads").expect("present");

        // Assert
        assert_eq!(loaded.index, b"<!doctype html>");
        let files = loaded.files;
        let types: Vec<(&str, &str)> = files
            .iter()
            .map(|(path, (content_type, _))| (path.as_str(), *content_type))
            .collect();
        assert_eq!(
            types,
            [
                ("/assets/index-a1.css", "text/css; charset=utf-8"),
                ("/assets/index-a1.js", "text/javascript; charset=utf-8"),
                ("/assets/manrope-c3.woff2", "font/woff2"),
                ("/assets/sync_core_wasm_bg-b2.wasm", "application/wasm"),
                ("/favicon.svg", "image/svg+xml"),
                ("/index.html", "text/html; charset=utf-8"),
            ]
        );
        assert_eq!(files["/assets/index-a1.js"].1, b"js");
    }

    #[test]
    fn a_folder_that_does_not_exist_is_no_web_app() {
        // Arrange
        let folder = Folder::new();
        let missing = folder.0.join("absent");

        // Act
        let loaded = load(missing.to_str().expect("UTF-8"));

        // Assert
        assert!(matches!(loaded, Ok(None)));
    }

    #[test]
    fn a_folder_without_index_html_refuses_and_names_the_build() {
        // Arrange
        let folder = Folder::new();
        folder.write("assets/app.js", b"js");

        // Act
        let text = refused(load(folder.text()));

        // Assert
        assert!(text.contains("has no index.html"), "{text}");
        assert!(text.contains("bun run build"), "{text}");
    }

    #[test]
    fn a_relative_path_or_a_file_refuses() {
        // Arrange
        let folder = Folder::new();
        folder.write("index.html", b"x");
        let file = folder.0.join("index.html");

        // Act
        let relative = refused(load("web/dist"));
        let not_a_folder = refused(load(file.to_str().expect("UTF-8")));

        // Assert
        assert!(relative.contains("not an absolute path"), "{relative}");
        assert!(not_a_folder.contains("is not a folder"), "{not_a_folder}");
    }

    #[test]
    fn a_link_inside_the_folder_refuses() {
        // Arrange
        let folder = Folder::new();
        folder.write("index.html", b"x");
        std::os::unix::fs::symlink("/etc/hostname", folder.0.join("leak.txt")).expect("symlink");

        // Act
        let text = refused(load(folder.text()));

        // Assert
        assert!(text.contains("neither a file nor a folder"), "{text}");
    }

    #[test]
    fn a_folder_above_the_size_cap_refuses() {
        // Arrange
        let folder = Folder::new();
        folder
            .write("index.html", b"0123")
            .write("a.bin", b"0123")
            .write("b.bin", b"0123");

        // Act
        let fits = load_capped(folder.text(), 12);
        let text = refused(load_capped(folder.text(), 11));

        // Assert
        assert!(matches!(fits, Ok(Some(_))));
        assert!(text.contains("takes the bundle past 11 bytes"), "{text}");
    }

    #[test]
    fn a_file_larger_than_the_cap_refuses_by_its_size_before_it_is_read() {
        // Arrange: a sparse file just over 64 MiB; nothing of it is ever written or read.
        let folder = Folder::new();
        folder.write("index.html", b"x");
        let big = fs::File::create(folder.0.join("big.bin")).expect("file");
        big.set_len(MAX_BUNDLE_BYTES + 1).expect("sparse length");

        // Act
        let text = refused(load(folder.text()));

        // Assert
        assert!(text.contains("big.bin"), "{text}");
        assert!(
            text.contains(&format!("is {} bytes", MAX_BUNDLE_BYTES + 1)),
            "{text}"
        );
    }

    #[test]
    fn an_unreadable_file_refuses_and_names_it() {
        // Arrange
        let folder = Folder::new();
        folder.write("index.html", b"x").write("secret.js", b"js");
        let locked = folder.0.join("secret.js");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod 000");
        if fs::read(&locked).is_ok() {
            // Root reads a mode-000 file: the case cannot be arranged for this user.
            eprintln!("skipped: this user reads files of mode 000 (root)");
            return;
        }

        // Act
        let text = refused(load(folder.text()));

        // Assert
        assert!(text.contains("cannot read"), "{text}");
        assert!(text.contains("secret.js"), "{text}");
    }

    #[test]
    fn the_loaded_bundle_counts_its_files_and_bytes() {
        // Arrange
        let folder = Folder::new();
        folder
            .write("index.html", b"12345")
            .write("assets/a.js", b"123");

        // Act
        let loaded = load(folder.text()).expect("loads").expect("present");

        // Assert
        assert_eq!((loaded.files.len(), loaded.bytes), (2, 8));
    }

    #[test]
    fn only_the_table_default_counts_as_the_default_web_root() {
        // Act
        let answers = [
            is_default("/usr/share/sunnycloud/web"),
            is_default("/usr/share/sunnycloud/web/"),
            is_default("/srv/web"),
        ];

        // Assert
        assert_eq!(answers, [true, true, false]);
    }

    #[test]
    fn unknown_extensions_are_octet_streams_and_extensions_ignore_case() {
        // Act
        let types = [
            content_type("/a.bin"),
            content_type("/LICENSE"),
            content_type("/A.WASM"),
        ];

        // Assert
        assert_eq!(
            types,
            [
                "application/octet-stream",
                "application/octet-stream",
                "application/wasm"
            ]
        );
    }
}
