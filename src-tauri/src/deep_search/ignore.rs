//! Extra paths Deep Search skips, one gitignore pattern per line.
//! A line without a drive is applied under every drive that is searched.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use crate::storage::exclude::{Exclude, normalize_rules};

pub struct IgnoreSet {
    text: String,
    cache: Mutex<HashMap<String, Exclude>>,
}

impl IgnoreSet {
    pub fn new(text: &str) -> Self {
        Self {
            text: normalize_rules(text),
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn excludes(&self, path: &Path, is_dir: bool) -> bool {
        if self.text.trim().is_empty() {
            return false;
        }
        let Some(drive) = drive_of(path) else {
            return false;
        };
        let relative = relative_of(path);
        if relative.is_empty() {
            return false;
        }
        let mut cache = self
            .cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let exclude = cache
            .entry(drive.clone())
            .or_insert_with(|| Exclude::parse(&self.text, &drive).0);
        exclude.excludes(&relative, is_dir)
    }
}

fn drive_of(path: &Path) -> Option<String> {
    let text = path.to_string_lossy();
    let text = text.trim_start_matches(r"\\?\");
    let bytes = text.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        .then(|| format!("{}:", (bytes[0] as char).to_ascii_uppercase()))
}

fn relative_of(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.trim_start_matches("//?/");
    let rest = if text.len() >= 2 && text.as_bytes()[1] == b':' {
        &text[2..]
    } else {
        text
    };
    rest.trim_start_matches('/').to_string()
}
