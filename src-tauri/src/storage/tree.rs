//! A scanned drive as one flat arena of folders and files. Folder sizes are the
//! sum of everything under them, and every query reads from this arena.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::ScanMethod;
use super::exclude::{Exclude, child_path};

pub const NONE: u32 = u32::MAX;

const DIR: u8 = 1;
const REACHABLE: u8 = 2;
const REMOVED: u8 = 4;

#[derive(Clone, Copy, Default)]
struct Node {
    name_start: u32,
    name_len: u16,
    flags: u8,
    parent: u32,
    size: u64,
    allocated: u64,
    files: u32,
    /// Unix seconds. For a folder this is the newest time anywhere under it.
    modified: u32,
    accessed: u32,
}

pub struct Entry<'a> {
    pub name: &'a str,
    pub is_dir: bool,
    pub size: u64,
    pub allocated: u64,
    pub modified: u32,
    pub accessed: u32,
}

#[derive(Default)]
pub struct TreeBuilder {
    names: String,
    nodes: Vec<Node>,
}

impl TreeBuilder {
    /// Node 0 is the drive itself, named like `C:`.
    pub fn with_root(drive: &str) -> Self {
        let mut builder = Self::default();
        builder.push(
            NONE,
            Entry {
                name: drive,
                is_dir: true,
                size: 0,
                allocated: 0,
                modified: 0,
                accessed: 0,
            },
        );
        builder
    }

    pub fn push(&mut self, parent: u32, entry: Entry<'_>) -> u32 {
        let id = self.nodes.len() as u32;
        let name = truncate_name(entry.name);
        let name_start = self.names.len() as u32;
        self.names.push_str(name);
        self.nodes.push(Node {
            name_start,
            name_len: name.len() as u16,
            flags: if entry.is_dir { DIR } else { 0 },
            parent,
            size: if entry.is_dir { 0 } else { entry.size },
            allocated: if entry.is_dir { 0 } else { entry.allocated },
            files: u32::from(!entry.is_dir),
            modified: entry.modified,
            accessed: entry.accessed,
        });
        id
    }

    pub fn set_parent(&mut self, id: u32, parent: u32) {
        if let Some(node) = self.nodes.get_mut(id as usize) {
            node.parent = parent;
        }
    }

    /// Builds the index. Anything `exclude` matches is left out with everything under it.
    pub fn finish(self, drive: &str, method: ScanMethod, exclude: &Exclude) -> ScanIndex {
        let Self { names, mut nodes } = self;
        let count = nodes.len();

        let mut child_start = vec![0u32; count + 1];
        for node in nodes.iter().skip(1) {
            if (node.parent as usize) < count {
                child_start[node.parent as usize + 1] += 1;
            }
        }
        for index in 0..count {
            child_start[index + 1] += child_start[index];
        }
        let mut fill = child_start.clone();
        let mut child_ids = vec![0u32; child_start[count] as usize];
        for (id, node) in nodes.iter().enumerate().skip(1) {
            let parent = node.parent as usize;
            if parent < count && parent != id {
                child_ids[fill[parent] as usize] = id as u32;
                fill[parent] += 1;
            }
        }

        // Breadth-first from the drive gives parents before children, so
        // walking it backwards adds every child into its parent exactly once.
        let mut order = Vec::with_capacity(count);
        if count > 0 {
            nodes[0].flags |= REACHABLE;
            order.push(0u32);
        }
        // With exclude rules, each folder's path under the drive is kept only
        // until its own children have been checked.
        let filter = !exclude.is_empty();
        let mut relative: HashMap<u32, String> = HashMap::new();
        if filter {
            relative.insert(0, String::new());
        }
        let mut excluded = 0u32;
        let mut cursor = 0;
        while cursor < order.len() {
            let id = order[cursor] as usize;
            cursor += 1;
            let parent_path = if filter {
                relative.remove(&(id as u32))
            } else {
                None
            };
            for &child in &child_ids[child_start[id] as usize..child_start[id + 1] as usize] {
                let node = &mut nodes[child as usize];
                if node.flags & REACHABLE != 0 {
                    continue;
                }
                if let Some(parent_path) = &parent_path {
                    let start = node.name_start as usize;
                    let path =
                        child_path(parent_path, &names[start..start + node.name_len as usize]);
                    let is_dir = node.flags & DIR != 0;
                    if exclude.excludes(&path, is_dir) {
                        excluded += 1;
                        continue;
                    }
                    if is_dir {
                        relative.insert(child, path);
                    }
                }
                node.flags |= REACHABLE;
                order.push(child);
            }
        }
        for &id in order.iter().rev().take(order.len().saturating_sub(1)) {
            let node = nodes[id as usize];
            let parent = &mut nodes[node.parent as usize];
            parent.size += node.size;
            parent.allocated += node.allocated;
            parent.files += node.files;
            parent.modified = parent.modified.max(node.modified);
        }

        ScanIndex {
            drive: drive.to_string(),
            method,
            duration_ms: 0,
            scanned_at: 0,
            unreadable: 0,
            note: String::new(),
            excluded,
            exclude_rules: String::new(),
            names,
            nodes,
            child_start,
            child_ids,
        }
    }
}

