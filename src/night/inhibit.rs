#[cfg(unix)]
pub(crate) fn spawn_inhibit() -> Option<std::process::Child> {
    use std::process::{Command, Stdio};
    let pid = std::process::id();
    Command::new("systemd-inhibit")
        .args([
            "--what=idle:sleep",
            "--who=BuffDeck",
            "--why=Night mode: the brain is working",
            "sh",
            "-c",
            &format!("while kill -0 {pid} 2>/dev/null; do sleep 5; done"),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

/// PowerShell script that keeps Windows awake while `buffdeck_pid` is alive.
/// `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` is re-armed
/// every 25 s; the flag clears when the helper exits or the thread ends.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn inhibit_script(buffdeck_pid: u32) -> String {
    format!(
        "$ErrorActionPreference = 'SilentlyContinue'; \
         Add-Type -Namespace BuffDeck -Name Power -MemberDefinition '[DllImport(\"kernel32.dll\", SetLastError = true)] public static extern uint SetThreadExecutionState(uint esFlags);'; \
         while (Get-Process -Id {buffdeck_pid} -ErrorAction SilentlyContinue) {{ \
         [void][BuffDeck.Power]::SetThreadExecutionState(0x80000001); \
         Start-Sleep -Seconds 25 }}; \
         [void][BuffDeck.Power]::SetThreadExecutionState(0x80000000);"
    )
}

/// Base64 of UTF-16LE text, the encoding `powershell -EncodedCommand` expects.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn encode_utf16le_base64(text: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(windows)]
pub(crate) fn spawn_inhibit() -> Option<std::process::Child> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    // No console window may flash when night mode starts.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let encoded = encode_utf16le_base64(&inhibit_script(std::process::id()));
    for exe in ["powershell.exe", "pwsh.exe"] {
        let child = Command::new(exe)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-EncodedCommand",
                &encoded,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
        if let Ok(child) = child {
            return Some(child);
        }
    }
    None
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn spawn_inhibit() -> Option<std::process::Child> {
    None
}
