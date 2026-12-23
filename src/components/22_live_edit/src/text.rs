//! One text file as everybody in its room holds it.

use std::panic::{AssertUnwindSafe, catch_unwind};

use thiserror::Error;
use yrs::block::ClientID;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{
    Doc, GetString, OffsetKind, Options, ReadTxn, StateVector, Text, TextRef, Transact, Update,
};

use crate::wire;

/// The name of the text inside the document; the browser opens the same one.
pub(crate) const ROOT: &str = "text";
/// The author of the text a room starts with. No browser takes it: `yjs` picks random ids, and 0 is left out there.
const SERVER: u64 = 0;
const BOM: &str = "\u{feff}";

/// The bytes are not UTF-8 text, so an editor would damage them.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("not UTF-8 text")]
pub struct NotText;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EditRefused {
    /// Nothing was applied.
    #[error("the text would be too large")]
    TooLarge,
    /// Not an edit of this text: other bytes, other content than text, or built on edits this text does not have.
    /// Nothing was applied.
    #[error("not an edit of this text")]
    Unreadable,
    /// The content stands as before, and the person is told why.
    #[error("not taken: {0}")]
    NotTaken(String),
    /// The update broke the merge. The text must not be used again: it is rebuilt from the journal.
    #[error("the text cannot be used any more")]
    Broken,
}

/// The merged text, and what the file had around it. Lines end with LF inside, as in the browser's editor.
pub struct SharedText {
    doc: Doc,
    text: TextRef,
    form: Form,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Form {
    bom: bool,
    crlf: bool,
}

impl Form {
    /// Lines count as CRLF when the first one ends so.
    fn of(text: &str) -> Form {
        let first_break = text.find('\n');
        Form {
            bom: text.starts_with(BOM),
            crlf: first_break.is_some_and(|at| text[..at].ends_with('\r')),
        }
    }
}

impl SharedText {
    pub fn open(file: &[u8]) -> Result<SharedText, NotText> {
        let whole = std::str::from_utf8(file).map_err(|_| NotText)?;
        if whole.contains('\0') {
            return Err(NotText);
        }
        let form = Form::of(whole);
        let shared = SharedText::empty(form);
        let inside = whole
            .strip_prefix(BOM)
            .unwrap_or(whole)
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        if !inside.is_empty() {
            shared
                .text
                .insert(&mut shared.doc.transact_mut(), 0, &inside);
        }
        Ok(shared)
    }

    /// The text of a room that is rebuilt from its journal: the `form` it had and every update since.
    pub fn restore<'a>(
        form: u8,
        updates: impl IntoIterator<Item = &'a [u8]>,
    ) -> Result<SharedText, EditRefused> {
        let shared = SharedText::empty(Form {
            bom: form & 1 != 0,
            crlf: form & 2 != 0,
        });
        for update in updates {
            shared.apply(read(update)?)?;
        }
        Ok(shared)
    }

    /// Whether the file has a byte order mark and CRLF line endings, as one number for the journal.
    pub fn form(&self) -> u8 {
        u8::from(self.form.bom) | u8::from(self.form.crlf) << 1
    }

    pub fn bom(&self) -> bool {
        self.form.bom
    }

    pub fn crlf(&self) -> bool {
        self.form.crlf
    }

    fn empty(form: Form) -> SharedText {
        let doc = Doc::with_options(Options {
            client_id: ClientID::new(SERVER),
            offset_kind: OffsetKind::Bytes,
            ..Options::default()
        });
        let text = doc.get_or_insert_text(ROOT);
        SharedText { doc, text, form }
    }

    /// Merges one edit of a person. `limit` is the largest file that may come out, in bytes. The size of the update
    /// bounds what it can insert, so near the limit an edit may be refused that would just have fitted. An edit that
    /// only deletes always passes, and so does one that is merged already.
    pub fn edit(&self, update: &[u8], limit: usize) -> Result<(), EditRefused> {
        let known = self.doc.transact().state_vector();
        let adds = wire::check_edit(update, |author| known.get(&ClientID::new(author)))
            .ok_or(EditRefused::Unreadable)?;
        let edit = read(update)?;
        let inserts = adds && !edit.insertions(true).is_empty();
        // Each line break of a CRLF file is one byte more in the file than here.
        let most = if self.form.crlf { 2 } else { 1 } * (self.len() + update.len()) + BOM.len();
        if inserts && most > limit && self.to_file().len() + 2 * update.len() > limit {
            return Err(EditRefused::TooLarge);
        }
        self.apply(edit)
    }

    fn apply(&self, update: Update) -> Result<(), EditRefused> {
        // The update comes from a browser: a panic inside the merge must not end the room's task.
        let whole = catch_unwind(AssertUnwindSafe(|| {
            let mut txn = self.doc.transact_mut();
            txn.apply_update(update).is_ok()
                && txn.store().pending_update().is_none()
                && txn.store().pending_ds().is_none()
        }));
        match whole {
            Ok(true) => Ok(()),
            Ok(false) | Err(_) => Err(EditRefused::Broken),
        }
    }

    /// Everything a copy with this state vector lacks; an empty vector asks for all of it.
    pub fn missing_from(&self, state_vector: &[u8]) -> Result<Vec<u8>, EditRefused> {
        let known = if state_vector.is_empty() {
            StateVector::default()
        } else if wire::is_state_vector(state_vector) {
            StateVector::decode_v1(state_vector).map_err(|_| EditRefused::Unreadable)?
        } else {
            return Err(EditRefused::Unreadable);
        };
        Ok(self.doc.transact().encode_state_as_update_v1(&known))
    }

    pub fn state_vector(&self) -> Vec<u8> {
        self.doc.transact().state_vector().encode_v1()
    }

    /// The bytes of the file, with the line endings and the byte order mark it was opened with.
    pub fn to_file(&self) -> Vec<u8> {
        let inside = self.text.get_string(&self.doc.transact());
        let lines = if self.form.crlf {
            inside.replace('\n', "\r\n")
        } else {
            inside
        };
        let mut file = Vec::with_capacity(lines.len() + BOM.len());
        if self.form.bom {
            file.extend_from_slice(BOM.as_bytes());
        }
        file.extend_from_slice(lines.as_bytes());
        file
    }

    /// Bytes of the text as it is inside.
    fn len(&self) -> usize {
        self.text.len(&self.doc.transact()) as usize
    }
}

fn read(update: &[u8]) -> Result<Update, EditRefused> {
    catch_unwind(|| Update::decode_v1(update))
        .ok()
        .and_then(Result::ok)
        .ok_or(EditRefused::Unreadable)
}
