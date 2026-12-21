//! `LayoutCfg` sidebar layout record and its calm default.

use serde::{Deserialize, Serialize};

use super::tabs::PANEL_IDS;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutCfg {
    pub right_panels: Vec<String>,
    pub hidden_panels: Vec<String>,
    pub collapsed: Vec<String>,
    pub right_width: f32,
    pub right_open: bool,
    /// Bumped when the calm default layout changes, so old settings migrate once.
    pub version: u32,
}

impl Default for LayoutCfg {
    fn default() -> Self {
        Self {
            right_panels: PANEL_IDS.iter().map(|s| s.to_string()).collect(),
            hidden_panels: Vec::new(),
            // Calm default: the message box and NOW are open; the opt-in queue,
            // AGENTS and PULSE wait collapsed.
            collapsed: vec!["queue".into(), "agents".into(), "pulse".into()],
            right_width: 360.0,
            right_open: true,
            version: 3,
        }
    }
}
