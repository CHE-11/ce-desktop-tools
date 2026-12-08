//! Permissions: Windows privacy capabilities and rules that block apps from them.
//!
//! A rule for a Store app writes `Deny` to that app's consent value and keeps it
//! there. A rule for a desktop app can't be written to the registry, because
//! Windows ignores per-app values for desktop apps, so the watcher ends the
//! program when the consent store shows it using a blocked capability.
//! Block events stay in memory and are never written down.

pub mod consent;
mod rules;
mod watcher;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub use consent::PermissionCapability;
pub use rules::PermissionRule;

const LOG_LIMIT: usize = 200;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRulesState {
    pub settings_folder: String,
    pub rules: Vec<PermissionRule>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockEvent {
    pub at: u64,
    pub rule_id: String,
    pub rule_name: String,
    pub program: String,
    pub capability: String,
    pub capability_label: String,
    pub pid: u32,
    /// `closed` or `error`.
    pub outcome: String,
    pub detail: String,
}

struct Inner {
    app: AppHandle,
    folder: Mutex<String>,
    rules: Mutex<Vec<PermissionRule>>,
    error: Mutex<Option<String>>,
    log: Mutex<VecDeque<BlockEvent>>,
    /// Last `LastUsedTimeStart` acted on for each program and capability, so a
    /// stale in-use entry does not close the program again after it restarts.
    handled: Mutex<HashMap<(String, String), u64>>,
    /// Serializes registry writes from commands and the watcher.
    work: Mutex<()>,
}

#[derive(Clone)]
pub struct Permissions {
    inner: Arc<Inner>,
}

impl Permissions {
    pub fn start(app: AppHandle) -> Self {
        let permissions = Self {
            inner: Arc::new(Inner {
                app,
                folder: Mutex::new(String::new()),
                rules: Mutex::new(Vec::new()),
                error: Mutex::new(None),
                log: Mutex::new(VecDeque::new()),
                handled: Mutex::new(HashMap::new()),
                work: Mutex::new(()),
            }),
        };
        permissions.reload();
        watcher::spawn(permissions.clone());
        permissions
    }

    /// Reads permission-rules.json from the current settings folder.
    pub fn reload(&self) {
        let folder = crate::app_settings::settings_folder(&self.inner.app).unwrap_or_default();
        let (list, error) = if folder.is_empty() {
            (Vec::new(), None)
        } else {
            match rules::load(&folder) {
                Ok(list) => (list, None),
                Err(error) => (Vec::new(), Some(error)),
            }
        };
        set(&self.inner.folder, folder);
        set(&self.inner.error, error);
        set(&self.inner.rules, list);
        self.enforce();
    }

    pub fn state(&self) -> PermissionRulesState {
        PermissionRulesState {
            settings_folder: get(&self.inner.folder),
            rules: get(&self.inner.rules),
            error: get(&self.inner.error),
        }
    }

    pub fn activity(&self) -> Vec<BlockEvent> {
        self.inner
            .log
            .lock()
            .map(|log| log.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn writable_folder(&self) -> Result<String, String> {
        let folder = crate::app_settings::settings_folder(&self.inner.app).unwrap_or_default();
        if folder.is_empty() || !Path::new(&folder).is_dir() {
            return Err(format!(
                "Choose a settings folder. {} is saved there with the settings file.",
                rules::FILE_NAME
            ));
        }
        Ok(folder)
    }

    pub fn save_rule(&self, rule: PermissionRule) -> Result<PermissionRulesState, String> {
        let folder = self.writable_folder()?;
        {
            let _work = self
                .inner
                .work
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut rule = rules::prepare(rule)?;
            let mut list = get(&self.inner.rules);
            let old = list.iter().find(|existing| existing.id == rule.id).cloned();
            rule.previous = old
                .as_ref()
                .map(|old| old.previous.clone())
                .unwrap_or_default();
            let mut applied = Vec::new();
            if let Some(old) = &old {
                if old.program == rule.program && old.kind == rule.kind {
                    applied = old.applied();
                } else {
                    restore(old, &old.applied(), &mut rule.previous.clone())?;
                    rule.previous.clear();
                }
            }
            let wanted = rule.applied();
            let released: Vec<String> = applied
                .iter()
                .filter(|capability| !wanted.contains(capability))
                .cloned()
                .collect();
            let mut previous = rule.previous.clone();
            restore(&rule, &released, &mut previous)?;
            for capability in &wanted {
                if !previous.contains_key(capability) {
                    previous.insert(
                        capability.clone(),
                        consent::app_value(capability, &rule.program),
                    );
                }
                consent::write_app_value(capability, &rule.program, Some("Deny"))?;
            }
            rule.previous = previous;
            match list.iter_mut().find(|existing| existing.id == rule.id) {
                Some(slot) => *slot = rule,
                None => list.push(rule),
            }
            rules::write(&folder, &list)?;
            set(&self.inner.folder, folder);
            set(&self.inner.error, None);
            set(&self.inner.rules, list);
        }
        self.enforce();
        Ok(self.state())
    }

    pub fn delete_rule(&self, id: &str) -> Result<PermissionRulesState, String> {
        let folder = self.writable_folder()?;
        let _work = self
            .inner
            .work
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut list = get(&self.inner.rules);
        let Some(index) = list.iter().position(|rule| rule.id == id) else {
            return Err("That rule is no longer in the list.".into());
        };
        let rule = list[index].clone();
        restore(&rule, &rule.applied(), &mut rule.previous.clone())?;
        list.remove(index);
        rules::write(&folder, &list)?;
        set(&self.inner.folder, folder);
        set(&self.inner.error, None);
        set(&self.inner.rules, list);
        Ok(self.state())
    }

    /// Holds Store app rules at `Deny` and closes desktop programs that are
    /// using a capability their rule blocks.
    pub fn enforce(&self) {
        let _work = self
            .inner
            .work
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let enabled: Vec<PermissionRule> = get(&self.inner.rules)
            .into_iter()
            .filter(|rule| rule.enabled)
            .collect();
        for rule in enabled.iter().filter(|rule| rule.is_packaged()) {
            for capability in rule.applied() {
                let current = consent::app_value(&capability, &rule.program);
                if consent::value_flag(current.as_deref()) != Some(false) {
                    let _ = consent::write_app_value(&capability, &rule.program, Some("Deny"));
                }
            }
        }
        let desktop: Vec<&PermissionRule> =
            enabled.iter().filter(|rule| !rule.is_packaged()).collect();
        if desktop.is_empty() {
            return;
        }
        let capabilities: HashSet<String> = desktop
            .iter()
            .flat_map(|rule| rule.known_capabilities())
            .collect();
        let mut running: Option<Vec<crate::processes::ProcessInfo>> = None;
        for capability in capabilities {
            for usage in consent::desktop_uses(&capability) {
                if !usage.in_use {
                    continue;
                }
                for rule in desktop.iter().filter(|rule| {
                    rule.capabilities.contains(&capability)
                        && rules::same_program(&rule.program, &usage.path)
                }) {
                    let key = (usage.path.to_lowercase(), capability.clone());
                    {
                        let mut handled = self
                            .inner
                            .handled
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        if handled.get(&key) == Some(&usage.start) {
                            continue;
                        }
                        handled.insert(key, usage.start);
                    }
                    let processes =
                        running.get_or_insert_with(|| crate::processes::list().unwrap_or_default());
                    let pids: Vec<u32> = processes
                        .iter()
                        .filter(|process| rules::same_program(&rule.program, &process.path))
                        .map(|process| process.pid)
                        .collect();
                    for pid in pids {
                        let (outcome, detail) = match crate::processes::kill(pid, false) {
                            Ok(closed) => ("closed", format!("Closed {closed}.")),
                            Err(error) => ("error", error),
                        };
                        self.record(BlockEvent {
                            at: now_millis(),
                            rule_id: rule.id.clone(),
                            rule_name: rule.label(),
                            program: usage.path.clone(),
                            capability: capability.clone(),
                            capability_label: consent::label(&capability),
                            pid,
                            outcome: outcome.into(),
                            detail,
                        });
                    }
                }
            }
        }
    }

    fn record(&self, event: BlockEvent) {
        if let Ok(mut log) = self.inner.log.lock() {
            log.push_front(event.clone());
            log.truncate(LOG_LIMIT);
        }
        let _ = self.inner.app.emit("permissions-blocked", event);
    }
}

/// Puts back the Store app values a rule replaced. Each restored capability is
/// removed from `previous`.
fn restore(
    rule: &PermissionRule,
    capabilities: &[String],
    previous: &mut BTreeMap<String, Option<String>>,
) -> Result<(), String> {
    restore_with(rule, capabilities, previous, consent::write_app_value)
}

fn restore_with(
    rule: &PermissionRule,
    capabilities: &[String],
    previous: &mut BTreeMap<String, Option<String>>,
    mut write: impl FnMut(&str, &str, Option<&str>) -> Result<(), String>,
) -> Result<(), String> {
    if !rule.is_packaged() {
        return Ok(());
    }
    for capability in capabilities {
        let value = previous.remove(capability).flatten();
        write(capability, &rule.program, value.as_deref())?;
    }
    Ok(())
}

fn get<T: Clone + Default>(slot: &Mutex<T>) -> T {
    slot.lock().map(|value| value.clone()).unwrap_or_default()
}

fn set<T>(slot: &Mutex<T>, value: T) {
    if let Ok(mut guard) = slot.lock() {
        *guard = value;
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_previous_values_on_delete() {
        let mut rule = PermissionRule {
            id: "r".into(),
            kind: "packaged".into(),
            program: "Pkg_abc".into(),
            capabilities: vec!["microphone".into(), "webcam".into()],
            ..PermissionRule::default()
        };
        rule.previous
            .insert("microphone".into(), Some("Allow".into()));
        rule.previous.insert("webcam".into(), None);
        let mut writes = Vec::new();
        let mut previous = rule.previous.clone();
        restore_with(
            &rule,
            &rule.applied(),
            &mut previous,
            |capability, key, value| {
                writes.push((
                    capability.to_string(),
                    key.to_string(),
                    value.map(str::to_string),
                ));
                Ok(())
            },
        )
        .unwrap();
        assert!(previous.is_empty());
        assert_eq!(
            writes,
            vec![
                ("microphone".into(), "Pkg_abc".into(), Some("Allow".into())),
                ("webcam".into(), "Pkg_abc".into(), None),
            ]
        );
    }

    #[test]
    fn desktop_rules_never_write_the_registry() {
        let rule = PermissionRule {
            program: r"C:\Apps\zoom.exe".into(),
            capabilities: vec!["microphone".into()],
            ..PermissionRule::default()
        };
        let mut previous = BTreeMap::new();
        restore_with(&rule, &["microphone".into()], &mut previous, |_, _, _| {
            Err("wrote".into())
        })
        .unwrap();
    }
}
