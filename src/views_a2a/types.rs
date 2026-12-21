#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum A2aMode {
    #[default]
    Threads,
    Open,
    Notes,
}

pub struct A2aUi {
    pub mode: A2aMode,
    pub selected: Option<String>,
    pub note: Option<String>,
    pub kind: &'static str,
    pub priority: &'static str,
}

impl Default for A2aUi {
    fn default() -> Self {
        Self {
            mode: A2aMode::Threads,
            selected: None,
            note: None,
            kind: "message",
            priority: "normal",
        }
    }
}
