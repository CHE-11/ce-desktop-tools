//! Exclude rules for Storage Optimizer scans, written like a `.gitignore`.
//! Each line is a pattern relative to the drive being scanned. Windows paths
//! such as `C:\Games\` and `%USERPROFILE%\Videos\` also work, and a rule that
//! names another drive is skipped for this one.

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::{Deserialize, Serialize};

const MAX_RULES_TEXT: usize = 64 * 1024;

/// The `storage` section of the settings file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StorageFile {
    /// One rule per line, like a `.gitignore`.
    pub exclude: String,
}

impl StorageFile {
    pub fn normalize(&mut self) {
        self.exclude = normalize_rules(&self.exclude);
    }
}

pub fn normalize_rules(text: &str) -> String {
    let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text.len() > MAX_RULES_TEXT {
        let mut end = MAX_RULES_TEXT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleProblem {
    /// 1-based.
    pub line: u32,
    pub text: String,
    pub message: String,
}

pub struct Exclude {
    matcher: Option<Gitignore>,
}

enum Line {
    Skip,
    Rule(String),
    Problem(String),
}

impl Exclude {
    pub fn none() -> Self {
        Self { matcher: None }
    }

    /// The rules that apply to `drive` (like `C:`), and the lines that could not be used.
    pub fn parse(text: &str, drive: &str) -> (Self, Vec<RuleProblem>) {
        let mut builder = GitignoreBuilder::new(format!("{drive}\\"));
        let _ = builder.case_insensitive(true);
        let mut problems = Vec::new();
        let mut rules = 0usize;
        for (index, raw) in text.lines().enumerate() {
            let problem = |message: String| RuleProblem {
                line: index as u32 + 1,
                text: raw.trim().to_string(),
                message,
            };
            match translate(raw, drive) {
                Line::Skip => {}
                Line::Problem(message) => problems.push(problem(message)),
                Line::Rule(rule) => match builder.add_line(None, &rule) {
                    Ok(_) => rules += 1,
                    Err(error) => problems.push(problem(describe(&error))),
                },
            }
        }
        if rules == 0 {
            return (Self::none(), problems);
        }
        match builder.build() {
            Ok(matcher) => (
                Self {
                    matcher: Some(matcher),
                },
                problems,
            ),
            Err(error) => {
                problems.push(RuleProblem {
                    line: 0,
                    text: String::new(),
                    message: describe(&error),
                });
                (Self::none(), problems)
            }
        }
    }

    /// Checks every line, whichever drive it names.
    pub fn check(text: &str) -> Vec<RuleProblem> {
        let mut problems = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let drive = drive_prefix(raw.trim()).unwrap_or_else(|| "C:".into());
            let (_, found) = Self::parse(raw, &drive);
            problems.extend(found.into_iter().map(|mut problem| {
                problem.line = index as u32 + 1;
                problem
            }));
        }
        problems
    }

    pub fn is_empty(&self) -> bool {
        self.matcher.is_none()
    }

    /// `relative` is the path under the drive root, like `Users/me/Videos`.
    pub fn excludes(&self, relative: &str, is_dir: bool) -> bool {
        self.matcher
            .as_ref()
            .is_some_and(|matcher| matcher.matched(relative, is_dir).is_ignore())
    }
}

/// Appends `name` to a path under the drive root, like `Users/me`.
pub fn child_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

fn drive_prefix(line: &str) -> Option<String> {
    let line = line.strip_prefix('!').unwrap_or(line);
    let bytes = line.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        .then(|| format!("{}:", (bytes[0] as char).to_ascii_uppercase()))
}

/// Turns one line into a gitignore pattern for `drive`. Backslashes are folder
/// separators here, as they are in Windows paths, not escapes.
fn translate(raw: &str, drive: &str) -> Line {
    let line = raw.trim();
    if line.is_empty() || line.starts_with('#') {
        return Line::Skip;
    }
    let (negated, body) = match line.strip_prefix('!') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, line),
    };
    let Some(expanded) = super::junk::expand_vars(body) else {
        return Line::Problem("Uses a %VARIABLE% that is not set.".into());
    };
    let mut pattern = expanded.replace('\\', "/");
    if let Some(named) = drive_prefix(&pattern) {
        if !named.eq_ignore_ascii_case(drive) {
            return Line::Skip;
        }
        pattern = pattern[2..].to_string();
        if pattern.trim_matches('/').is_empty() {
            return Line::Problem("This would leave out the whole drive.".into());
        }
        if !pattern.starts_with('/') {
            pattern.insert(0, '/');
        }
    } else if pattern.starts_with("//") {
        return Line::Problem("Network paths are not scanned, so this rule does nothing.".into());
    }
    if pattern.trim_matches(['/', '*']).is_empty() {
        return Line::Problem("This would leave out the whole drive.".into());
    }
    if negated {
        pattern.insert(0, '!');
    }
    Line::Rule(pattern)
}

