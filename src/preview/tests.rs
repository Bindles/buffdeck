use super::*;
use std::net::TcpListener;
use std::thread;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "bd_preview_{}_{}_{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn serve_pairs(responses: Vec<(String, String)>) -> (u16, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        for (expected_path, response) in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut req = Vec::new();
            let mut buf = [0u8; 1024];
            while req.len() < 16384 {
                match stream.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        req.extend_from_slice(&buf[..n]);
                        if req.windows(4).any(|w| w == b"\r\n\r\n") {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let text = String::from_utf8_lossy(&req);
            let first = text.lines().next().unwrap_or("");
            assert!(
                first.contains(&expected_path),
                "expected request path {}, got {}",
                expected_path,
                first
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.flush();
        }
    });
    (port, handle)
}

fn http_response(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n{}\r\n{}",
        status,
        body.len(),
        headers,
        body
    )
}

#[test]
fn url_validation_accepts_only_loopback_http() {
    let u = validate_url("http://127.0.0.1:5173/app?x=1#frag").unwrap();
    assert_eq!(u.host, "127.0.0.1");
    assert_eq!(u.port, 5173);
    assert_eq!(u.path, "/app?x=1");
    assert_eq!(u.host_header, "127.0.0.1:5173");
    assert_eq!(
        validate_url("http://localhost:8000").unwrap().host,
        "localhost"
    );
    assert_eq!(validate_url("http://[::1]:3000/x").unwrap().host, "[::1]");
    assert_eq!(validate_url("http://127.0.0.1").unwrap().port, 80);
    assert_eq!(
        validate_url("http://127.0.0.1:3000?x=1").unwrap().path,
        "/?x=1"
    );
    for bad in [
        "",
        "https://127.0.0.1:3000/",
        "http://example.com/",
        "http://127.0.0.1.evil.test:3000/",
        "http://192.168.1.5:3000/",
        "http://user@127.0.0.1:3000/",
        "http://127.0.0.1:0/",
        "http://127.0.0.1:70000/",
        "http://127.0.0.1:abc/",
        "http://127.0.0.1:3000/a b",
        "http://127.0.0.1:3000/a\\b",
        "file:///etc/passwd",
        "//127.0.0.1:3000/",
        "http://[::1/",
        "http://127.0.0.1:3000/\u{00e9}",
    ] {
        assert!(validate_url(bad).is_err(), "should reject {:?}", bad);
    }
}

#[test]
fn browser_url_validation_accepts_loopback_http_and_https() {
    let u = validate_browser_url("HTTPS://LocalHost/app?x=1#frag").unwrap();
    assert_eq!(u.scheme, "https");
    assert_eq!(u.host, "localhost");
    assert_eq!(u.port, 443);
    assert_eq!(u.path, "/app?x=1");
    assert_eq!(u.display(), "https://localhost:443/app?x=1");
    let u = validate_browser_url("http://127.0.0.1:5173/app?x=1#frag").unwrap();
    assert_eq!(u.scheme, "http");
    assert_eq!(u.display(), "http://127.0.0.1:5173/app?x=1");
    assert_eq!(
        validate_browser_url("https://[::1]/x").unwrap().display(),
        "https://[::1]:443/x"
    );
    assert_eq!(
        validate_browser_url("https://127.0.0.1:8443")
            .unwrap()
            .display(),
        "https://127.0.0.1:8443/"
    );
    assert_eq!(validate_browser_url("http://localhost").unwrap().port, 80);
    assert_eq!(
        validate_browser_url("https://localhost:3000/dashboard?tab=1")
            .unwrap()
            .display(),
        "https://localhost:3000/dashboard?tab=1"
    );
}

