//! Git-style search text.
//!
//! `invoice` finds that word in a file name or in a text file.
//! `/folder` and `src/lib` keep the search inside a folder.
//! `*.env` and `src/*.ts` keep it to a file name. A leading `/` on a file
//! pattern anchors it at the drive root (`/docs/*.md`).
//! `!/node_modules`, `!*.log`, and `!cache` skip a folder, a file name, or an exact name.
//! Quote a phrase: `"amount due"`.

use regex::Regex;

#[derive(Debug)]
pub struct Query {
    pub words: Vec<String>,
    pub folders: Vec<Vec<String>>,
    pub globs: Vec<PathGlob>,
    pub exclude_folders: Vec<Vec<String>>,
    pub exclude_globs: Vec<PathGlob>,
    pub exclude_names: Vec<String>,
}

#[derive(Debug)]
pub struct PathGlob {
    regex: Regex,
    name_only: bool,
}

pub fn parse(input: &str) -> Result<Query, String> {
    let mut query = Query {
        words: Vec::new(),
        folders: Vec::new(),
        globs: Vec::new(),
        exclude_folders: Vec::new(),
        exclude_globs: Vec::new(),
        exclude_names: Vec::new(),
    };
    for token in tokenize(input) {
        let (excluded, body) = split_exclude(&token);
        if body.is_empty() {
            continue;
        }
        if is_glob(&body) {
            let glob = compile_glob(&body)?;
            if excluded {
                query.exclude_globs.push(glob);
            } else {
                query.globs.push(glob);
            }
            continue;
        }
        if is_path(&body) {
            let parts = path_parts(&body);
            if parts.is_empty() {
                continue;
            }
            if excluded {
                query.exclude_folders.push(parts);
            } else {
                query.folders.push(parts);
            }
            continue;
        }
        if excluded {
            query.exclude_names.push(body);
        } else {
            query.words.push(body);
        }
    }
    if query.words.is_empty() && query.folders.is_empty() && query.globs.is_empty() {
        return Err("Add a word, a /folder, or a file name such as *.env.".into());
    }
    Ok(query)
}

impl Query {
    pub fn folders_match(&self, components: &[String]) -> bool {
        self.folders
            .iter()
            .all(|sequence| contains_sequence(components, sequence))
    }

    pub fn dir_excluded(&self, name: &str, components: &[String]) -> bool {
        self.exclude_names
            .iter()
            .any(|excluded| eq_ci(excluded, name))
            || self
                .exclude_folders
                .iter()
                .any(|sequence| contains_sequence(components, sequence))
    }

    pub fn file_excluded(&self, name: &str, relative: &str, dir_components: &[String]) -> bool {
        if self.dir_excluded(name, dir_components) {
            return true;
        }
        self.exclude_globs
            .iter()
            .any(|glob| glob.matches(name, relative))
    }

    pub fn file_globs_match(&self, name: &str, relative: &str) -> bool {
        self.globs.is_empty() || self.globs.iter().any(|glob| glob.matches(name, relative))
    }
}

impl PathGlob {
    fn matches(&self, name: &str, relative: &str) -> bool {
        if self.name_only {
            self.regex.is_match(name)
        } else {
            self.regex.is_match(relative)
        }
    }
}

pub(crate) fn find_ci(haystack: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    if !needle.is_ascii() {
        return haystack.to_lowercase().find(&needle.to_lowercase());
    }
    let bytes = haystack.as_bytes();
    let needle_bytes = needle.as_bytes();
    let last = bytes.len() - needle_bytes.len();
    let mut index = 0;
    while index <= last {
        if haystack.is_char_boundary(index)
            && bytes[index..index + needle_bytes.len()].eq_ignore_ascii_case(needle_bytes)
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

pub(crate) fn contains_ci(haystack: &str, needle: &str) -> bool {
    find_ci(haystack, needle).is_some()
}

pub(crate) fn eq_ci(left: &str, right: &str) -> bool {
    left == right || left.eq_ignore_ascii_case(right) || left.to_lowercase() == right.to_lowercase()
}

fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        if ch == '"' {
            let mut word = String::new();
            for next in chars.by_ref() {
                if next == '"' {
                    break;
                }
                word.push(next);
            }
            if !word.is_empty() {
                tokens.push(word);
            }
            continue;
        }
        let mut word = String::from(ch);
        while let Some(next) = chars.peek() {
            if next.is_whitespace() {
                break;
            }
            word.push(chars.next().unwrap_or_default());
        }
        tokens.push(word);
    }
    tokens
}

