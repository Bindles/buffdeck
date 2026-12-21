//! Cross-platform computer-use bridge: screenshots and synthetic input for the
//! native tool loop and `buffdeck-msg computer`.
//!
//! Nothing here runs on its own. Screenshots and input happen only when a
//! person runs `buffdeck-msg computer ...` or a tool loop with
//! `--allow-computer`. Vision-capable models can get the PNG pixels through the
//! tool loop (`toolcall::screenshot_attachment`, with `shrink_png` downscaling
//! for oversized PNGs on Windows); on the free gateway a model with no image
//! input is refused once a screenshot is attached.
//!
//! Backends:
//! - Windows: hidden PowerShell (`powershell.exe` / `pwsh.exe`) with WinForms
//!   and user32 P/Invoke.
//! - Linux (Omarchy/Hyprland and friends): `grim`/`scrot`/`gnome-screenshot`
//!   for screenshots, `ydotool` for the mouse, `wtype` for typing and keys.
//! - Tests and custom setups: `BUFFDECK_SCREENSHOT_CMD` (run with the output
//!   path as the last argument) and `BUFFDECK_INPUT_CMD` (run with the action
//!   name and its arguments).

mod caps;
mod encoding;
mod input;
mod screenshot;
mod types;
mod windows;

#[cfg(test)]
mod tests;

pub use caps::*;
pub use encoding::*;
pub use input::*;
pub use screenshot::*;
pub use types::*;
#[cfg_attr(not(windows), allow(unused_imports))]
pub use windows::*;

/// Serializes tests that touch the process-wide screenshot/input env overrides.
#[cfg(test)]
pub(crate) static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
