//! Saved prompt templates with `{{field}}` fill-in fields (item 18).
//!
//! Templates live in `<buffdeck_home>/templates.json` as a JSON array of
//! `{ "name": "...", "text": "..." }`. A field is written `{{name}}`; names are
//! trimmed and may hold letters, digits, `_`, `-`, and spaces.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    pub text: String,
}

pub fn templates_path() -> PathBuf {
    crate::config::buffdeck_home().join("templates.json")
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == ' ')
}

/// Spans `(start, end, name)` of every valid `{{name}}` field in `text`.
fn field_spans(text: &str) -> Vec<(usize, usize, String)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'{'
            && bytes[i + 1] == b'{'
            && let Some(rel) = text[i + 2..].find("}}")
        {
            let inner = &text[i + 2..i + 2 + rel];
            let name = inner.trim();
            if valid_name(name) {
                let end = i + 2 + rel + 2;
                out.push((i, end, name.to_string()));
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Unique field names in order of first appearance.
pub fn fields(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, _, name) in field_spans(text) {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// Fill every `{{name}}` field from `values`. A missing or empty value is an
/// error and no partial text is returned.
pub fn fill(text: &str, values: &[(String, String)]) -> Result<String, String> {
    let spans = field_spans(text);
    let lookup = |name: &str| -> Option<&str> {
        values
            .iter()
            .rev()
            .find(|(k, _)| k.trim() == name)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    };
    for (_, _, name) in &spans {
        if lookup(name).is_none() {
            return Err(format!("missing value for field: {}", name));
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (start, end, name) in spans {
        out.push_str(&text[last..start]);
        out.push_str(lookup(&name).unwrap_or(""));
        last = end;
    }
    out.push_str(&text[last..]);
    Ok(out)
}

/// Parse `key=value` words (split at the first `=`; words without `=` are ignored).
pub fn parse_values(words: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for w in words {
        if let Some((k, v)) = w.split_once('=') {
            let k = k.trim();
            if !k.is_empty() {
                out.push((k.to_string(), v.trim().to_string()));
            }
        }
    }
    out
}

fn sanitize(mut list: Vec<Template>) -> Vec<Template> {
    let mut seen: Vec<String> = Vec::new();
    list.retain_mut(|t| {
        t.name = t.name.trim().to_string();
        if t.name.is_empty() || t.text.trim().is_empty() || seen.contains(&t.name) {
            return false;
        }
        seen.push(t.name.clone());
        true
    });
    list
}

/// Read a template list. A missing or corrupt file gives an empty list.
pub fn load_from(path: &Path) -> Vec<Template> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    match serde_json::from_str::<Vec<Template>>(&raw) {
        Ok(list) => sanitize(list),
        Err(_) => Vec::new(),
    }
}

pub fn load() -> Vec<Template> {
    load_from(&templates_path())
}

/// Write a template list through a temp file and a rename.
pub fn save_to(path: &Path, list: &[Template]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create folder: {}", e))?;
    }
    let text = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, text).map_err(|e| format!("cannot write templates: {}", e))?;
    fs::rename(&tmp, path).map_err(|e| format!("cannot save templates: {}", e))
}

pub fn save(list: &[Template]) -> Result<(), String> {
    save_to(&templates_path(), list)
}

/// Parse an exported template list and check every entry.
pub fn import_json(text: &str) -> Result<Vec<Template>, String> {
    let mut list: Vec<Template> =
        serde_json::from_str(text).map_err(|e| format!("invalid template file: {}", e))?;
    let mut seen: Vec<String> = Vec::new();
    for (i, t) in list.iter_mut().enumerate() {
        t.name = t.name.trim().to_string();
        if t.name.is_empty() {
            return Err(format!("template {} has no name", i + 1));
        }
        if t.text.trim().is_empty() {
            return Err(format!("template '{}' has no text", t.name));
        }
        if seen.contains(&t.name) {
            return Err(format!("duplicate template name: {}", t.name));
        }
        seen.push(t.name.clone());
    }
    Ok(list)
}

pub fn export_json(list: &[Template]) -> String {
    serde_json::to_string_pretty(list).unwrap_or_else(|_| "[]".to_string())
}

/// Add a template. Empty names/text and duplicate names are refused.
pub fn add(list: &mut Vec<Template>, t: Template) -> Result<(), String> {
    let name = t.name.trim().to_string();
    if name.is_empty() {
        return Err("template name is empty".to_string());
    }
    if t.text.trim().is_empty() {
        return Err(format!("template '{}' has no text", name));
    }
    if list.iter().any(|x| x.name == name) {
        return Err(format!("duplicate template name: {}", name));
    }
    list.push(Template { name, text: t.text });
    Ok(())
}

pub fn remove(list: &mut Vec<Template>, name: &str) -> bool {
    let name = name.trim();
    if let Some(pos) = list.iter().position(|t| t.name == name) {
        list.remove(pos);
        true
    } else {
        false
    }
}

pub fn move_up(list: &mut [Template], idx: usize) -> bool {
    if idx == 0 || idx >= list.len() {
        return false;
    }
    list.swap(idx - 1, idx);
    true
}

pub fn move_down(list: &mut [Template], idx: usize) -> bool {
    if idx + 1 >= list.len() {
        return false;
    }
    list.swap(idx, idx + 1);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vals(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn fields_are_unique_and_ordered() {
        let text = "Review {{project}} on {{ branch }} then {{project}} again {{}} {{bad!}} {{x";
        assert_eq!(
            fields(text),
            vec!["project".to_string(), "branch".to_string()]
        );
        assert!(fields("no fields here").is_empty());
    }

    #[test]
    fn fill_replaces_every_field() {
        let text = "Review {{project}} on {{branch}}; {{project}} again";
        let out = fill(text, &vals(&[("project", "buffdeck"), ("branch", "main")])).unwrap();
        assert_eq!(out, "Review buffdeck on main; buffdeck again");
        // Values are not expanded again.
        let out = fill("{{a}}", &vals(&[("a", "{{b}}"), ("b", "x")])).unwrap();
        assert_eq!(out, "{{b}}");
    }

    #[test]
    fn fill_missing_or_empty_field_is_an_error() {
        let err = fill(
            "Review {{project}} on {{branch}}",
            &vals(&[("project", "p")]),
        )
        .expect_err("missing branch");
        assert_eq!(err, "missing value for field: branch");
        let err = fill("Review {{project}}", &vals(&[("project", "   ")]))
            .expect_err("empty value counts as missing");
        assert_eq!(err, "missing value for field: project");
    }

    #[test]
    fn parse_values_reads_key_value_words() {
        let words: Vec<String> = ["project=deck", "branch=main", "flag", "=x", "a=b=c"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            parse_values(&words),
            vec![
                ("project".to_string(), "deck".to_string()),
                ("branch".to_string(), "main".to_string()),
                ("a".to_string(), "b=c".to_string()),
            ]
        );
    }

    #[test]
    fn import_and_export_roundtrip() {
        let list = vec![
            Template {
                name: "Review".into(),
                text: "Review {{project}}".into(),
            },
            Template {
                name: "Tests".into(),
                text: "Write tests for {{project}}".into(),
            },
        ];
        let text = export_json(&list);
        assert_eq!(import_json(&text).unwrap(), list);
        assert!(import_json("not json").is_err());
        let dup = r#"[{"name":"a","text":"x"},{"name":"a","text":"y"}]"#;
        assert!(import_json(dup).unwrap_err().contains("duplicate"));
        let empty = r#"[{"name":" ","text":"x"}]"#;
        assert!(import_json(empty).unwrap_err().contains("no name"));
        let no_text = r#"[{"name":"a","text":"  "}]"#;
        assert!(import_json(no_text).unwrap_err().contains("no text"));
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "bd_templates_{}_{}",
            std::process::id(),
            crate::util::now_ms()
        ));
        let path = dir.join("templates.json");
        assert!(load_from(&path).is_empty());
        let list = vec![Template {
            name: "Review".into(),
            text: "Review {{project}}".into(),
        }];
        save_to(&path, &list).unwrap();
        assert_eq!(load_from(&path), list);
        fs::write(&path, "{broken").unwrap();
        assert!(load_from(&path).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_remove_and_reorder() {
        let mut list = Vec::new();
        add(
            &mut list,
            Template {
                name: " A ".into(),
                text: "one".into(),
            },
        )
        .unwrap();
        add(
            &mut list,
            Template {
                name: "B".into(),
                text: "two".into(),
            },
        )
        .unwrap();
        add(
            &mut list,
            Template {
                name: "C".into(),
                text: "three".into(),
            },
        )
        .unwrap();
        assert_eq!(list[0].name, "A");
        assert!(
            add(
                &mut list,
                Template {
                    name: "A".into(),
                    text: "dup".into()
                }
            )
            .is_err()
        );
        assert!(
            add(
                &mut list,
                Template {
                    name: " ".into(),
                    text: "x".into()
                }
            )
            .is_err()
        );
        assert!(
            add(
                &mut list,
                Template {
                    name: "D".into(),
                    text: " ".into()
                }
            )
            .is_err()
        );
        assert!(!move_up(&mut list, 0));
        assert!(move_up(&mut list, 2));
        assert_eq!(
            list.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            vec!["A", "C", "B"]
        );
        assert!(!move_down(&mut list, 2));
        assert!(move_down(&mut list, 0));
        assert_eq!(
            list.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            vec!["C", "A", "B"]
        );
        assert!(remove(&mut list, "A"));
        assert!(!remove(&mut list, "A"));
        assert_eq!(list.len(), 2);
    }
}
