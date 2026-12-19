//! MCP server manager for the CODE workspace: read the project
//! `.agents/mcp.json` and the user-level `mcp.json`, and add or remove one
//! project server with explicit confirmation.
//!
//! Nothing here starts a server, approves a tool call, or prints environment
//! values. Env values are never copied into any display string or error; only
//! env variable names are listed. The user-level file is read-only here.

use serde_json::{Map, Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Shown in the MCP panel before any project server is trusted.
pub const TRUST_NOTE: &str =
    "Project MCP config is executable. Review the command and args before you trust it.";
/// Longest server name accepted when adding a server.
pub const MAX_NAME: usize = 48;
/// Longest command line accepted when adding a server.
pub const MAX_COMMAND: usize = 500;
/// Longest command shown in a server row.
pub const MAX_COMMAND_DISPLAY: usize = 200;
/// Longest server name shown in a row.
const MAX_NAME_DISPLAY: usize = 64;

/// One MCP server row from the project or user-level config.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpServer {
    /// Display name (control bytes removed, capped).
    pub name: String,
    /// `"project"` for `.agents/mcp.json`, `"user"` for `<home>/mcp.json`.
    pub scope: &'static str,
    /// Command plus args on one line, capped for display.
    pub command: String,
    /// True unless `disabled: true` or `enabled: false`.
    pub enabled: bool,
    /// Environment variable names only. Values are never stored here.
    pub env_names: Vec<String>,
}

fn clean_display(raw: &str, cap: usize) -> String {
    let flat: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    crate::util::one_line(&flat, cap)
}

fn clean_name(raw: &str) -> String {
    clean_display(raw, MAX_NAME_DISPLAY)
}

/// Validate a server name for adding: 1-48 ASCII letters, digits, `.`, `_`,
/// or `-`. Returns the trimmed name.
pub fn validate_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Enter a server name (1-48 letters, digits, . _ -).".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!(
            "Server name must be {} characters or fewer.",
            MAX_NAME
        ));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err("Server name can use only letters, digits, . _ and -.".into());
    }
    Ok(name.to_string())
}

/// Validate a command line for adding: one non-empty line, no control
/// characters, at most 500 chars, split on whitespace into command and args.
pub fn validate_command(raw: &str) -> Result<Vec<String>, String> {
    let line = raw.trim();
    if line.is_empty() {
        return Err("Enter a command for the server.".into());
    }
    if line.chars().any(|c| c.is_control()) {
        return Err("Command must be one line with no control characters.".into());
    }
    if line.chars().count() > MAX_COMMAND {
        return Err(format!(
            "Command must be {} characters or fewer.",
            MAX_COMMAND
        ));
    }
    let parts: Vec<String> = line.split_whitespace().map(|s| s.to_string()).collect();
    if parts.is_empty() || parts[0].is_empty() {
        return Err("Enter a command for the server.".into());
    }
    Ok(parts)
}

/// Resolve the project root and the project MCP file, refusing `.agents` or
/// `mcp.json` symlinks and anything that resolves outside the project folder.
fn project_paths(folder: &str) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let folder = folder.trim();
    if folder.is_empty() {
        return Err("Open a project folder first.".into());
    }
    let raw = Path::new(folder);
    if !raw.is_dir() {
        return Err("Project folder not found.".into());
    }
    let root = raw
        .canonicalize()
        .map_err(|_| "Project folder not found.".to_string())?;
    let agents = root.join(".agents");
    let file = agents.join("mcp.json");
    if let Ok(meta) = fs::symlink_metadata(&agents) {
        if meta.file_type().is_symlink() {
            return Err("Project .agents is a symlink; refusing to use it.".into());
        }
        if !meta.is_dir() {
            return Err("Project .agents is not a folder.".into());
        }
        let real = agents
            .canonicalize()
            .map_err(|_| "Project .agents is not readable.".to_string())?;
        if !real.starts_with(&root) {
            return Err("Project .agents resolves outside the project folder.".into());
        }
    }
    if let Ok(meta) = fs::symlink_metadata(&file) {
        if meta.file_type().is_symlink() {
            return Err("Project .agents/mcp.json is a symlink; refusing to use it.".into());
        }
        if !meta.is_file() {
            return Err("Project .agents/mcp.json is not a file.".into());
        }
        let real = file
            .canonicalize()
            .map_err(|_| "Project .agents/mcp.json is not readable.".to_string())?;
        if !real.starts_with(&root) {
            return Err("Project .agents/mcp.json resolves outside the project folder.".into());
        }
    }
    Ok((root, agents, file))
}