#[test]
fn browser_url_validation_rejects_remote_creds_schemes_and_bad_ports() {
    for bad in [
        "",
        "http://example.com/",
        "https://127.0.0.1.evil.test:3000/",
        "https://192.168.1.5:3000/",
        "http://user@127.0.0.1:3000/",
        "https://user:pass@localhost:3000/",
        "ftp://127.0.0.1:3000/",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "//127.0.0.1:3000/",
        "http://127.0.0.1:0/",
        "https://localhost:70000/",
        "http://localhost:abc/",
        "http://127.0.0.1:3000/a b",
        "http://127.0.0.1:3000/a\\b",
        "https://localhost:3000/\u{00e9}",
        "https://localhost:3000/<script>",
        "https://localhost:3000/a\"b",
        "https://localhost:3000/a`b",
        "http://[::1/",
        "index.html",
    ] {
        assert!(
            validate_browser_url(bad).is_err(),
            "should reject {:?}",
            bad
        );
    }
}

#[test]
fn in_app_preview_still_refuses_https_and_browser_handoff_rejects_non_urls() {
    let err = validate_url("https://localhost:3000/").unwrap_err();
    assert!(err.contains("OPEN IN BROWSER"), "err={}", err);
    let page = load_target(None, "https://localhost:3000/");
    assert!(!page.ok());
    assert!(page.error.contains("OPEN IN BROWSER"), "err={}", page.error);
    assert_eq!(page.status, None, "https must not be fetched in-app");
    for bad in ["", "index.html", "https://example.com/", "ftp://localhost/"] {
        let err = open_in_browser(bad).unwrap_err();
        assert!(!err.is_empty(), "should refuse {:?}", bad);
    }
}

#[test]
fn browser_open_command_builds_per_os_without_a_shell() {
    let url = "https://localhost:3000/app?x=1&y=2";
    let (p, a) = browser_open_command(url, "linux");
    assert_eq!(p, "xdg-open");
    assert_eq!(a, vec![url.to_string()]);
    let (p, a) = browser_open_command(url, "macos");
    assert_eq!(p, "open");
    assert_eq!(a, vec![url.to_string()]);
    let (p, a) = browser_open_command(url, "windows");
    assert_eq!(p, "rundll32.exe");
    assert_eq!(
        a,
        vec!["url.dll,FileProtocolHandler".to_string(), url.to_string()]
    );
    assert!(
        !p.contains("cmd"),
        "Windows handoff must not parse the URL with cmd"
    );
    let (p, a) = browser_open_command("http://127.0.0.1:5173/", "freebsd");
    assert_eq!(p, "xdg-open");
    assert_eq!(a, vec!["http://127.0.0.1:5173/".to_string()]);
}

#[test]
fn local_file_rejects_traversal_links_binary_and_caps() {
    let root = temp_dir("local");
    fs::write(
        root.join("index.html"),
        "<html><head><title>Local</title></head><body><h1>Hi</h1></body></html>",
    )
    .unwrap();
    let page = load_target(Some(&root), "index.html");
    assert!(page.ok(), "err={}", page.error);
    assert_eq!(page.kind, PreviewKind::LocalFile);
    assert_eq!(page.title, "Local");
    assert!(page.lines.iter().any(|l| l.text == "Hi"));
    for bad in [
        "",
        "../outside.html",
        "/etc/passwd",
        ".git/config",
        ".GIT/config",
        "target/new.html",
        "missing.html",
    ] {
        let p = load_target(Some(&root), bad);
        assert!(!p.ok(), "should fail {:?}", bad);
    }
    let outside = temp_dir("outside");
    fs::write(outside.join("secret.html"), "secret").unwrap();
    let abs = outside.join("secret.html");
    assert!(
        load_target(Some(&root), &abs.to_string_lossy())
            .error
            .contains("relative")
    );
    fs::write(root.join("bin.html"), [0u8, 1, 2, 3]).unwrap();
    assert!(
        load_target(Some(&root), "bin.html")
            .error
            .contains("binary")
    );
    let big = format!(
        "<html><body>{}</body></html>",
        "a".repeat(PREVIEW_FILE_MAX_BYTES + 64)
    );
    fs::write(root.join("big.html"), big).unwrap();
    let p = load_target(Some(&root), "big.html");
    assert!(p.ok());
    assert!(p.truncated);
    assert!(p.bytes <= PREVIEW_FILE_MAX_BYTES);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("index.html"), root.join("alias.html")).unwrap();
        let p = load_target(Some(&root), "alias.html");
        assert!(p.error.contains("symbolic link"), "err={}", p.error);
    }
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&outside);
}