fn split_exclude(token: &str) -> (bool, String) {
    let body = if let Some(rest) = token.strip_prefix(":!") {
        return (true, rest.trim().to_string());
    } else if let Some(rest) = token.strip_prefix('!') {
        rest
    } else {
        token
    };
    (
        token.starts_with('!') || token.starts_with(":!"),
        body.trim().to_string(),
    )
}

fn is_glob(token: &str) -> bool {
    token.contains('*') || token.contains('?')
}

fn is_path(token: &str) -> bool {
    token.contains('/') || token.contains('\\')
}

fn path_parts(token: &str) -> Vec<String> {
    token
        .split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != "." && !is_drive(part))
        .map(str::to_string)
        .collect()
}

pub(crate) fn is_drive(part: &str) -> bool {
    let mut chars = part.chars();
    matches!(
        (chars.next(), chars.next(), chars.next()),
        (Some(letter), Some(':'), None) if letter.is_ascii_alphabetic()
    )
}

fn compile_glob(raw: &str) -> Result<PathGlob, String> {
    let anchored = raw.starts_with('/') || raw.starts_with('\\');
    let pattern = raw.trim_matches(['/', '\\']).replace('\\', "/");
    if pattern.is_empty() {
        return Err(format!("\"{raw}\" is not a file name."));
    }
    let name_only = !pattern.contains('/') && !pattern.contains("**");
    let body = glob_body(&pattern);
    let expression = if name_only || anchored {
        format!("(?i)^{body}$")
    } else {
        format!("(?i)(?:^|.*/){body}$")
    };
    let regex = Regex::new(&expression).map_err(|_| format!("\"{raw}\" is not a file name."))?;
    Ok(PathGlob { regex, name_only })
}

fn glob_body(pattern: &str) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut body = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '*' && chars.get(index + 1) == Some(&'*') {
            body.push_str(".*");
            index += 2;
            if chars.get(index) == Some(&'/') {
                index += 1;
            }
            continue;
        }
        match chars[index] {
            '*' => body.push_str("[^/]*"),
            '?' => body.push_str("[^/]"),
            other => body.push_str(&regex::escape(&other.to_string())),
        }
        index += 1;
    }
    body
}

fn contains_sequence(components: &[String], sequence: &[String]) -> bool {
    if sequence.is_empty() || components.len() < sequence.len() {
        return false;
    }
    components.windows(sequence.len()).any(|window| {
        window
            .iter()
            .zip(sequence)
            .all(|(component, expected)| eq_ci(component, expected))
    })
}

#[cfg(test)]
mod tests {
    use super::{contains_sequence, parse};

    fn comps(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| (*part).to_string()).collect()
    }

    #[test]
    fn classifies_git_style_tokens() {
        let query = parse(r#""exact phrase" /src/lib *.env !*.log !/dist !cache"#).unwrap();
        assert_eq!(query.words, vec!["exact phrase".to_string()]);
        assert_eq!(query.folders, vec![comps(&["src", "lib"])]);
        assert_eq!(query.globs.len(), 1);
        assert!(query.globs[0].name_only);
        assert_eq!(query.exclude_globs.len(), 1);
        assert_eq!(query.exclude_folders, vec![comps(&["dist"])]);
        assert_eq!(query.exclude_names, vec!["cache".to_string()]);
    }

    #[test]
    fn parse_rejects_a_blank_or_exclude_only_search() {
        assert!(parse("   ").is_err());
        assert!(parse("!/node_modules !*.log").is_err());
    }

    #[test]
    fn folders_match_a_path_sequence_anywhere() {
        let query = parse("/src/lib").unwrap();
        assert!(query.folders_match(&comps(&["C:", "proj", "src", "lib", "inner"])));
        assert!(!query.folders_match(&comps(&["C:", "proj", "src"])));
        assert!(contains_sequence(
            &comps(&["Users", "Connor"]),
            &comps(&["Users", "Connor"])
        ));
    }

    #[test]
    fn globs_match_file_names_and_anchored_paths() {
        let query = parse("*.env src/*.ts /top/*.md").unwrap();
        assert!(query.file_globs_match("app.env", "dir/app.env"));
        assert!(query.file_globs_match(".env", ".env"));
        assert!(!query.file_globs_match("app.env.bak", "app.env.bak"));
        assert!(query.file_globs_match("main.ts", "pkg/src/main.ts"));
        assert!(!query.file_globs_match("main.ts", "pkg/src/nested/main.ts"));
        assert!(query.file_globs_match("readme.md", "top/readme.md"));
        assert!(!query.file_globs_match("readme.md", "nested/top/readme.md"));
    }

    #[test]
    fn a_drive_letter_is_not_a_folder_name() {
        let query = parse("C:/Users/Connor").unwrap();
        assert_eq!(query.folders, vec![comps(&["Users", "Connor"])]);
    }
}
