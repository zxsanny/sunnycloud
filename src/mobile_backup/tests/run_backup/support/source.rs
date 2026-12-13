//! A fake `AssetSource` over in-memory assets. Tokens are opaque non-UTF-8 bytes holding a generation number, so a
//! round trip through the checkpoint proves the core never interprets them.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use bytes::Bytes;
use mobile_backup::{
    AccessLevel, AssetDescriptor, AssetSource, ChangeToken, OpenError, OpenedAsset, SourceError,
};
use sync_core::{FileIdentity, FileSource};

const TOKEN_PREFIX: [u8; 2] = [0xFF, 0xFE];

pub fn token_of(generation: u64) -> ChangeToken {
    let mut bytes = TOKEN_PREFIX.to_vec();
    bytes.extend_from_slice(&generation.to_be_bytes());
    ChangeToken(bytes)
}

fn generation_of(token: &ChangeToken) -> u64 {
    match token.0.as_slice() {
        [] => 0,
        [0xFF, 0xFE, rest @ ..] => u64::from_be_bytes(rest.try_into().expect("a fake token")),
        _ => panic!("a token the fake never issued"),
    }
}

/// Distinct content per asset, edit and size; the same arguments always give the same bytes.
pub fn content(asset_id: i64, edit: u32, size: usize) -> Vec<u8> {
    let seed = (asset_id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(edit);
    (0..size)
        .map(|index| (seed.wrapping_add(index as u64 * 31) >> ((index % 7) * 8)) as u8)
        .collect()
}

/// When every asset of the fake gallery was taken: 2026-11-06T09:11:12.123456Z.
const MTIME_NS: i64 = 1_793_956_272_123_456_789;

pub struct MemFile(Bytes);

impl FileSource for MemFile {
    fn len(&self) -> io::Result<u64> {
        Ok(self.0.len() as u64)
    }

    fn read_at(&self, offset: u64, len: u32) -> io::Result<Bytes> {
        let start = usize::try_from(offset).expect("offset fits");
        let end = (start + len as usize).min(self.0.len());
        Ok(self.0.slice(start..end))
    }

    fn identity(&self) -> io::Result<FileIdentity> {
        Ok(FileIdentity {
            size: self.0.len() as u64,
            mtime_ns: MTIME_NS,
        })
    }
}

struct Item {
    generation: u64,
    edit: u32,
    size: usize,
    visible: bool,
    /// The MediaStore display name; `IMG_<id>.jpg` when the test sets none.
    name: Option<String>,
    /// PhotoKit's `(group_id, content_identifier)`; `None` for a MediaStore row.
    resource: Option<(String, String)>,
    /// The original is in iCloud only: listed, but it cannot be opened until downloaded.
    in_cloud: bool,
    /// The phone cannot read the original: every open fails.
    broken: bool,
    /// The phone has no room for a copy of the original.
    no_space: bool,
}

#[derive(Default)]
struct State {
    items: BTreeMap<i64, Item>,
    generation: u64,
    limited: bool,
    denied: bool,
    redacted: bool,
}

fn group_of(item: &Item) -> Option<&str> {
    item.resource.as_ref().map(|(group, _)| group.as_str())
}

/// A photo's still or video stands for it in the list of visible ids, as on the iPhone.
fn is_listed(item: &Item) -> bool {
    item.resource
        .as_ref()
        .is_none_or(|(_, id)| id.ends_with("/photo") || id.ends_with("/video"))
}

#[derive(Default)]
pub struct FakeSource {
    state: Mutex<State>,
    page_cap: Mutex<Option<u32>>,
    vanishing: Mutex<BTreeSet<i64>>,
    pub listed_pages: AtomicUsize,
    pub visible_id_pages: AtomicUsize,
    pub described: Mutex<Vec<i64>>,
    opened: Mutex<Vec<i64>>,
}

impl FakeSource {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("fake source state")
    }

    /// A host that answers at most `cap` assets per `assets_after`, whatever the limit asked.
    pub fn cap_pages(&self, cap: u32) {
        *self.page_cap.lock().expect("page cap") = Some(cap);
    }

    pub fn add(&self, asset_id: i64, size: usize) {
        self.insert(asset_id, size, true);
    }

    /// A pending or trashed row, or a photo the user has not granted: not visible yet.
    pub fn add_hidden(&self, asset_id: i64, size: usize) {
        self.insert(asset_id, size, false);
    }

    /// A visible asset with its own display name, as two folders of one phone hold the same `IMG_0001.jpg`.
    pub fn add_named(&self, asset_id: i64, size: usize, name: &str) {
        self.insert(asset_id, size, true);
        self.state()
            .items
            .get_mut(&asset_id)
            .expect("the asset just added")
            .name = Some(name.to_owned());
    }

    fn insert(&self, asset_id: i64, size: usize, visible: bool) {
        let mut state = self.state();
        state.generation += 1;
        let generation = state.generation;
        state.items.insert(
            asset_id,
            Item {
                generation,
                edit: 0,
                size,
                visible,
                name: None,
                resource: None,
                in_cloud: false,
                broken: false,
                no_space: false,
            },
        );
    }

    /// One PhotoKit resource of the photo `group`, identified as `<group>/<role>`.
    pub fn add_resource(&self, asset_id: i64, size: usize, name: &str, group: &str, role: &str) {
        self.add_named(asset_id, size, name);
        self.state()
            .items
            .get_mut(&asset_id)
            .expect("the asset just added")
            .resource = Some((group.to_owned(), format!("{group}/{role}")));
    }

    pub fn set_in_cloud(&self, asset_id: i64, in_cloud: bool) {
        self.state()
            .items
            .get_mut(&asset_id)
            .expect("a known asset")
            .in_cloud = in_cloud;
    }

    pub fn set_broken(&self, asset_id: i64, broken: bool) {
        self.state()
            .items
            .get_mut(&asset_id)
            .expect("a known asset")
            .broken = broken;
    }

    pub fn set_no_space(&self, asset_id: i64, no_space: bool) {
        self.state()
            .items
            .get_mut(&asset_id)
            .expect("a known asset")
            .no_space = no_space;
    }

    /// How often the loop asked to open the original of `asset_id`.
    pub fn opens_of(&self, asset_id: i64) -> usize {
        let opened = self.opened.lock().expect("opened");
        opened.iter().filter(|id| **id == asset_id).count()
    }

    /// The row became final: it shows up with a new generation, as a MediaStore update does.
    pub fn finalize(&self, asset_id: i64) {
        let mut state = self.state();
        state.generation += 1;
        let generation = state.generation;
        let item = state.items.get_mut(&asset_id).expect("a known asset");
        item.visible = true;
        item.generation = generation;
    }

    /// A limited-access pick of an older photo: visible now, token unchanged.
    pub fn grant_keeping_token(&self, asset_id: i64) {
        self.state()
            .items
            .get_mut(&asset_id)
            .expect("a known asset")
            .visible = true;
    }

    /// A new token over the same bytes: the photo became a favourite, or the host rebuilt its photo database.
    pub fn touch(&self, asset_id: i64) {
        self.finalize(asset_id);
    }

    /// The user no longer shares the photo: not listed, and it cannot be opened.
    pub fn withdraw(&self, asset_id: i64) {
        self.state()
            .items
            .get_mut(&asset_id)
            .expect("a known asset")
            .visible = false;
    }

    pub fn edit(&self, asset_id: i64) {
        let mut state = self.state();
        state.generation += 1;
        let generation = state.generation;
        let item = state.items.get_mut(&asset_id).expect("a known asset");
        item.edit += 1;
        item.generation = generation;
    }

    /// New bytes under the old token: the file was still written to after the gallery had listed it.
    pub fn edit_unlisted(&self, asset_id: i64) {
        let mut state = self.state();
        state.items.get_mut(&asset_id).expect("a known asset").edit += 1;
    }

    /// Listed and described, but gone when the loop opens it.
    pub fn vanish_on_open(&self, asset_id: i64) {
        self.vanishing.lock().expect("vanishing").insert(asset_id);
    }

    pub fn set_limited(&self, limited: bool) {
        self.state().limited = limited;
    }

    pub fn set_denied(&self, denied: bool) {
        self.state().denied = denied;
    }

    /// Originals open with their location data removed.
    pub fn set_redacted(&self, redacted: bool) {
        self.state().redacted = redacted;
    }

    pub fn bytes_of(&self, asset_id: i64) -> Vec<u8> {
        let state = self.state();
        let item = state.items.get(&asset_id).expect("a known asset");
        content(asset_id, item.edit, item.size)
    }

    fn descriptor(asset_id: i64, item: &Item) -> AssetDescriptor {
        AssetDescriptor {
            asset_id,
            change_token: token_of(item.generation),
            display_name: item
                .name
                .clone()
                .unwrap_or_else(|| format!("IMG_{asset_id}.jpg")),
            mime: "image/jpeg".to_owned(),
            size: item.size as u64,
            date_taken: asset_id,
            relative_path: "DCIM/Camera".to_owned(),
            group_id: item.resource.as_ref().map(|(group, _)| group.clone()),
            content_identifier: item.resource.as_ref().map(|(_, id)| id.clone()),
        }
    }
}