#[test]
fn http_fetch_handles_local_page_error_redirects_and_chunked() {
    let (port, handle) = serve_pairs(vec![
        (
            "/ok".into(),
            http_response(
                "200 OK",
                "",
                "<html><head><title>Dev Page</title></head><body><h1>Hello</h1><p>World</p></body></html>",
            ),
        ),
        ("/missing".into(), http_response("404 Not Found", "", "no")),
    ]);
    let page = load_target(None, &format!("http://127.0.0.1:{}/ok", port));
    assert!(page.ok(), "err={}", page.error);
    assert_eq!(page.status, Some(200));
    assert_eq!(page.kind, PreviewKind::LoopbackHttp);
    assert_eq!(page.title, "Dev Page");
    assert!(page.lines.iter().any(|l| l.text == "Hello"));
    if let Some(first) = page.lines.first() {
        assert_eq!(first.kind, PreviewLineKind::Heading);
    }
    let missing = load_target(None, &format!("http://127.0.0.1:{}/missing", port));
    assert!(!missing.ok());
    assert_eq!(missing.status, Some(404));
    assert!(missing.error.contains("HTTP 404"));
    handle.join().unwrap();

    let (port2, handle2) = serve_pairs(vec![(
        "/go".into(),
        "HTTP/1.1 302 Found\r\nLocation: http://example.com/\r\nContent-Length: 0\r\n\r\n".into(),
    )]);
    let bad = load_target(None, &format!("http://127.0.0.1:{}/go", port2));
    assert!(!bad.ok());
    assert!(bad.error.contains("Redirect refused"), "err={}", bad.error);
    handle2.join().unwrap();

    let (port3, handle3) = serve_pairs(vec![
        (
            "/go".into(),
            "HTTP/1.1 302 Found\r\nLocation: /ok\r\nContent-Length: 0\r\n\r\n".into(),
        ),
        ("/ok".into(), http_response("200 OK", "", "<p>followed</p>")),
    ]);
    let followed = load_target(None, &format!("http://127.0.0.1:{}/go", port3));
    assert!(followed.ok(), "err={}", followed.error);
    assert!(followed.lines.iter().any(|l| l.text == "followed"));
    handle3.join().unwrap();

    let (port4, handle4) = serve_pairs(vec![(
        "/chunk".into(),
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n".into(),
    )]);
    let chunk = load_target(None, &format!("http://127.0.0.1:{}/chunk", port4));
    assert!(chunk.ok(), "err={}", chunk.error);
    assert!(chunk.lines.iter().any(|l| l.text == "hello"));
    handle4.join().unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_port = listener.local_addr().unwrap().port();
    drop(listener);
    let down = load_target(None, &format!("http://127.0.0.1:{}/", dead_port));
    assert!(!down.ok());
    assert!(
        down.error.contains("not running") || down.error.contains("refused"),
        "err={}",
        down.error
    );
}

#[test]
fn http_fetch_rejects_3xx_without_location_and_caps_total_read_time() {
    let (port, handle) = serve_pairs(vec![(
        "/noloc".into(),
        "HTTP/1.1 302 Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
    )]);
    let noloc = load_target(None, &format!("http://127.0.0.1:{}/noloc", port));
    assert!(!noloc.ok());
    assert!(
        noloc.error.contains("redirect location"),
        "err={}",
        noloc.error
    );
    handle.join().unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let trickle = std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let mut req = [0u8; 1024];
        let _ = stream.read(&mut req);
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 200\r\nConnection: close\r\n\r\n",
        );
        let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(100)));
        // Trickle longer than the fetch timeout so a stuck read can never
        // pass the elapsed-time cap by finishing the response.
        for _ in 0..30 {
            if stream.write_all(b"x").is_err() {
                break;
            }
            let _ = stream.flush();
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    });
    let started = std::time::Instant::now();
    let page = load_target(None, &format!("http://127.0.0.1:{}/trickle", addr.port()));
    let elapsed = started.elapsed();
    assert!(!page.ok(), "trickled body should time out");
    assert!(page.error.contains("did not answer"), "err={}", page.error);
    // The cap must hold with a wide margin for Windows timer granularity
    // (the server keeps trickling for 6 s, so an uncapped read cannot pass).
    assert!(
        elapsed < std::time::Duration::from_millis(PREVIEW_TIMEOUT_MS + 2500),
        "elapsed={:?}",
        elapsed
    );
    trickle.join().unwrap();
}

