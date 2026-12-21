//! Load one preview target: a local HTML/text file or a loopback HTTP URL.

use super::*;

/// Load a local HTML/text file or a loopback HTTP URL. Never fails with a
/// panic: errors are returned in `PreviewPage.error`.
pub fn load_target(root: Option<&Path>, raw: &str) -> PreviewPage {
    let raw = raw.trim().to_string();
    let mut page = PreviewPage {
        target: raw.clone(),
        ..Default::default()
    };
    if raw.is_empty() {
        page.error = "Enter a local HTML file or http://127.0.0.1 URL.".into();
        return page;
    }
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || raw.starts_with("//") {
        page.kind = PreviewKind::LoopbackHttp;
        let url = match validate_url(&raw) {
            Ok(u) => u,
            Err(e) => {
                page.error = e;
                return page;
            }
        };
        page.target = url.display();
        match http_get(&url, PREVIEW_MAX_REDIRECTS) {
            Ok(resp) => {
                page.status = Some(resp.status);
                page.bytes = resp.body.len();
                if resp.status >= 400 {
                    page.error = format!(
                        "Server returned HTTP {} {}.",
                        resp.status,
                        if resp.reason.is_empty() {
                            "error"
                        } else {
                            &resp.reason
                        }
                    );
                    page.truncated = resp.truncated;
                    return page;
                }
                let body = String::from_utf8_lossy(&resp.body).into_owned();
                page.truncated = resp.truncated;
                if looks_like_html(&body, &resp.content_type) {
                    let (title, lines, cut) = render_html(&body);
                    page.title = title;
                    page.lines = lines;
                    page.truncated = page.truncated || cut;
                } else {
                    let (lines, cut) = render_plain(&body);
                    page.lines = lines;
                    page.truncated = page.truncated || cut;
                }
            }
            Err(e) => page.error = e,
        }
        return page;
    }
    if raw.contains("://") || raw.to_ascii_lowercase().starts_with("file:") {
        page.error = "Only local files and http:// loopback URLs are supported.".into();
        return page;
    }
    page.kind = PreviewKind::LocalFile;
    let Some(root) = root else {
        page.error = "Open a project folder first.".into();
        return page;
    };
    match read_local_file(root, &raw, PREVIEW_FILE_MAX_BYTES) {
        Ok((bytes, truncated)) => {
            let body = String::from_utf8_lossy(&bytes).into_owned();
            page.bytes = bytes.len();
            page.truncated = truncated;
            let html = looks_like_html_path(&raw) || looks_like_html(&body, "");
            if html {
                let (title, lines, cut) = render_html(&body);
                page.title = title;
                page.lines = lines;
                page.truncated = page.truncated || cut;
            } else {
                let (lines, cut) = render_plain(&body);
                page.lines = lines;
                page.truncated = page.truncated || cut;
            }
        }
        Err(e) => page.error = e,
    }
    page
}