impl AssetSource for FakeSource {
    fn assets_after(
        &self,
        token: &ChangeToken,
        limit: u32,
    ) -> Result<Vec<AssetDescriptor>, SourceError> {
        self.listed_pages.fetch_add(1, Ordering::SeqCst);
        let after = generation_of(token);
        let limit = self
            .page_cap
            .lock()
            .expect("page cap")
            .map_or(limit, |cap| cap.min(limit));
        let state = self.state();
        let mut listed: Vec<(u64, i64)> = state
            .items
            .iter()
            .filter(|(_, item)| item.visible && item.generation > after)
            .map(|(id, item)| (item.generation, *id))
            .collect();
        listed.sort_unstable();
        Ok(listed
            .into_iter()
            .take(limit as usize)
            .map(|(_, id)| Self::descriptor(id, &state.items[&id]))
            .collect())
    }

    fn current_token(&self) -> Result<ChangeToken, SourceError> {
        Ok(token_of(self.state().generation))
    }

    fn list_visible_ids(&self, page: u32) -> Result<Vec<i64>, SourceError> {
        self.visible_id_pages.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .state()
            .items
            .iter()
            .filter(|(_, item)| item.visible && is_listed(item))
            .map(|(id, _)| *id)
            .skip(page as usize * 100)
            .take(100)
            .collect())
    }

    fn visible_count(&self) -> Result<u64, SourceError> {
        Ok(self
            .state()
            .items
            .values()
            .filter(|item| item.visible)
            .count() as u64)
    }

    fn describe(&self, asset_ids: &[i64]) -> Result<Vec<AssetDescriptor>, SourceError> {
        self.described.lock().expect("described").extend(asset_ids);
        let state = self.state();
        Ok(asset_ids
            .iter()
            .filter_map(|id| state.items.get(id))
            .flat_map(|asked| {
                state.items.iter().filter(move |(_, item)| {
                    std::ptr::eq(*item, asked)
                        || (is_listed(asked)
                            && group_of(item) == group_of(asked)
                            && group_of(asked).is_some())
                })
            })
            .map(|(id, item)| Self::descriptor(*id, item))
            .collect())
    }

    fn open_read(&self, asset_id: i64) -> Result<OpenedAsset, OpenError> {
        self.opened.lock().expect("opened").push(asset_id);
        if self
            .vanishing
            .lock()
            .expect("vanishing")
            .contains(&asset_id)
        {
            return Err(OpenError::Gone);
        }
        let state = self.state();
        let item = state
            .items
            .get(&asset_id)
            .filter(|item| item.visible)
            .ok_or(OpenError::Gone)?;
        if item.broken {
            return Err(OpenError::Failed);
        }
        if item.no_space {
            return Err(OpenError::NoSpace);
        }
        if item.in_cloud {
            return Err(OpenError::NeedsDownload);
        }
        Ok(OpenedAsset {
            file: std::sync::Arc::new(MemFile(Bytes::from(content(
                asset_id, item.edit, item.size,
            )))),
            location_redacted: state.redacted,
        })
    }

    fn access_level(&self) -> Result<AccessLevel, SourceError> {
        let state = self.state();
        Ok(if state.denied {
            AccessLevel::Denied
        } else if state.limited {
            AccessLevel::Limited
        } else {
            AccessLevel::Full
        })
    }
}
