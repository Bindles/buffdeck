use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caps {
    pub os: String,
    pub screenshot: bool,
    pub input: bool,
    pub backend: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Click { x: i32, y: i32 },
    DoubleClick { x: i32, y: i32 },
    Move { x: i32, y: i32 },
    Type { text: String },
    Key { combo: String },
    Scroll { x: i32, y: i32, dy: i32 },
}

impl Action {
    /// `buffdeck-msg computer <name> ...`: parse an action from CLI words.
    pub fn parse(name: &str, args: &[String]) -> Result<Action, String> {
        let name = name.trim().to_ascii_lowercase();
        let num = |i: usize, what: &str| -> Result<i32, String> {
            args.get(i)
                .ok_or_else(|| format!("{name} needs {what} (usage: {name} {USAGE_BODY})"))?
                .trim()
                .parse::<i32>()
                .map_err(|_| format!("{what} must be a whole number, got '{}'", args[i]))
        };
        match name.as_str() {
            "click" => Ok(Action::Click {
                x: num(0, "X")?,
                y: num(1, "Y")?,
            }),
            "doubleclick" | "double-click" | "dblclick" => Ok(Action::DoubleClick {
                x: num(0, "X")?,
                y: num(1, "Y")?,
            }),
            "move" => Ok(Action::Move {
                x: num(0, "X")?,
                y: num(1, "Y")?,
            }),
            "scroll" => Ok(Action::Scroll {
                x: num(0, "X")?,
                y: num(1, "Y")?,
                dy: num(2, "DY")?,
            }),
            "type" | "text" => {
                let text = args.join(" ");
                if text.trim().is_empty() {
                    return Err("type needs some text (usage: type TEXT...)".into());
                }
                Ok(Action::Type { text })
            }
            "key" | "press" => {
                let combo = args.join(" ").trim().to_string();
                if combo.is_empty() {
                    return Err("key needs a combo like ctrl+s (usage: key COMBO)".into());
                }
                Ok(Action::Key { combo })
            }
            other => Err(format!(
                "unknown computer action '{other}' (use click, doubleclick, move, scroll, type, key)"
            )),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Action::Click { .. } => "click",
            Action::DoubleClick { .. } => "doubleclick",
            Action::Move { .. } => "move",
            Action::Type { .. } => "type",
            Action::Key { .. } => "key",
            Action::Scroll { .. } => "scroll",
        }
    }

    /// Arguments for `BUFFDECK_INPUT_CMD`: action name, then these words.
    pub fn cli_args(&self) -> Vec<String> {
        match self {
            Action::Click { x, y } | Action::DoubleClick { x, y } | Action::Move { x, y } => {
                vec![x.to_string(), y.to_string()]
            }
            Action::Scroll { x, y, dy } => vec![x.to_string(), y.to_string(), dy.to_string()],
            Action::Type { text } => vec![text.clone()],
            Action::Key { combo } => vec![combo.clone()],
        }
    }

    /// One-line description for logs and tool output.
    pub fn describe(&self) -> String {
        match self {
            Action::Click { x, y } => format!("click {x},{y}"),
            Action::DoubleClick { x, y } => format!("doubleclick {x},{y}"),
            Action::Move { x, y } => format!("move {x},{y}"),
            Action::Scroll { x, y, dy } => format!("scroll {x},{y} dy={dy}"),
            Action::Type { text } => format!("type {} chars", text.chars().count()),
            Action::Key { combo } => format!("key {combo}"),
        }
    }
}

const USAGE_BODY: &str =
    "X Y | doubleclick X Y | move X Y | scroll X Y DY | type TEXT... | key COMBO";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screenshot {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
}
