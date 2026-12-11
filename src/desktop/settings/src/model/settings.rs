//! Settings tab. A control shows what the daemon confirmed and nothing else: a change is one call with one key, its
//! answer is the new value, and without one the control goes back.

use std::collections::HashMap;

use ipc_schema::{Settings, SettingsPatch};

use super::{Answer, Effect};
use crate::text::Shown;

/// "Go easy on the first scan": a quarter of one core, else a whole one (`daemon_control.md`, `set_settings`).
const THROTTLE_ON: f64 = 0.25;
const THROTTLE_OFF: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Bandwidth,
    Throttle,
    Autostart,
    Tray,
}

#[derive(Debug)]
pub enum Msg {
    /// The text of the bandwidth field.
    ApplyBandwidth(String),
    /// A check box other than the bandwidth, with its new state.
    Toggle(Key, bool),
    Read(Answer<Settings>),
    Applied(Key, Answer<Settings>),
}

#[derive(Debug, Default)]
pub struct SettingsTab {
    /// The last one the daemon sent.
    pub values: Option<Settings>,
    pub errors: HashMap<Key, Shown>,
    /// How many changes of a key the daemon took.
    pub applied: HashMap<Key, i32>,
    /// Grows when the control of a key has to show its value again, also when the user has moved it since. The
    /// others are left alone: the user may be typing there.
    pub revisions: HashMap<Key, u64>,
}

impl SettingsTab {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::ApplyBandwidth(text) => {
                let Ok(limit) = text.trim().parse() else {
                    self.errors.insert(
                        Key::Bandwidth,
                        Shown::new("Enter a whole number, 0 or more."),
                    );
                    return Vec::new();
                };
                self.change(
                    Key::Bandwidth,
                    SettingsPatch {
                        bandwidth_limit: Some(limit),
                        ..nothing()
                    },
                )
            }
            Msg::Toggle(key, on) => {
                let mut patch = nothing();
                match key {
                    Key::Bandwidth => return Vec::new(),
                    Key::Throttle => {
                        patch.hash_throttle = Some(if on { THROTTLE_ON } else { THROTTLE_OFF });
                    }
                    Key::Autostart => patch.autostart = Some(on),
                    Key::Tray => patch.tray = Some(on),
                }
                self.change(key, patch)
            }
            Msg::Read(Ok(values)) => {
                self.show(values);
                Vec::new()
            }
            Msg::Read(Err(error)) => {
                tracing::warn!(%error, "the settings were not read");
                Vec::new()
            }
            Msg::Applied(key, Ok(values)) => {
                *self.applied.entry(key).or_default() += 1;
                self.show(values);
                self.show_again(key);
                Vec::new()
            }
            Msg::Applied(key, Err(error)) => {
                let why = Shown::from(&error);
                self.errors.insert(
                    key,
                    Shown {
                        text: format!("{} was not changed: {}", name(key), lower_first(&why.text)),
                        ..why
                    },
                );
                self.show_again(key);
                // The daemon may have taken the change although its answer did not come in time.
                vec![Effect::GetSettings]
            }
        }
    }

    pub fn throttled(values: &Settings) -> bool {
        values.hash_throttle < THROTTLE_OFF
    }

    fn change(&mut self, key: Key, patch: SettingsPatch) -> Vec<Effect> {
        self.errors.remove(&key);
        vec![Effect::SetSettings(key, patch)]
    }

    fn show(&mut self, values: Settings) {
        let old = self.values.replace(values.clone());
        for key in [Key::Bandwidth, Key::Throttle, Key::Autostart, Key::Tray] {
            let changed = old.as_ref().is_none_or(|old| match key {
                Key::Bandwidth => old.bandwidth_limit != values.bandwidth_limit,
                Key::Throttle => Self::throttled(old) != Self::throttled(&values),
                Key::Autostart => old.autostart != values.autostart,
                Key::Tray => old.tray != values.tray,
            });
            if changed {
                self.show_again(key);
            }
        }
    }

    fn show_again(&mut self, key: Key) {
        *self.revisions.entry(key).or_default() += 1;
    }
}

fn nothing() -> SettingsPatch {
    SettingsPatch {
        bandwidth_limit: None,
        hash_throttle: None,
        autostart: None,
        tray: None,
    }
}

fn name(key: Key) -> &'static str {
    match key {
        Key::Bandwidth => "The bandwidth limit",
        Key::Throttle => "\"Go easy on the first scan\"",
        Key::Autostart => "\"Start at login\"",
        Key::Tray => "\"Show tray icon\"",
    }
}

/// For a sentence that goes on; the name of the program stays as it is.
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}