fn truncate_name(name: &str) -> &str {
    if name.len() <= u16::MAX as usize {
        return name;
    }
    let mut end = u16::MAX as usize;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub allocated: u64,
    pub files: u32,
    pub modified: u32,
    pub has_children: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderListing {
    pub node: StorageNode,
    pub children: Vec<StorageNode>,
    /// Children left out by the limit, and their combined size.
    pub hidden: u32,
    pub hidden_size: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub folder: String,
    pub size: u64,
    pub modified: u32,
    pub accessed: u32,
    pub category: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionStat {
    pub extension: String,
    pub size: u64,
    pub files: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionGroup {
    pub category: String,
    pub label: String,
    pub size: u64,
    pub files: u32,
    pub top: Vec<ExtensionStat>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DevJunkItem {
    pub path: String,
    pub kind: String,
    pub label: String,
    pub project: String,
    pub project_path: String,
    pub size: u64,
    pub files: u32,
    pub modified: u32,
}

/// One file that might have a copy elsewhere.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub path: String,
    pub size: u64,
    pub modified: u32,
    pub accessed: u32,
    pub name: String,
}

pub struct ScanIndex {
    pub drive: String,
    pub method: ScanMethod,
    pub duration_ms: u64,
    pub scanned_at: u64,
    pub unreadable: u32,
    pub note: String,
    /// Files and folders left out by exclude rules. A folder counts once.
    pub excluded: u32,
    /// The rules these results follow.
    pub exclude_rules: String,
    names: String,
    nodes: Vec<Node>,
    child_start: Vec<u32>,
    child_ids: Vec<u32>,
}

/// Folders that belong to Windows, installed programs, or app data. Build
/// output under them is not the user's project, so it is not offered.
const DEV_JUNK_SKIP: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "appdata",
    "$recycle.bin",
    "system volume information",
];

impl ScanIndex {
    pub fn total_size(&self) -> u64 {
        self.nodes.first().map_or(0, |root| root.size)
    }

    pub fn total_files(&self) -> u32 {
        self.nodes.first().map_or(0, |root| root.files)
    }

    fn live(&self, id: u32) -> bool {
        let flags = self.nodes[id as usize].flags;
        flags & REACHABLE != 0 && flags & REMOVED == 0
    }

    fn is_dir(&self, id: u32) -> bool {
        self.nodes[id as usize].flags & DIR != 0
    }

    pub fn name(&self, id: u32) -> &str {
        let node = &self.nodes[id as usize];
        let start = node.name_start as usize;
        &self.names[start..start + node.name_len as usize]
    }

    fn children(&self, id: u32) -> impl Iterator<Item = u32> + '_ {
        let start = self.child_start[id as usize] as usize;
        let end = self.child_start[id as usize + 1] as usize;
        self.child_ids[start..end]
            .iter()
            .copied()
            .filter(|child| self.live(*child))
    }

    fn has_child(&self, id: u32, name: &str) -> bool {
        self.children(id)
            .any(|child| same_name(self.name(child), name))
    }

    fn ancestors(&self, id: u32) -> impl Iterator<Item = u32> + '_ {
        let mut current = self.nodes[id as usize].parent;
        std::iter::from_fn(move || {
            if current == NONE {
                return None;
            }
            let id = current;
            current = self.nodes[id as usize].parent;
            Some(id)
        })
    }

    pub fn path(&self, id: u32) -> String {
        if id == 0 {
            return format!("{}\\", self.name(0));
        }
        let mut parts = vec![self.name(id)];
        for ancestor in self.ancestors(id) {
            parts.push(self.name(ancestor));
        }
        parts.reverse();
        parts.join("\\")
    }

    pub fn find(&self, path: &str) -> Option<u32> {
        let trimmed = path.trim().trim_end_matches(['\\', '/']);
        let rest = trimmed
            .get(..self.drive.len())
            .filter(|prefix| prefix.eq_ignore_ascii_case(&self.drive))
            .map(|_| &trimmed[self.drive.len()..])?;
        let mut current = 0u32;
        for part in rest.split(['\\', '/']).filter(|part| !part.is_empty()) {
            current = self
                .children(current)
                .find(|child| same_name(self.name(*child), part))?;
        }
        Some(current)
    }

    pub fn size_of(&self, path: &str) -> Option<u64> {
        self.find(path).map(|id| self.nodes[id as usize].size)
    }

    fn view(&self, id: u32) -> StorageNode {
        let node = &self.nodes[id as usize];
        StorageNode {
            name: if id == 0 {
                format!("{}\\", self.name(0))
            } else {
                self.name(id).to_string()
            },
            path: self.path(id),
            is_dir: node.flags & DIR != 0,
            size: node.size,
            allocated: node.allocated,
            files: node.files,
            modified: node.modified,
            has_children: node.flags & DIR != 0 && self.children(id).next().is_some(),
        }
    }

    pub fn listing(&self, path: &str, limit: usize) -> Result<FolderListing, String> {
        let id = self
            .find(path)
            .ok_or_else(|| format!("{path} is not in the last scan. Scan again to see it."))?;
        let mut children: Vec<u32> = self.children(id).collect();
        children.sort_by(|left, right| {
            let (left_node, right_node) =
                (&self.nodes[*left as usize], &self.nodes[*right as usize]);
            right_node.size.cmp(&left_node.size)
        });
        let limit = limit.max(1);
        let hidden: Vec<u32> = children.split_off(children.len().min(limit));
        Ok(FolderListing {
            node: self.view(id),
            children: children.into_iter().map(|child| self.view(child)).collect(),
            hidden: hidden.len() as u32,
            hidden_size: hidden
                .iter()
                .map(|child| self.nodes[*child as usize].size)
                .sum(),
        })
    }

    fn files(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.nodes.len() as u32).filter(|id| self.live(*id) && !self.is_dir(*id))
    }

    fn file_entry(&self, id: u32) -> FileEntry {
        let node = &self.nodes[id as usize];
        let name = self.name(id);
        FileEntry {
            name: name.to_string(),
            path: self.path(id),
            folder: if node.parent == NONE {
                String::new()
            } else {
                self.path(node.parent)
            },
            size: node.size,
            modified: node.modified,
            accessed: node.accessed,
            category: category_of(name).to_string(),
        }
    }

    fn top_files(&self, mut ids: Vec<u32>, limit: usize) -> Vec<FileEntry> {
        let by_size = |left: &u32, right: &u32| {
            self.nodes[*right as usize]
                .size
                .cmp(&self.nodes[*left as usize].size)
        };
        if ids.len() > limit && limit > 0 {
            ids.select_nth_unstable_by(limit - 1, by_size);
            ids.truncate(limit);
        }
        ids.sort_by(by_size);
        ids.into_iter().map(|id| self.file_entry(id)).collect()
    }

    pub fn largest_files(
        &self,
        limit: usize,
        min_size: u64,
        category: Option<&str>,
    ) -> Vec<FileEntry> {
        let ids = self
            .files()
            .filter(|id| self.nodes[*id as usize].size >= min_size)
            .filter(|id| category.is_none_or(|wanted| category_of(self.name(*id)) == wanted))
            .collect();
        self.top_files(ids, limit)
    }

    /// Files not opened or changed since `cutoff` (unix seconds).
    pub fn old_files(&self, cutoff: u32, min_size: u64, limit: usize) -> Vec<FileEntry> {
        let ids = self
            .files()
            .filter(|id| {
                let node = &self.nodes[*id as usize];
                let last = node.modified.max(node.accessed);
                node.size >= min_size && last > 0 && last < cutoff
            })
            .filter(|id| !self.under_system(*id))
            .collect();
        self.top_files(ids, limit)
    }

    fn under_system(&self, id: u32) -> bool {
        self.ancestors(id).any(|ancestor| {
            let name = self.name(ancestor);
            ancestor != 0
                && self.nodes[ancestor as usize].parent == 0
                && [
                    "windows",
                    "program files",
                    "program files (x86)",
                    "programdata",
                    "$recycle.bin",
                    "system volume information",
                ]
                .iter()
                .any(|skip| name.eq_ignore_ascii_case(skip))
        })
    }

    pub fn extensions(&self) -> Vec<ExtensionGroup> {
        let mut groups: HashMap<&'static str, (u64, u32, HashMap<String, (u64, u32)>)> =
            HashMap::new();
        for id in self.files() {
            let name = self.name(id);
            let size = self.nodes[id as usize].size;
            let group = groups.entry(category_of(name)).or_default();
            group.0 += size;
            group.1 += 1;
            let stat = group.2.entry(extension(name)).or_default();
            stat.0 += size;
            stat.1 += 1;
        }
        let mut result: Vec<ExtensionGroup> = groups
            .into_iter()
            .map(|(category, (size, files, extensions))| {
                let mut top: Vec<ExtensionStat> = extensions
                    .into_iter()
                    .map(|(extension, (size, files))| ExtensionStat {
                        extension,
                        size,
                        files,
                    })
                    .collect();
                top.sort_by(|left, right| right.size.cmp(&left.size));
                top.truncate(8);
                ExtensionGroup {
                    category: category.to_string(),
                    label: category_label(category).to_string(),
                    size,
                    files,
                    top,
                }
            })
            .collect();
        result.sort_by(|left, right| right.size.cmp(&left.size));
        result
    }

    fn dev_kind(&self, id: u32) -> Option<(&'static str, &'static str)> {
        let name = self.name(id).to_ascii_lowercase();
        let parent = self.nodes[id as usize].parent;
        if parent == NONE {
            return None;
        }
        let sibling = |marker: &str| self.has_child(parent, marker);
        let sibling_ending = |endings: &[&str]| {
            self.children(parent).any(|child| {
                let child_name = self.name(child).to_ascii_lowercase();
                endings.iter().any(|ending| child_name.ends_with(ending))
            })
        };
        match name.as_str() {
            "node_modules" => Some(("node-modules", "Node packages")),
            "target" if sibling("Cargo.toml") => Some(("rust-target", "Rust build output")),
            ".gradle" => Some(("gradle", "Gradle cache")),
            "build" if sibling("build.gradle") || sibling("build.gradle.kts") => {
                Some(("gradle-build", "Gradle build output"))
            }
            "build" | "dist" | "out" if sibling("package.json") => {
                Some(("js-build", "JavaScript build output"))
            }
            ".next" | ".nuxt" | ".turbo" | ".parcel-cache" | ".svelte-kit" | ".angular"
            | ".expo"
                if sibling("package.json") =>
            {
                Some(("js-cache", "Framework cache"))
            }
            "__pycache__" => Some(("python-cache", "Python bytecode cache")),
            ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".tox" => {
                Some(("python-cache", "Python tool cache"))
            }
            ".venv" | "venv" | "env" if self.has_child(id, "pyvenv.cfg") => {
                Some(("python-venv", "Python virtual environment"))
            }
            "bin" | "obj" if sibling_ending(&[".csproj", ".fsproj", ".vbproj", ".sln"]) => {
                Some(("dotnet", ".NET build output"))
            }
            _ => None,
        }
    }

    pub fn dev_junk(&self, min_size: u64) -> Vec<DevJunkItem> {
        let candidates: HashMap<u32, (&'static str, &'static str)> = (1..self.nodes.len() as u32)
            .filter(|id| self.live(*id) && self.is_dir(*id))
            .filter_map(|id| self.dev_kind(id).map(|kind| (id, kind)))
            .collect();
        let skip: HashSet<&str> = DEV_JUNK_SKIP.iter().copied().collect();
        let mut items: Vec<DevJunkItem> = candidates
            .iter()
            .filter(|(id, _)| self.nodes[**id as usize].size >= min_size)
            .filter(|(id, _)| {
                self.ancestors(**id).all(|ancestor| {
                    !candidates.contains_key(&ancestor)
                        && !skip.contains(self.name(ancestor).to_ascii_lowercase().as_str())
                })
            })
            .map(|(id, (kind, label))| {
                let node = &self.nodes[*id as usize];
                DevJunkItem {
                    path: self.path(*id),
                    kind: kind.to_string(),
                    label: label.to_string(),
                    project: self.name(node.parent).to_string(),
                    project_path: self.path(node.parent),
                    size: node.size,
                    files: node.files,
                    modified: self.nodes[node.parent as usize].modified,
                }
            })
            .collect();
        items.sort_by(|left, right| right.size.cmp(&left.size));
        items.truncate(5000);
        items
    }

    /// Files of at least `min_size` that share their size with another file.
    /// Windows' own folders are left out because they are full of hard links.
    pub fn duplicate_candidates(&self, min_size: u64) -> Vec<Vec<Candidate>> {
        let mut by_size: HashMap<u64, Vec<u32>> = HashMap::new();
        for id in self.files() {
            let size = self.nodes[id as usize].size;
            if size >= min_size {
                by_size.entry(size).or_default().push(id);
            }
        }
        by_size
            .into_values()
            .filter(|ids| ids.len() > 1)
            .map(|ids| {
                ids.into_iter()
                    .filter(|id| !self.under_system(*id))
                    .map(|id| {
                        let node = &self.nodes[id as usize];
                        Candidate {
                            path: self.path(id),
                            size: node.size,
                            modified: node.modified,
                            accessed: node.accessed,
                            name: self.name(id).to_string(),
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|group| group.len() > 1)
            .collect()
    }

    /// Takes a removed file or folder out of the totals without a rescan.
    pub fn mark_removed(&mut self, path: &str) -> Option<u64> {
        let id = self.find(path)?;
        if id == 0 {
            return None;
        }
        Some(self.remove_node(id))
    }

    /// Takes out what new exclude rules match, and returns those paths.
    pub fn apply_exclude(&mut self, exclude: &Exclude) -> Vec<String> {
        if exclude.is_empty() {
            return Vec::new();
        }
        let mut matched = Vec::new();
        let mut stack = vec![(0u32, String::new())];
        while let Some((id, relative)) = stack.pop() {
            for child in self.children(id) {
                let path = child_path(&relative, self.name(child));
                let is_dir = self.is_dir(child);
                if exclude.excludes(&path, is_dir) {
                    matched.push(child);
                } else if is_dir {
                    stack.push((child, path));
                }
            }
        }
        let paths = matched.iter().map(|id| self.path(*id)).collect();
        for id in &matched {
            self.remove_node(*id);
        }
        self.excluded += matched.len() as u32;
        paths
    }

    fn remove_node(&mut self, id: u32) -> u64 {
        let node = self.nodes[id as usize];
        let mut current = node.parent;
        while current != NONE {
            let ancestor = &mut self.nodes[current as usize];
            ancestor.size = ancestor.size.saturating_sub(node.size);
            ancestor.allocated = ancestor.allocated.saturating_sub(node.allocated);
            ancestor.files = ancestor.files.saturating_sub(node.files);
            current = ancestor.parent;
        }
        let mut stack = vec![id];
        while let Some(each) = stack.pop() {
            self.nodes[each as usize].flags |= REMOVED;
            let start = self.child_start[each as usize] as usize;
            let end = self.child_start[each as usize + 1] as usize;
            stack.extend_from_slice(&self.child_ids[start..end]);
        }
        node.size
    }
}

pub fn same_name(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
        || (!left.is_ascii() && left.to_lowercase() == right.to_lowercase())
}

pub fn extension(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 && name.len() - dot <= 12 => name[dot + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

pub const CATEGORIES: &[(&str, &str)] = &[
    ("video", "Video"),
    ("images", "Pictures"),
    ("audio", "Music and audio"),
    ("documents", "Documents"),
    ("archives", "Archives"),
    ("installers", "Installers and disk images"),
    ("code", "Code and build files"),
    ("programs", "Programs and libraries"),
    ("system", "System and app data"),
    ("other", "Other"),
];

pub fn category_label(category: &str) -> &'static str {
    CATEGORIES
        .iter()
        .find(|(id, _)| *id == category)
        .map_or("Other", |(_, label)| label)
}

pub fn category_of(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "pagefile.sys" | "hiberfil.sys" | "swapfile.sys"
    ) {
        return "system";
    }
    match extension(name).as_str() {
        "mp4" | "mkv" | "mov" | "avi" | "wmv" | "webm" | "m4v" | "flv" | "mpg" | "mpeg"
        | "m2ts" | "mts" | "3gp" | "vob" => "video",
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "heif" | "tif" | "tiff"
        | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "psd" | "svg" | "ico" | "avif" => {
            "images"
        }
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "wma" | "opus" | "aiff" | "mid" => "audio",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "xlsm" | "ppt" | "pptx" | "txt" | "rtf"
        | "odt" | "ods" | "odp" | "md" | "csv" | "epub" | "one" | "pst" | "ost" => "documents",
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "cab" | "lz4" => {
            "archives"
        }
        "iso" | "img" | "vhd" | "vhdx" | "vmdk" | "vdi" | "qcow2" | "msi" | "msix"
        | "msixbundle" | "appx" | "appxbundle" | "dmg" | "wim" | "esd" | "msp" => "installers",
        "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "rs" | "py" | "pyc" | "c" | "cc" | "cpp"
        | "h" | "hpp" | "cs" | "java" | "class" | "jar" | "go" | "json" | "map" | "rlib"
        | "rmeta" | "pdb" | "obj" | "o" | "lib" | "a" | "node" | "wasm" | "d" | "ilk" | "ipch"
        | "pch" | "idb" => "code",
        "exe" | "dll" | "sys" | "mui" | "ocx" | "so" | "dylib" | "efi" | "drv" | "winmd" => {
            "programs"
        }
        "db" | "sqlite" | "sqlite3" | "ldb" | "log" | "etl" | "dat" | "bin" | "pak" | "cache"
        | "tmp" | "dmp" | "edb" | "evtx" | "blf" | "regtrans-ms" | "jrs" | "chk" | "vhdpmem" => {
            "system"
        }
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64) -> Entry<'_> {
        Entry {
            name,
            is_dir: false,
            size,
            allocated: size,
            modified: 100,
            accessed: 100,
        }
    }

    fn dir(name: &str) -> Entry<'_> {
        Entry {
            name,
            is_dir: true,
            size: 0,
            allocated: 0,
            modified: 0,
            accessed: 0,
        }
    }

    fn sample() -> ScanIndex {
        sample_excluding(&Exclude::none())
    }

    fn sample_excluding(exclude: &Exclude) -> ScanIndex {
        let mut builder = TreeBuilder::with_root("C:");
        let users = builder.push(0, dir("Users"));
        let app = builder.push(users, dir("app"));
        builder.push(app, file("package.json", 10));
        let modules = builder.push(app, dir("node_modules"));
        let nested = builder.push(modules, dir("left-pad"));
        let deeper = builder.push(nested, dir("node_modules"));
        builder.push(deeper, file("index.js", 4000));
        builder.push(nested, file("index.js", 2000));
        let rust = builder.push(users, dir("crate"));
        builder.push(rust, file("Cargo.toml", 0));
        let target = builder.push(rust, dir("target"));
        builder.push(target, file("app.exe", 9000));
        let lonely = builder.push(users, dir("notes"));
        let not_rust = builder.push(lonely, dir("target"));
        builder.push(not_rust, file("plan.txt", 500));
        builder.push(0, file("pagefile.sys", 100_000));
        builder.finish("C:", ScanMethod::Walk, exclude)
    }

    fn rules(text: &str) -> Exclude {
        Exclude::parse(text, "C:").0
    }

    #[test]
    fn exclude_rules_leave_matches_out_of_the_totals() {
        let index = sample_excluding(&rules("node_modules/\n*.sys\nC:\\Users\\notes\\\n"));
        assert_eq!(index.total_size(), 10 + 9000);
        assert_eq!(index.total_files(), 3);
        assert_eq!(index.excluded, 3);
        assert_eq!(index.find(r"C:\Users\app\node_modules"), None);
        assert_eq!(index.find(r"C:\Users\notes"), None);
        assert!(index.find(r"C:\Users\crate\target").is_some());
    }

    #[test]
    fn new_rules_trim_a_scan_already_in_memory() {
        let mut index = sample();
        let removed = index.apply_exclude(&rules("*.exe\nleft-pad/\n"));
        assert_eq!(removed.len(), 2);
        assert!(removed.contains(&r"C:\Users\crate\target\app.exe".to_string()));
        assert!(removed.contains(&r"C:\Users\app\node_modules\left-pad".to_string()));
        assert_eq!(index.size_of(r"C:\Users"), Some(10 + 500));
        assert_eq!(index.excluded, 2);
        assert!(index.apply_exclude(&Exclude::none()).is_empty());
    }

    #[test]
    fn folder_sizes_add_up_from_the_bottom() {
        let index = sample();
        assert_eq!(index.total_size(), 10 + 4000 + 2000 + 9000 + 500 + 100_000);
        assert_eq!(index.total_files(), 7);
        assert_eq!(index.size_of(r"C:\Users\app"), Some(6010));
        assert_eq!(index.size_of(r"c:\users\APP\node_modules\"), Some(6000));
        assert_eq!(
            index.path(index.find(r"C:\Users\crate\target").unwrap()),
            r"C:\Users\crate\target"
        );
        assert_eq!(index.path(0), r"C:\");
    }

    #[test]
    fn listing_puts_the_biggest_first() {
        let index = sample();
        let listing = index.listing(r"C:\", 1).unwrap();
        assert_eq!(listing.children[0].name, "pagefile.sys");
        assert_eq!(listing.hidden, 1);
        assert_eq!(listing.hidden_size, 15_510);
    }

    #[test]
    fn dev_junk_needs_its_project_marker_and_skips_nested_copies() {
        let index = sample();
        let junk = index.dev_junk(0);
        let paths: Vec<&str> = junk.iter().map(|item| item.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![r"C:\Users\crate\target", r"C:\Users\app\node_modules"]
        );
        assert_eq!(junk[1].project, "app");
    }

    #[test]
    fn a_removed_folder_leaves_the_totals() {
        let mut index = sample();
        assert_eq!(index.mark_removed(r"C:\Users\app\node_modules"), Some(6000));
        assert_eq!(index.size_of(r"C:\Users\app"), Some(10));
        assert_eq!(index.find(r"C:\Users\app\node_modules"), None);
        assert_eq!(index.total_files(), 5);
        assert!(
            index
                .largest_files(10, 0, None)
                .iter()
                .all(|file| file.name != "index.js")
        );
    }

    #[test]
    fn categories_follow_the_extension() {
        assert_eq!(category_of("Movie.MKV"), "video");
        assert_eq!(category_of("pagefile.sys"), "system");
        assert_eq!(category_of("driver.sys"), "programs");
        assert_eq!(category_of(".gitignore"), "other");
        assert_eq!(extension("archive.tar.gz"), "gz");
    }
}
