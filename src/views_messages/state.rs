/// Messages attachment state (item 28).
#[derive(Default)]
pub struct MessagesUi {
    /// Path last copied with COPY PATH (shown inside the FILES block).
    pub last_copied: Option<String>,
}