fn parse_server(name: &str, value: &Value, scope: &'static str) -> Option<McpServer> {
    let obj = value.as_object()?;
    let name = clean_name(name);
    if name.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(cmd) = obj.get("command").and_then(|v| v.as_str()) {
        let cmd = clean_display(cmd, MAX_COMMAND_DISPLAY);
        if !cmd.is_empty() {
            parts.push(cmd);
        }
    }
    if let Some(args) = obj.get("args").and_then(|v| v.as_array()) {
        for arg in args {
            if let Some(s) = arg.as_str() {
                let one = clean_display(s, 160);
                if !one.is_empty() {
                    parts.push(one);
                }
            }
        }
    }
    let command = if parts.is_empty() {
        "(no command)".to_string()
    } else {
        crate::util::one_line(&parts.join(" "), MAX_COMMAND_DISPLAY)
    };
    let enabled = !(obj.get("disabled").and_then(|v| v.as_bool()) == Some(true)
        || obj.get("enabled").and_then(|v| v.as_bool()) == Some(false));
    let mut env_names: Vec<String> = Vec::new();
    if let Some(env) = obj.get("env").and_then(|v| v.as_object()) {
        for key in env.keys() {
            let one = clean_display(key, 40);
            if !one.is_empty() && !env_names.contains(&one) {
                env_names.push(one);
            }
        }
        env_names.sort();
    }
    Some(McpServer {
        name,
        scope,
        command,
        enabled,
        env_names,
    })
}

/// Return the `mcpServers` (or legacy `servers`) object from a parsed file.
/// A missing map is not an error; a non-object map is.
fn servers_object<'a>(
    root: &'a Value,
    label: &str,
) -> Result<Option<&'a Map<String, Value>>, String> {
    let obj = root
        .as_object()
        .ok_or_else(|| format!("{label} must be a JSON object."))?;
    let key = if obj.contains_key("mcpServers") {
        "mcpServers"
    } else if obj.contains_key("servers") {
        "servers"
    } else {
        return Ok(None);
    };
    match obj.get(key) {
        Some(Value::Object(map)) => Ok(Some(map)),
        _ => Err(format!("{label}: \"{key}\" must be a JSON object.")),
    }
}

fn servers_map_mut(root: &mut Value) -> Result<&mut Map<String, Value>, String> {
    let obj = root
        .as_object_mut()
        .ok_or_else(|| "Project .agents/mcp.json must be a JSON object.".to_string())?;
    let key = if obj.contains_key("servers") && !obj.contains_key("mcpServers") {
        "servers"
    } else {
        "mcpServers"
    };
    if !obj.contains_key(key) {
        obj.insert(key.to_string(), json!({}));
    }
    match obj.get_mut(key) {
        Some(Value::Object(map)) => Ok(map),
        _ => Err(format!(
            "Project .agents/mcp.json: \"{key}\" must be a JSON object."
        )),
    }
}

fn load_project_doc(file: &Path) -> Result<Value, String> {
    if !file.exists() {
        return Ok(json!({ "mcpServers": {} }));
    }
    let raw = fs::read_to_string(file)
        .map_err(|_| "Project .agents/mcp.json is not readable.".to_string())?;
    let root: Value = serde_json::from_str(&raw).map_err(|_| {
        "Project .agents/mcp.json is not valid JSON; fix it before editing.".to_string()
    })?;
    if !root.is_object() {
        return Err("Project .agents/mcp.json must be a JSON object.".to_string());
    }
    Ok(root)
}

