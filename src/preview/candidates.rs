//! Preview target candidates discovered from a project folder.

use super::*;

fn parse_port_token(tok: &str) -> Option<u16> {
    let t = tok.trim_matches(|c: char| {
        matches!(
            c,
            ',' | ';' | ')' | '(' | '"' | '\'' | ']' | '[' | '.' | '!'
        )
    });
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 5 {
        return None;
    }
    let n: u16 = digits.parse().ok()?;
    (1..=65535).contains(&n).then_some(n)
}

/// Find an explicit port in a package.json script command.
pub fn port_in_script(cmd: &str) -> Option<u16> {
    let toks: Vec<&str> = cmd.split_whitespace().collect();
    for (i, tok) in toks.iter().enumerate() {
        let t = tok.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '"' | '\''));
        if let Some(rest) = t.strip_prefix("--port=")
            && let Some(p) = parse_port_token(rest)
        {
            return Some(p);
        }
        if (t == "--port" || t == "-p")
            && let Some(next) = toks.get(i + 1)
            && let Some(p) = parse_port_token(next)
        {
            return Some(p);
        }
        if let Some(rest) = t.strip_prefix("-p=")
            && let Some(p) = parse_port_token(rest)
        {
            return Some(p);
        }
        for prefix in ["PORT=", "port="] {
            if let Some(rest) = t.strip_prefix(prefix)
                && let Some(p) = parse_port_token(rest)
            {
                return Some(p);
            }
        }
        for prefix in ["127.0.0.1:", "localhost:"] {
            if let Some(pos) = t.find(prefix) {
                let rest = &t[pos + prefix.len()..];
                if let Some(p) = parse_port_token(rest) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn default_port_for_script(name: &str, cmd: &str) -> Option<u16> {
    let c = cmd.to_ascii_lowercase();
    if c.contains("vite") && !c.contains("build") {
        Some(5173)
    } else if (c.contains("next") && (c.contains("dev") || c.contains("start")))
        || (c.contains("react-scripts") && c.contains("start"))
    {
        Some(3000)
    } else if c.contains("astro") && (c.contains("dev") || c.contains("preview")) {
        Some(4321)
    } else if c.contains("nuxt") && c.contains("dev") {
        Some(3000)
    } else if c.contains("ng serve") || (c.contains("angular") && c.contains("serve")) {
        Some(4200)
    } else if c.contains("webpack") && c.contains("serve") {
        Some(8080)
    } else if name.contains("dev") || name.contains("serve") || name.contains("preview") {
        Some(3000)
    } else {
        None
    }
}

fn is_regular_no_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.is_file() && !m.file_type().is_symlink())
        .unwrap_or(false)
}

fn package_script_candidates(
    root: &Path,
    seen: &mut std::collections::HashSet<String>,
) -> Vec<Candidate> {
    let mut out = Vec::new();
    let path = root.join("package.json");
    let Ok(meta) = fs::symlink_metadata(&path) else {
        return out;
    };
    if !meta.is_file()
        || meta.file_type().is_symlink()
        || meta.len() > PACKAGE_JSON_MAX_BYTES as u64
    {
        return out;
    }
    let Ok(text) = fs::read_to_string(&path) else {
        return out;
    };
    let Ok(json) = serde_json::from_str::<Value>(&text) else {
        return out;
    };
    let Some(scripts) = json.get("scripts").and_then(|s| s.as_object()) else {
        return out;
    };
    for (name, cmd_val) in scripts {
        if out.len() >= 6 {
            break;
        }
        let cmd = cmd_val.as_str().unwrap_or("");
        let lname = name.to_ascii_lowercase();
        if cmd.trim().is_empty() {
            continue;
        }
        if lname.contains("test") || lname.contains("lint") || lname.contains("build") {
            continue;
        }
        let looks_web = lname.contains("dev")
            || lname.contains("serve")
            || lname.contains("start")
            || lname.contains("preview")
            || lname.contains("watch");
        let explicit_port = port_in_script(cmd);
        if !looks_web && explicit_port.is_none() {
            continue;
        }
        let Some(port) = explicit_port.or_else(|| default_port_for_script(&lname, cmd)) else {
            continue;
        };
        let target = format!("http://127.0.0.1:{}/", port);
        if seen.insert(target.clone()) {
            out.push(Candidate {
                label: format!("script \"{}\" · port {}", name, port),
                target,
            });
        }
    }
    out
}

/// Candidate preview targets for a project: local HTML files, package.json
/// dev/serve/start scripts (with explicit or framework-default ports), and
/// common local dev ports. Capped and de-duplicated.
pub fn candidates(root: &Path) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut local_files: Vec<String> = vec![
        "index.html".into(),
        "public/index.html".into(),
        "dist/index.html".into(),
        "site/index.html".into(),
    ];
    if let Ok(rd) = fs::read_dir(root) {
        let mut names: Vec<String> = rd
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| {
                let lower = n.to_ascii_lowercase();
                !n.starts_with('.') && (lower.ends_with(".html") || lower.ends_with(".htm"))
            })
            .collect();
        names.sort();
        local_files.extend(names);
    }
    local_files.dedup();
    for rel in local_files {
        if out.len() >= 4 {
            break;
        }
        if validate_rel_path(&rel).is_err() {
            continue;
        }
        if !is_regular_no_symlink(&root.join(&rel)) {
            continue;
        }
        if seen.insert(rel.clone()) {
            out.push(Candidate {
                label: format!("{} (local file)", rel),
                target: rel,
            });
        }
    }
    for c in package_script_candidates(root, &mut seen) {
        if out.len() >= 10 {
            break;
        }
        out.push(c);
    }
    for port in [3000u16, 5173, 8000, 8080, 4173, 4200] {
        if out.len() >= 12 {
            break;
        }
        let target = format!("http://127.0.0.1:{}/", port);
        if seen.insert(target.clone()) {
            out.push(Candidate {
                label: format!("Common local port {}", port),
                target,
            });
        }
    }
    out
}
