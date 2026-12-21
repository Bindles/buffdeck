//! New-project preflight checks: name and folder checks, overlap with existing
//! projects and which PC fits the tools named in the idea.

use super::*;
use serde::Serialize;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

// ------------------------------------------------------------------ preflight checks

/// One existing project that may overlap with the new idea.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct SimilarProject {
    pub name: String,
    pub path: String,
    pub shared: Vec<String>,
    pub score: u32,
}

/// Which machine fits the idea best, based on the tools it names.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct MachineCheck {
    /// `here` | `split` | `windows` | `other` | `check`
    pub fit: String,
    pub label: String,
    pub reasons: Vec<String>,
    pub tools: Vec<String>,
}

/// Checks run before a new project is created (shown in the UI and CLI).
#[derive(Clone, Debug, Serialize)]
pub struct Preflight {
    pub name: String,
    pub valid: bool,
    pub error: Option<String>,
    pub path: String,
    pub folder_exists: bool,
    pub similar: Vec<SimilarProject>,
    pub machine: MachineCheck,
    pub notes: Vec<String>,
}

const STOP_WORDS: &[&str] = &[
    "the", "this", "that", "with", "from", "your", "have", "will", "into", "for", "and", "app",
    "apps", "project", "projects", "tool", "tools", "simple", "build", "makes", "make", "create",
    "using", "about", "idea", "new", "system", "code", "file", "files", "data", "user", "users",
];

