use std::collections::HashSet;
use std::path::PathBuf;

use super::cache::{DbCache, JsonlCache, WholeCache};
use super::model::{SourceState, Tool, ToolStatus, UsageRecord};
use super::sources::{claude, codex, copilot, gemini, grok, opencode};
use super::sqlite;

/// Every local log, read incrementally and held in memory as usage records only.
#[derive(Default)]
pub struct Scanner {
    claude: JsonlCache<claude::ClaudeParser>,
    codex: JsonlCache<codex::CodexParser>,
    grok: JsonlCache<grok::GrokParser>,
    gemini: WholeCache,
    copilot: WholeCache,
    opencode_legacy: WholeCache,
    opencode_db: DbCache,
    statuses: Vec<(Tool, ToolStatus)>,
}

impl Scanner {
    /// Reads whatever changed since the last call. Hidden tools are skipped and dropped.
    pub fn refresh(&mut self, hidden: &HashSet<Tool>) {
        let mut statuses = Vec::new();

        if hidden.contains(&Tool::Claude) {
            self.claude.clear();
        } else {
            let (files, folder) = claude::files();
            let failed = self.claude.refresh(files);
            statuses.push((
                Tool::Claude,
                file_status(
                    folder,
                    self.claude.len(),
                    failed,
                    self.claude.records().next().is_some(),
                ),
            ));
        }

        if hidden.contains(&Tool::Codex) {
            self.codex.clear();
        } else {
            let (files, folder) = codex::files();
            let failed = self.codex.refresh(files);
            statuses.push((
                Tool::Codex,
                file_status(
                    Some(folder),
                    self.codex.len(),
                    failed,
                    self.codex.records().next().is_some(),
                ),
            ));
        }

        if hidden.contains(&Tool::Gemini) {
            self.gemini.clear();
        } else {
            let (files, folder) = gemini::files();
            let failed = self.gemini.refresh(files, gemini::parse);
            statuses.push((
                Tool::Gemini,
                file_status(
                    Some(folder),
                    self.gemini.len(),
                    failed,
                    self.gemini.records().next().is_some(),
                ),
            ));
        }

        if hidden.contains(&Tool::Opencode) {
            self.opencode_legacy.clear();
            self.opencode_db.clear();
        } else {
            statuses.push((Tool::Opencode, self.refresh_opencode()));
        }

        if hidden.contains(&Tool::Copilot) {
            self.copilot.clear();
        } else {
            let (files, folder) = copilot::files();
            let failed = self.copilot.refresh(files, copilot::parse);
            statuses.push((
                Tool::Copilot,
                file_status(
                    Some(folder),
                    self.copilot.len(),
                    failed,
                    self.copilot.records().next().is_some(),
                ),
            ));
        }

        if hidden.contains(&Tool::Grok) {
            self.grok.clear();
        } else {
            let (files, folder) = grok::files();
            let failed = self.grok.refresh(files);
            let mut status = file_status(
                Some(folder),
                self.grok.len(),
                failed,
                self.grok.records().next().is_some(),
            );
            if status.state == SourceState::NoData {
                status.message = Some(
                    "Grok Build hasn't written any token usage to its logs on this computer yet."
                        .into(),
                );
            }
            statuses.push((Tool::Grok, status));
        }

        self.statuses = statuses;
    }

    fn refresh_opencode(&mut self) -> ToolStatus {
        let folder = opencode::root();
        let database = opencode::database();
        let mut error = None;
        if database.is_file() {
            let files = sqlite::files(&database);
            if self.opencode_db.stale(&files) {
                match opencode::read_database(&database) {
                    Ok(records) => self.opencode_db.store(&files, records),
                    Err(message) => error = Some(message),
                }
            }
        } else {
            self.opencode_db.clear();
        }
        let failed = self
            .opencode_legacy
            .refresh(opencode::legacy_files(), opencode::parse_legacy);
        let has_data =
            !self.opencode_db.records.is_empty() || self.opencode_legacy.records().next().is_some();
        let files = self.opencode_legacy.len() + usize::from(database.is_file());
        let mut status = file_status(Some(folder), files, failed, has_data);
        if let Some(message) = error {
            status.state = if has_data {
                status.state
            } else {
                SourceState::Error
            };
            status.message = Some(message);
        }
        status
    }

    pub fn statuses(&self) -> &[(Tool, ToolStatus)] {
        &self.statuses
    }

    pub fn records(&self) -> impl Iterator<Item = &UsageRecord> {
        self.claude
            .records()
            .chain(self.codex.records())
            .chain(self.grok.records())
            .chain(self.gemini.records())
            .chain(self.copilot.records())
            .chain(self.opencode_legacy.records())
            .chain(self.opencode_db.records.iter())
    }

    pub fn codex_states(&self) -> impl Iterator<Item = &codex::CodexParser> {
        self.codex.states()
    }
}

fn file_status(folder: Option<PathBuf>, files: usize, failed: u32, has_data: bool) -> ToolStatus {
    let exists = folder.as_ref().is_some_and(|folder| folder.exists()) || files > 0;
    let data_path = folder.map(|folder| folder.display().to_string());
    let mut status = if has_data {
        ToolStatus::new(SourceState::Ok, None, data_path)
    } else if exists {
        ToolStatus::new(
            SourceState::NoData,
            Some("No token usage found yet.".into()),
            data_path,
        )
    } else {
        ToolStatus::new(
            SourceState::NotInstalled,
            Some("No data folder found on this computer.".into()),
            data_path,
        )
    };
    status.files = files as u32;
    if failed > 0 {
        let note = format!("{failed} file(s) couldn't be read.");
        status.message = Some(match status.message {
            Some(message) => format!("{message} {note}"),
            None => note,
        });
        if !has_data {
            status.state = SourceState::Error;
        }
    }
    status
}