#[cfg(unix)]
fn set_private(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_private(_path: &Path) {}

fn write_atomic(dir: &Path, file: &Path, body: &str) -> Result<(), String> {
    let tmp = dir.join(format!(".mcp.json.tmp.{}", std::process::id()));
    {
        let mut f =
            fs::File::create(&tmp).map_err(|e| format!("Could not write .agents/mcp.json: {e}"))?;
        f.write_all(body.as_bytes())
            .map_err(|e| format!("Could not write .agents/mcp.json: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("Could not write .agents/mcp.json: {e}"))?;
    }
    set_private(&tmp);
    fs::rename(&tmp, file).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Could not save .agents/mcp.json: {e}")
    })
}

fn encode_doc(root: &Value) -> Result<String, String> {
    let body = serde_json::to_string_pretty(root)
        .map_err(|e| format!("Could not encode mcp.json: {e}"))?;
    Ok(format!("{body}\n"))
}

/// List project servers (`.agents/mcp.json` in `folder`) followed by user
/// servers (`<home>/mcp.json`). Missing files are fine. Only env variable
/// names are returned, never values.
pub fn list_servers_in(folder: &str, home: &Path) -> Result<Vec<McpServer>, String> {
    let mut out = Vec::new();
    let folder = folder.trim();
    if !folder.is_empty() {
        let (_, _, file) = project_paths(folder)?;
        if file.is_file() {
            let raw = fs::read_to_string(&file)
                .map_err(|_| "Project .agents/mcp.json is not readable.".to_string())?;
            let root: Value = serde_json::from_str(&raw)
                .map_err(|_| "Project .agents/mcp.json is not valid JSON.".to_string())?;
            if let Some(map) = servers_object(&root, "Project .agents/mcp.json")? {
                for (name, value) in map {
                    if let Some(s) = parse_server(name, value, "project") {
                        out.push(s);
                    }
                }
            }
        }
    }
    let user_file = home.join("mcp.json");
    if user_file.is_file() {
        let raw = fs::read_to_string(&user_file)
            .map_err(|_| "User mcp.json is not readable.".to_string())?;
        let root: Value = serde_json::from_str(&raw)
            .map_err(|_| "User mcp.json is not valid JSON.".to_string())?;
        if let Some(map) = servers_object(&root, "User mcp.json")? {
            for (name, value) in map {
                if let Some(s) = parse_server(name, value, "user") {
                    out.push(s);
                }
            }
        }
    }
    Ok(out)
}

/// List project and user MCP servers for `folder`, using the current
/// `BUFFDECK_HOME` for the user-level file.
pub fn list_servers(folder: &str) -> Result<Vec<McpServer>, String> {
    let home = crate::config::buffdeck_home();
    list_servers_in(folder, &home)
}

/// Add one server to the project `.agents/mcp.json`. Refuses duplicates, bad
/// names or commands, symlinked config, and paths outside the project folder.
/// The user-level file is never changed.
pub fn add_project_server(
    folder: &str,
    name: &str,
    command_line: &str,
) -> Result<McpServer, String> {
    let name = validate_name(name)?;
    let parts = validate_command(command_line)?;
    let (_, agents, file) = project_paths(folder)?;
    let mut root = load_project_doc(&file)?;
    {
        let map = servers_map_mut(&mut root)?;
        if map.keys().any(|k| clean_name(k) == name) {
            return Err(format!("Server {name} already exists in this project."));
        }
        let mut entry = Map::new();
        entry.insert("command".into(), Value::String(parts[0].clone()));
        let args: Vec<Value> = parts
            .iter()
            .skip(1)
            .map(|a| Value::String(a.clone()))
            .collect();
        entry.insert("args".into(), Value::Array(args));
        map.insert(name.clone(), Value::Object(entry));
    }
    fs::create_dir_all(&agents)
        .map_err(|_| "Could not create the project .agents folder.".to_string())?;
    // Re-check after creating .agents so a racing symlink cannot redirect the write.
    let (_, agents, file) = project_paths(folder)?;
    let body = encode_doc(&root)?;
    write_atomic(&agents, &file, &body)?;
    Ok(McpServer {
        name,
        scope: "project",
        command: crate::util::one_line(&parts.join(" "), MAX_COMMAND_DISPLAY),
        enabled: true,
        env_names: Vec::new(),
    })
}

/// Remove one server from the project `.agents/mcp.json` only. Returns false
/// when the server is not present. Never touches the user-level file.
pub fn remove_project_server(folder: &str, name: &str) -> Result<bool, String> {
    let wanted = clean_name(name);
    if wanted.is_empty() {
        return Err("Server name is empty.".into());
    }
    let (_, agents, file) = project_paths(folder)?;
    if !file.exists() {
        return Ok(false);
    }
    let mut root = load_project_doc(&file)?;
    let removed = {
        let map = servers_map_mut(&mut root)?;
        let key = map
            .keys()
            .find(|k| k.as_str() == wanted || clean_name(k) == wanted)
            .cloned();
        match key {
            Some(k) => map.remove(&k).is_some(),
            None => false,
        }
    };
    if !removed {
        return Ok(false);
    }
    let body = encode_doc(&root)?;
    write_atomic(&agents, &file, &body)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> TempDir {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "buffdeck-mcp-test-{}-{}-{}",
                std::process::id(),
                tag,
                n
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write(path: &Path, body: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, body).unwrap();
    }

    #[test]
    fn lists_project_and_user_servers_with_names_only_env() {
        let project = TempDir::new("list-proj");
        let home = TempDir::new("list-home");
        write(
            &project.path().join(".agents/mcp.json"),
            r#"{
                "mcpServers": {
                    "alpha": {
                        "command": "npx",
                        "args": ["-y", "server-a"],
                        "env": {"API_KEY": "super-secret-value-1", "DEBUG": "1"}
                    },
                    "beta": {
                        "command": "node",
                        "args": ["b.js"],
                        "disabled": true,
                        "env": {"BETA_TOKEN": "super-secret-value-2"}
                    }
                }
            }"#,
        );
        write(
            &home.path().join("mcp.json"),
            r#"{"servers": {"gamma": {"command": "uvx", "args": ["g"], "enabled": false}}}"#,
        );
        let list = list_servers_in(project.path().to_str().unwrap(), home.path()).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].name, "alpha");
        assert_eq!(list[0].scope, "project");
        assert_eq!(list[0].command, "npx -y server-a");
        assert!(list[0].enabled);
        assert_eq!(
            list[0].env_names,
            vec!["API_KEY".to_string(), "DEBUG".to_string()]
        );
        assert_eq!(list[1].name, "beta");
        assert!(!list[1].enabled);
        assert_eq!(list[2].name, "gamma");
        assert_eq!(list[2].scope, "user");
        assert!(!list[2].enabled);
        let shown = format!("{:?}", list);
        assert!(!shown.contains("super-secret-value"));
        assert!(!shown.contains("secret"));
        for s in &list {
            assert!(!s.command.contains("super-secret"));
        }
    }

    #[test]
    fn missing_files_are_empty_and_user_file_is_read_only() {
        let project = TempDir::new("missing-proj");
        let home = TempDir::new("missing-home");
        let list = list_servers_in(project.path().to_str().unwrap(), home.path()).unwrap();
        assert!(list.is_empty());
        let user = home.path().join("mcp.json");
        let before = r#"{"mcpServers":{"mine":{"command":"run","env":{"KEY":"secret"}}}}"#;
        write(&user, before);
        add_project_server(project.path().to_str().unwrap(), "docs", "npx -y docs").unwrap();
        remove_project_server(project.path().to_str().unwrap(), "docs").unwrap();
        assert_eq!(fs::read_to_string(&user).unwrap(), before);
        let list = list_servers_in(project.path().to_str().unwrap(), home.path()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].scope, "user");
        assert_eq!(list[0].env_names, vec!["KEY".to_string()]);
    }

    #[test]
    fn add_list_remove_project_server_roundtrip() {
        let project = TempDir::new("roundtrip");
        let folder = project.path().to_str().unwrap();
        let added = add_project_server(folder, "docs", "npx -y @mcp/docs --flag").unwrap();
        assert_eq!(added.name, "docs");
        assert_eq!(added.scope, "project");
        assert_eq!(added.command, "npx -y @mcp/docs --flag");
        assert!(added.enabled);
        let file = project.path().join(".agents/mcp.json");
        assert!(file.is_file());
        let doc: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(doc["mcpServers"]["docs"]["command"], "npx");
        assert_eq!(doc["mcpServers"]["docs"]["args"][0], "-y");
        assert_eq!(doc["mcpServers"]["docs"]["args"][2], "--flag");

        let dup = add_project_server(folder, "docs", "other cmd").unwrap_err();
        assert!(dup.contains("already exists"), "dup error: {dup}");

        add_project_server(folder, "two", "node server.js").unwrap();
        let list = list_servers_in(folder, TempDir::new("empty-home").path()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "docs");
        assert_eq!(list[1].name, "two");

        assert!(remove_project_server(folder, "docs").unwrap());
        assert!(!remove_project_server(folder, "docs").unwrap());
        let list = list_servers_in(folder, TempDir::new("empty-home").path()).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "two");
        assert!(remove_project_server(folder, "two").unwrap());
        let list = list_servers_in(folder, TempDir::new("empty-home").path()).unwrap();
        assert!(list.is_empty());
    }

    #[test]
    fn add_preserves_existing_servers_and_top_level_keys() {
        let project = TempDir::new("preserve");
        write(
            &project.path().join(".agents/mcp.json"),
            r#"{"mcpServers":{"old":{"command":"old-cmd"}},"extra":{"keep":true}}"#,
        );
        let folder = project.path().to_str().unwrap();
        add_project_server(folder, "new-one", "fresh-cmd --x").unwrap();
        let doc: Value = serde_json::from_str(
            &fs::read_to_string(project.path().join(".agents/mcp.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(doc["mcpServers"]["old"]["command"], "old-cmd");
        assert_eq!(doc["mcpServers"]["new-one"]["command"], "fresh-cmd");
        assert_eq!(doc["extra"]["keep"], true);
    }

    #[test]
    fn invalid_names_commands_and_folders_are_refused() {
        let project = TempDir::new("invalid");
        let folder = project.path().to_str().unwrap();
        for bad in [
            "",
            "   ",
            "has space",
            "a/b",
            "a\\b",
            "a\nb",
            "semi;colon",
            &"x".repeat(49),
        ] {
            assert!(
                validate_name(bad).is_err(),
                "name should be refused: {bad:?}"
            );
        }
        for good in ["a", "My-Server_1.2", &"x".repeat(48)] {
            assert!(validate_name(good).is_ok(), "name should pass: {good:?}");
        }
        for bad in [
            "",
            "   ",
            "a\nb",
            "a\tb",
            "a\u{1b}b",
            &format!("x {}", "y".repeat(500)),
        ] {
            assert!(validate_command(bad).is_err(), "command should be refused");
        }
        assert_eq!(
            validate_command("  npx   -y  pkg ").unwrap(),
            vec!["npx".to_string(), "-y".to_string(), "pkg".to_string()]
        );
        assert!(add_project_server(folder, "bad name", "cmd").is_err());
        assert!(add_project_server(folder, "ok", "   ").is_err());
        let missing = project.path().join("nope");
        assert!(
            add_project_server(missing.to_str().unwrap(), "ok", "cmd")
                .unwrap_err()
                .contains("not found")
        );
        assert!(
            list_servers_in(missing.to_str().unwrap(), TempDir::new("h").path())
                .unwrap_err()
                .contains("not found")
        );
        assert!(!project.path().join(".agents").exists());
    }

    #[test]
    fn corrupt_json_is_a_clear_error_without_values_and_is_not_overwritten() {
        let project = TempDir::new("corrupt");
        let folder = project.path().to_str().unwrap();
        let file = project.path().join(".agents/mcp.json");
        let corrupt =
            r#"{"mcpServers": {"bad": {"command": "x", "env": {"TOKEN": "top-secret-abc"}}, }"#;
        write(&file, corrupt);
        let err = list_servers_in(folder, TempDir::new("h").path()).unwrap_err();
        assert!(err.contains("not valid JSON"), "err: {err}");
        assert!(!err.contains("top-secret-abc"));
        let err = add_project_server(folder, "ok", "cmd").unwrap_err();
        assert!(err.contains("not valid JSON"), "err: {err}");
        assert!(!err.contains("top-secret-abc"));
        assert_eq!(fs::read_to_string(&file).unwrap(), corrupt);
        let err = remove_project_server(folder, "bad").unwrap_err();
        assert!(err.contains("not valid JSON"), "err: {err}");
        assert_eq!(fs::read_to_string(&file).unwrap(), corrupt);

        let bad_shape = TempDir::new("bad-shape");
        write(
            &bad_shape.path().join(".agents/mcp.json"),
            r#"["not", "an", "object"]"#,
        );
        let err = list_servers_in(bad_shape.path().to_str().unwrap(), TempDir::new("h").path())
            .unwrap_err();
        assert!(err.contains("JSON object"), "err: {err}");
        write(
            &bad_shape.path().join(".agents/mcp.json"),
            r#"{"mcpServers": []}"#,
        );
        let err = add_project_server(bad_shape.path().to_str().unwrap(), "ok", "cmd").unwrap_err();
        assert!(err.contains("JSON object"), "err: {err}");
        assert_eq!(
            fs::read_to_string(bad_shape.path().join(".agents/mcp.json")).unwrap(),
            r#"{"mcpServers": []}"#
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_config_outside_the_project_is_refused() {
        use std::os::unix::fs::symlink;
        let project = TempDir::new("symlink-proj");
        let outside = TempDir::new("symlink-outside");
        let outside_file = outside.path().join("outside.json");
        let original = r#"{"mcpServers":{"safe":{"command":"keep"}}}"#;
        write(&outside_file, original);
        fs::create_dir_all(project.path().join(".agents")).unwrap();
        symlink(&outside_file, project.path().join(".agents/mcp.json")).unwrap();
        let folder = project.path().to_str().unwrap();
        let home = TempDir::new("symlink-home");
        assert!(
            list_servers_in(folder, home.path())
                .unwrap_err()
                .contains("symlink")
        );
        assert!(
            add_project_server(folder, "evil", "touch /tmp/x")
                .unwrap_err()
                .contains("symlink")
        );
        assert!(
            remove_project_server(folder, "safe")
                .unwrap_err()
                .contains("symlink")
        );
        assert_eq!(fs::read_to_string(&outside_file).unwrap(), original);
        assert!(!outside.path().join(".agents").exists());
    }
}