/// Lowercase alphanumeric words of 4+ letters, without the stop words, sorted
/// and unique.
fn idea_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() {
            cur.extend(c.to_lowercase());
        } else if !cur.is_empty() {
            if cur.chars().count() >= 4 && !STOP_WORDS.contains(&cur.as_str()) {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.chars().count() >= 4 && !STOP_WORDS.contains(&cur.as_str()) {
        out.push(cur);
    }
    out.sort();
    out.dedup();
    out
}

fn read_prefix(path: &Path, max_chars: usize) -> String {
    let Ok(text) = fs::read_to_string(path) else {
        return String::new();
    };
    text.chars().take(max_chars).collect()
}

struct Candidate {
    name: String,
    path: PathBuf,
}

/// Existing projects from the map (projects + archived) and from immediate
/// non-hidden subfolders of `root`. Duplicates by path are skipped.
fn existing_candidates(root: &Path) -> Vec<Candidate> {
    let map = read_map(root, &root.join(MAP_FILE_NAME));
    let mut out: Vec<Candidate> = Vec::new();
    for p in map.projects.into_iter().chain(map.archived) {
        let p = p.path.trim();
        if p.is_empty() {
            continue;
        }
        let path = PathBuf::from(p);
        let name = match path.file_name() {
            Some(n) => n.to_string_lossy().to_string(),
            None => continue,
        };
        if !out.iter().any(|c| c.path == path) {
            out.push(Candidate { name, path });
        }
    }
    if let Ok(rd) = fs::read_dir(root) {
        for ent in rd.flatten() {
            let fname = ent.file_name().to_string_lossy().to_string();
            let path = ent.path();
            if fname.starts_with('.') || !path.is_dir() {
                continue;
            }
            if !out.iter().any(|c| c.path == path) {
                out.push(Candidate { name: fname, path });
            }
        }
    }
    out
}

fn contains_word(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = hay[start..].find(needle) {
        let abs = start + pos;
        let end = abs + needle.len();
        let before_ok = hay[..abs]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after_ok = hay[end..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
        // Keywords are ASCII, so abs + 1 is always a char boundary.
        start = abs + 1;
    }
    false
}

fn find_similar_projects(root: &Path, name: &str, idea: &str) -> Vec<SimilarProject> {
    let new_tokens = idea_tokens(&format!("{name} {idea}"));
    if new_tokens.is_empty() {
        return Vec::new();
    }
    let new_name = name.trim().to_lowercase();
    let mut found: Vec<SimilarProject> = Vec::new();
    for cand in existing_candidates(root) {
        let cand_name_lower = cand.name.to_lowercase();
        if cand_name_lower == new_name && !new_name.is_empty() {
            continue;
        }
        let readme = read_prefix(&cand.path.join("README.md"), 800);
        let todo = read_prefix(&cand.path.join("TODO.md"), 300);
        let text = format!("{} {} {}", cand.name, readme, todo);
        let cand_tokens = idea_tokens(&text);
        let mut shared: Vec<String> = new_tokens
            .iter()
            .filter(|t| cand_tokens.iter().any(|c| c == *t))
            .cloned()
            .collect();
        let mut score = shared.len() as u32;
        let text_lower = text.to_lowercase();
        // Strong hit: the new name or the candidate name appears as a whole word.
        let name_hit = new_name.chars().count() >= 3 && contains_word(&text_lower, &new_name);
        let cand_hit = cand_name_lower.chars().count() >= 3
            && contains_word(
                &format!("{} {}", name, idea).to_lowercase(),
                &cand_name_lower,
            );
        if name_hit || cand_hit {
            score += 3;
            if shared.is_empty() {
                shared.push(if name_hit {
                    new_name.clone()
                } else {
                    cand_name_lower.clone()
                });
            }
        }
        if score >= 1 {
            found.push(SimilarProject {
                name: cand.name,
                path: cand.path.to_string_lossy().to_string(),
                shared,
                score,
            });
        }
    }
    found.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    found.truncate(4);
    found
}

const WINDOWS_TOOLS: &[&str] = &[
    "windows",
    "win32",
    "win64",
    "winui",
    "wpf",
    "winforms",
    "powershell",
    "cmd.exe",
    ".bat",
    ".exe",
    "directx",
    "visual studio",
    "c#",
    "csharp",
    ".net",
    "dotnet",
    "msix",
    "wsl",
    "xbox",
];
const LINUX_TOOLS: &[&str] = &[
    "linux",
    "hyprland",
    "wayland",
    "systemd",
    "bash",
    "sh script",
    "pacman",
    "apt",
    "omarchy",
    "x11",
    "wlroots",
    "kde",
    "gnome",
];
const MAC_TOOLS: &[&str] = &["macos", "mac os", "osx", "swift", "xcode"];
const HARDWARE_TOOLS: &[&str] = &[
    "cuda",
    "nvidia",
    "gpu",
    "usb device",
    "arduino",
    "serial port",
    "capture card",
    "printer",
    "scanner",
];

fn found_tools(hay: &str, list: &[&str]) -> Vec<String> {
    list.iter()
        .filter(|kw| contains_word(hay, kw))
        .map(|kw| kw.to_string())
        .collect()
}

fn check_machine(name: &str, idea: &str) -> MachineCheck {
    let hay = format!("{} {}", name, idea).to_lowercase();
    let win = found_tools(&hay, WINDOWS_TOOLS);
    let linux = found_tools(&hay, LINUX_TOOLS);
    let mac = found_tools(&hay, MAC_TOOLS);
    let hw = found_tools(&hay, HARDWARE_TOOLS);
    let mut tools: Vec<String> = Vec::new();
    for group in [&win, &linux, &mac, &hw] {
        for t in group {
            if !tools.contains(t) {
                tools.push(t.clone());
            }
        }
    }
    let mut reasons: Vec<String> = Vec::new();
    if !win.is_empty() {
        reasons.push(format!("Mentions Windows tools: {}.", win.join(", ")));
    }
    if !linux.is_empty() {
        reasons.push(format!("Mentions Linux tools: {}.", linux.join(", ")));
    }
    if !mac.is_empty() {
        reasons.push(format!("Mentions Mac tools: {}.", mac.join(", ")));
    }
    if !hw.is_empty() {
        reasons.push(format!(
            "Mentions hardware or local resources: {}.",
            hw.join(", ")
        ));
    }
    let (fit, label) = if !win.is_empty() && !linux.is_empty() {
        (
            "split",
            format!(
                "Split across PCs: {} on the Windows PC, {} on this Linux PC",
                win.join(", "),
                linux.join(", ")
            ),
        )
    } else if !win.is_empty() {
        (
            "windows",
            "Better on the Windows PC (ASUS-TUF-Z790 or your Windows PC)".to_string(),
        )
    } else if !linux.is_empty() {
        ("here", "Fits this Linux PC".to_string())
    } else if !mac.is_empty() {
        ("other", "Needs a Mac (not on this LAN)".to_string())
    } else if !hw.is_empty() {
        ("check", format!("Check hardware first: {}", hw.join(", ")))
    } else {
        (
            "here",
            "Fits this Linux PC (no other machine needed)".to_string(),
        )
    };
    MachineCheck {
        fit: fit.to_string(),
        label,
        reasons,
        tools,
    }
}

/// Run the new-project checks: name and folder, overlap with existing
/// projects, and which PC fits the tools named in the idea. Never creates
/// or changes anything.
pub fn preflight(root: &Path, raw_name: &str, idea: &str) -> Preflight {
    let trimmed = raw_name.trim();
    let validation = validate_name(trimmed);
    let (valid, error) = match &validation {
        Ok(_) => (true, None),
        Err(e) => (false, Some(e.clone())),
    };
    let name = validation.unwrap_or_else(|_| trimmed.to_string());
    let path = root.join(&name);
    let folder_exists = path.exists();
    let mut notes: Vec<String> = Vec::new();
    if folder_exists {
        notes.push(format!(
            "A folder named {} already exists in {}.",
            name,
            root.display()
        ));
    }
    if !root.exists() {
        let parent_ok = root
            .parent()
            .is_none_or(|p| p.as_os_str().is_empty() || p.exists());
        if parent_ok {
            notes.push(format!(
                "Projects root {} does not exist yet; it will be created.",
                root.display()
            ));
        } else {
            notes.push(format!(
                "Projects root {} cannot be created (parent folder is missing).",
                root.display()
            ));
        }
    } else if let Ok(meta) = fs::metadata(root)
        && meta.permissions().readonly()
    {
        notes.push(format!("Projects root {} is read-only.", root.display()));
    }
    let similar = if valid {
        find_similar_projects(root, &name, idea)
    } else {
        Vec::new()
    };
    let machine = check_machine(&name, idea);
    Preflight {
        name,
        valid,
        error,
        path: path.to_string_lossy().to_string(),
        folder_exists,
        similar,
        machine,
        notes,
    }
}

/// Same as [`preflight`], as JSON with `"ok": true`.
pub fn preflight_json(root: &Path, raw_name: &str, idea: &str) -> Value {
    let pf = preflight(root, raw_name, idea);
    let mut v = serde_json::to_value(&pf).unwrap_or_else(|_| json!({}));
    if let Some(obj) = v.as_object_mut() {
        obj.insert("ok".to_string(), Value::Bool(true));
    }
    v
}