fn describe(error: &ignore::Error) -> String {
    let text = error.to_string();
    let text = text.rsplit(": ").next().unwrap_or(&text);
    format!("Not a valid pattern: {text}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_to_drive<'a>(path: &'a str, drive: &str) -> &'a str {
        path.get(..drive.len())
            .filter(|prefix| prefix.eq_ignore_ascii_case(drive))
            .map_or(path, |_| &path[drive.len()..])
            .trim_start_matches(['\\', '/'])
    }

    fn rules(text: &str) -> Exclude {
        let (exclude, problems) = Exclude::parse(text, "C:");
        assert!(problems.is_empty(), "{problems:?}");
        exclude
    }

    #[test]
    fn names_and_extensions_match_at_any_depth() {
        let exclude = rules("node_modules/\n*.ISO\n");
        assert!(exclude.excludes("Users/me/app/node_modules", true));
        assert!(!exclude.excludes("Users/me/app/node_modules", false));
        assert!(exclude.excludes("Downloads/win11.iso", false));
        assert!(!exclude.excludes("Downloads/win11.img", false));
    }

    #[test]
    fn windows_paths_anchor_to_their_drive() {
        let exclude = rules("C:\\Games\\\nD:\\Media\\\n");
        assert!(exclude.excludes("Games", true));
        assert!(exclude.excludes("games", true));
        assert!(!exclude.excludes("Users/Games", true));
        assert!(!exclude.excludes("Media", true));
        let (on_d, _) = Exclude::parse("C:\\Games\\\nD:\\Media\\\n", "D:");
        assert!(on_d.excludes("Media", true));
        assert!(!on_d.excludes("Games", true));
    }

    #[test]
    fn slashes_in_the_middle_anchor_and_stars_cross_one_folder() {
        let exclude = rules("Users/*/OneDrive/\n");
        assert!(exclude.excludes("Users/me/OneDrive", true));
        assert!(!exclude.excludes("Data/Users/me/OneDrive", true));
        assert!(!exclude.excludes("Users/me/x/OneDrive", true));
    }

    #[test]
    fn brackets_and_braces_in_names_can_be_escaped() {
        let exclude = rules("C:\\Movies\\Film [[]2020] [{]cut[}]\\\n");
        assert!(exclude.excludes("Movies/Film [2020] {cut}", true));
        assert!(!exclude.excludes("Movies/Film 2", true));
    }

    #[test]
    fn a_later_bang_rule_brings_a_file_back() {
        let exclude = rules("# videos\n*.mp4\n!keep.mp4\n");
        assert!(exclude.excludes("a/clip.mp4", false));
        assert!(!exclude.excludes("a/keep.mp4", false));
    }

    #[test]
    fn variables_expand_and_bad_lines_are_reported() {
        let profile = std::env::var("USERPROFILE").unwrap_or_default();
        if let Some(drive) = drive_prefix(&profile) {
            let (exclude, problems) = Exclude::parse("%USERPROFILE%\\Videos\\", &drive);
            assert!(problems.is_empty());
            let relative = relative_to_drive(&profile, &drive).replace('\\', "/");
            assert!(exclude.excludes(&child_path(&relative, "Videos"), true));
        }
        let problems = Exclude::check("%CE_NOT_SET_ANYWHERE%\\x\nC:\\\n*\n\nok/\nD:\\Media\\\n");
        let lines: Vec<u32> = problems.iter().map(|problem| problem.line).collect();
        assert_eq!(lines, vec![1, 2, 3]);
        assert!(Exclude::parse("# only a note\n", "C:").0.is_empty());
    }

    #[test]
    fn paths_become_relative_to_the_drive() {
        assert_eq!(relative_to_drive(r"C:\", "C:"), "");
        assert_eq!(relative_to_drive(r"c:\Users\me", "C:"), r"Users\me");
        assert_eq!(child_path("", "Users"), "Users");
        assert_eq!(child_path("Users", "me"), "Users/me");
    }
}