#[test]
fn html_render_strips_script_style_and_decodes_entities() {
    let html = r#"<html><head><title>My &amp; Page</title><style>body{color:red}</style><script>alert("xss")</script><!-- hidden --></head><body><h1>Hello &lt;world&gt;</h1><p>One &amp; two &#35;3</p><ul><li>First</li><li>Second</li></ul><a href="/next?a=1&amp;b=2">Next page</a><br><input placeholder="Email"><img alt="Logo"></body></html>"#;
    let (title, lines, _trunc) = render_html(html);
    assert_eq!(title, "My & Page");
    assert!(
        lines
            .iter()
            .any(|l| l.kind == PreviewLineKind::Heading && l.text == "Hello <world>")
    );
    assert!(lines.iter().any(|l| l.text == "One & two #3"));
    assert!(lines.iter().any(|l| l.text == "• First"));
    assert!(lines.iter().any(|l| l.text == "• Second"));
    assert!(lines.iter().any(|l| l.text.contains("Next page")
        && l.text.contains("→ /next?a=1&b=2")
        && l.kind == PreviewLineKind::Link));
    assert!(lines.iter().any(|l| l.text == "[input: Email]"));
    assert!(lines.iter().any(|l| l.text == "[image: Logo]"));
    let all = lines
        .iter()
        .map(|l| l.text.clone())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!all.contains("xss"));
    assert!(!all.contains("color:red"));
    assert!(!all.contains("hidden"));
}

#[test]
fn candidates_detect_scripts_ports_and_local_files() {
    let root = temp_dir("cand");
    fs::write(root.join("index.html"), "<html><body>hi</body></html>").unwrap();
    fs::write(
        root.join("package.json"),
        r#"{"scripts":{"dev":"vite --port 5199","start":"next dev","test":"vitest","api":"node server.js --port=8088","serve":"npx serve -p 5055"}}"#,
    )
    .unwrap();
    let list = candidates(&root);
    assert!(
        list.iter()
            .any(|c| c.target == "index.html" && c.label.contains("local file"))
    );
    assert!(
        list.iter()
            .any(|c| c.target == "http://127.0.0.1:5199/" && c.label.contains("\"dev\""))
    );
    assert!(
        list.iter()
            .any(|c| c.target == "http://127.0.0.1:3000/" && c.label.contains("\"start\"")),
        "list={:?}",
        list
    );
    assert!(list.iter().any(|c| c.target == "http://127.0.0.1:8088/"));
    assert!(list.iter().any(|c| c.target == "http://127.0.0.1:5055/"));
    assert!(!list.iter().any(|c| c.label.contains("\"test\"")));
    assert!(
        list.iter()
            .any(|c| c.target == "http://127.0.0.1:5173/" && c.label.contains("Common local port"))
    );
    assert!(list.len() <= 12);
    assert_eq!(port_in_script("vite --port 5173"), Some(5173));
    assert_eq!(port_in_script("PORT=4321 node app.js"), Some(4321));
    assert_eq!(port_in_script("serve -p=8080"), Some(8080));
    assert_eq!(port_in_script("node app.js --port=70000"), None);
    // Missing or bad package.json must not panic.
    let empty = temp_dir("empty");
    let list = candidates(&empty);
    assert!(
        list.iter()
            .all(|c| c.target.starts_with("http://127.0.0.1:"))
    );
    fs::write(empty.join("package.json"), "{bad").unwrap();
    assert!(!candidates(&empty).is_empty());
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&empty);
}
