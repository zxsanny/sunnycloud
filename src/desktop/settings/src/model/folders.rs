//! Folders tab: the pairs, and the form that adds one. A pair gets its server folder from the picker or as a typed
//! path, never both.

use std::collections::HashSet;

use ipc_schema::{
    ControlError, FolderEntry, FolderPage, NodeId, PageToken, PairId, PairSpec, PairTarget,
};

use super::list::Paged;
use super::{Answer, Effect, Ticket};
use crate::daemon_client::ClientError;
use crate::text::Shown;

#[derive(Debug)]
pub enum Msg {
    Pause(PairId),
    Resume(PairId),
    Remove(PairId),
    /// A pause, a resume or a removal ended.
    Changed(PairId, Answer<()>),
    OpenForm,
    CloseForm,
    ChooseLocal,
    /// `None`: the user closed the dialog without a choice.
    LocalChosen(Option<String>),
    /// The path of the chosen folder is no text.
    LocalUnreadable,
    /// This system has no folder dialog.
    NoDialog,
    /// Opens the folder at this place of the list.
    Enter(usize),
    Up,
    /// Picks the folder at this place of the list; picked again, it is let go.
    Pick(usize),
    More,
    Page(Ticket, Answer<FolderPage>),
    TypePath(String),
    Submit,
    Added(Answer<PairId>),
}

#[derive(Debug, Default)]
pub struct Folders {
    /// Pairs with a call on its way.
    pub busy: HashSet<PairId>,
    pub error: Option<Shown>,
    pub form: Option<Form>,
}

#[derive(Debug, Default)]
pub struct Form {
    pub local: Option<String>,
    /// The folder dialog is open, or the system is asked for one.
    pub choosing: bool,
    pub local_error: Option<Shown>,
    /// The folders that were opened, from the top.
    pub trail: Vec<FolderEntry>,
    pub folders: Paged<FolderEntry>,
    pub picked: Option<FolderEntry>,
    pub typed: String,
    pub server_error: Option<Shown>,
    pub form_error: Option<Shown>,
    pub adding: bool,
}

/// The control an error of `add_pair` belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Local,
    Server,
    Form,
}

impl Folders {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::Pause(pair) => self.change(pair, Effect::PausePair),
            Msg::Resume(pair) => self.change(pair, Effect::ResumePair),
            Msg::Remove(pair) => self.change(pair, Effect::RemovePair),
            Msg::Changed(pair, answer) => {
                self.busy.remove(&pair);
                self.error = answer.err().as_ref().map(Shown::from);
                Vec::new()
            }
            Msg::OpenForm => {
                let mut form = Form::default();
                let effects = form.read_folder();
                self.form = Some(form);
                effects
            }
            Msg::CloseForm => {
                self.form = None;
                Vec::new()
            }
            Msg::Added(Ok(_)) => {
                self.form = None;
                vec![Effect::Status]
            }
            msg => match &mut self.form {
                Some(form) => form.update(msg),
                None => Vec::new(),
            },
        }
    }

    fn change(&mut self, pair: PairId, effect: fn(PairId) -> Effect) -> Vec<Effect> {
        if !self.busy.insert(pair) {
            return Vec::new();
        }
        self.error = None;
        vec![effect(pair)]
    }
}

impl Form {
    fn update(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::ChooseLocal => {
                if !std::mem::replace(&mut self.choosing, true) {
                    self.local_error = None;
                    return vec![Effect::PickFolder];
                }
            }
            Msg::LocalChosen(path) => {
                self.choosing = false;
                self.local = path.or(self.local.take());
            }
            Msg::LocalUnreadable => {
                self.choosing = false;
                self.local_error = Some(Shown::new(
                    "The name of this folder has characters sunnycloud can't read. Choose another folder.",
                ));
            }
            Msg::NoDialog => {
                self.choosing = false;
                self.local_error = Some(Shown::new(
                    "This system has no folder dialog. Install a desktop portal (xdg-desktop-portal with a file \
                     chooser) or zenity, then try again.",
                ));
            }
            Msg::Enter(place) => {
                if let Some(folder) = self.folders.items.get(place).cloned() {
                    self.trail.push(folder);
                    return self.read_folder();
                }
            }
            Msg::Up => {
                if self.trail.pop().is_some() {
                    return self.read_folder();
                }
            }
            Msg::Pick(place) => {
                if let Some(folder) = self.folders.items.get(place) {
                    let again = self.picked.as_ref() == Some(folder);
                    self.picked = (!again).then(|| folder.clone());
                    self.server_error = None;
                }
            }
            Msg::More => return self.ask(Paged::more),
            Msg::Page(ticket, page) => {
                let page = page.map(|page| (page.items, page.next));
                return self.ask(|folders| folders.answer(ticket, page));
            }
            Msg::TypePath(path) => {
                self.typed = path;
                self.server_error = None;
            }
            Msg::Submit => return self.submit(),
            Msg::Added(Err(error)) => self.refused(&error),
            _ => {}
        }
        Vec::new()
    }

    /// The pair to add, once the form names one local folder and exactly one server folder.
    pub fn spec(&self) -> Option<PairSpec> {
        let typed = !self.typed.trim().is_empty();
        let target = match (&self.picked, typed) {
            (Some(folder), false) => PairTarget::NodeId {
                node_id: folder.node_id.clone(),
            },
            (None, true) => PairTarget::Path {
                server_path: self.typed.clone(),
                create_if_missing: true,
            },
            _ => return None,
        };
        Some(PairSpec {
            target,
            local_root: self.local.clone()?,
            rules_text: String::new(),
        })
    }

    /// A folder is picked and a path is typed too.
    pub fn has_two_targets(&self) -> bool {
        self.picked.is_some() && !self.typed.trim().is_empty()
    }

    fn submit(&mut self) -> Vec<Effect> {
        let Some(spec) = self.spec().filter(|_| !self.adding) else {
            return Vec::new();
        };
        self.adding = true;
        self.local_error = None;
        self.server_error = None;
        self.form_error = None;
        vec![Effect::AddPair(spec)]
    }

    fn refused(&mut self, error: &ClientError) {
        self.adding = false;
        let shown = Some(Shown::from(error));
        match place(error) {
            Place::Local => self.local_error = shown,
            Place::Server => self.server_error = shown,
            Place::Form => self.form_error = shown,
        }
        if matches!(error, ClientError::Control(ControlError::UnknownFolder)) {
            self.picked = None;
        }
    }

    fn read_folder(&mut self) -> Vec<Effect> {
        self.folders.clear();
        self.ask(|folders| Some(folders.reload()))
    }

    fn ask(
        &mut self,
        question: impl FnOnce(&mut Paged<FolderEntry>) -> Option<(Ticket, Option<PageToken>)>,
    ) -> Vec<Effect> {
        let parent: Option<NodeId> = self.trail.last().map(|folder| folder.node_id.clone());
        question(&mut self.folders)
            .map(|(ticket, page)| Effect::ListFolders(ticket, parent, page))
            .into_iter()
            .collect()
    }
}

fn place(error: &ClientError) -> Place {
    let ClientError::Control(error) = error else {
        return Place::Form;
    };
    match error {
        ControlError::RootInvalid | ControlError::RootNested | ControlError::CloudManagedRoot => {
            Place::Local
        }
        ControlError::AlreadyPaired | ControlError::UnknownFolder => Place::Server,
        _ => Place::Form,
    }
}
