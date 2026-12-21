use super::encoding::{encode_utf16le_base64, hex_encode};
use super::*;

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|s| s.to_string()).collect()
}

#[test]
fn action_parse_accepts_every_form_and_rejects_bad_input() {
    assert_eq!(
        Action::parse("click", &args(&["10", "20"])).unwrap(),
        Action::Click { x: 10, y: 20 }
    );
    assert_eq!(
        Action::parse("DoubleClick", &args(&["1", "-2"])).unwrap(),
        Action::DoubleClick { x: 1, y: -2 }
    );
    assert_eq!(
        Action::parse("move", &args(&["5", "6"])).unwrap(),
        Action::Move { x: 5, y: 6 }
    );
    assert_eq!(
        Action::parse("scroll", &args(&["5", "6", "-3"])).unwrap(),
        Action::Scroll { x: 5, y: 6, dy: -3 }
    );
    assert_eq!(
        Action::parse("type", &args(&["hello", "world"])).unwrap(),
        Action::Type {
            text: "hello world".into()
        }
    );
    assert_eq!(
        Action::parse("key", &args(&["ctrl+s"])).unwrap(),
        Action::Key {
            combo: "ctrl+s".into()
        }
    );
    assert!(Action::parse("click", &args(&["nope", "1"])).is_err());
    assert!(Action::parse("click", &args(&["1"])).is_err());
    assert!(Action::parse("type", &[]).is_err());
    assert!(Action::parse("key", &[]).is_err());
    assert!(Action::parse("fly", &[]).is_err());
}

#[test]
fn base64_and_hex_helpers() {
    assert_eq!(encode_utf16le_base64("hello"), "aABlAGwAbABvAA==");
    assert_eq!(encode_utf16le_base64(""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(hex_encode("A\n"), "410a");
}

#[test]
fn png_dimensions_reads_the_ihdr_chunk() {
    assert_eq!(png_dimensions(tiny_png_bytes()), Some((1, 1)));
    assert_eq!(png_dimensions(b"not a png at all, really"), None);
    // 640x480 header.
    let mut h = tiny_png_bytes()[..24].to_vec();
    h[16..20].copy_from_slice(&640u32.to_be_bytes());
    h[20..24].copy_from_slice(&480u32.to_be_bytes());
    assert_eq!(png_dimensions(&h), Some((640, 480)));
}

#[test]
fn sendkeys_escape_wraps_special_characters_and_newlines() {
    assert_eq!(
        sendkeys_escape("a+b^c%d~e(f)g{h}[i]"),
        "a{+}b{^}c{%}d{~}e{(}f{)}g{{}h{}}{[}i{]}"
    );
    assert_eq!(
        sendkeys_escape("line1\nline2\t!"),
        "line1{ENTER}line2{TAB}!"
    );
    assert_eq!(sendkeys_escape("cr\r\nlf"), "cr{ENTER}lf");
}

#[test]
fn windows_vk_and_combos_map_names() {
    assert_eq!(windows_vk("ctrl"), Some(0x11));
    assert_eq!(windows_vk("S"), Some(0x53));
    assert_eq!(windows_vk("5"), Some(0x35));
    assert_eq!(windows_vk("enter"), Some(0x0D));
    assert_eq!(windows_vk("f12"), Some(0x7B));
    assert_eq!(windows_vk("f13"), None);
    assert_eq!(
        windows_combo_vks("ctrl+shift+s").unwrap(),
        vec![0x11, 0x10, 0x53]
    );
    assert_eq!(windows_combo_vks("enter").unwrap(), vec![0x0D]);
    assert!(windows_combo_vks("ctrl+wat").is_err());
    assert!(windows_combo_vks("").is_err());
}

#[test]
fn windows_input_script_uses_coordinates_and_env_text_only() {
    let click = windows_input_script(&Action::Click { x: 12, y: 34 }).unwrap();
    assert!(click.contains("SetCursorPos(12, 34)"));
    assert!(click.contains("mouse_event(2,0,0,0"));
    assert!(click.contains("mouse_event(4,0,0,0"));
    assert!(!click.contains("BD_TEXT_HEX"));

    let dbl = windows_input_script(&Action::DoubleClick { x: 1, y: 2 }).unwrap();
    assert_eq!(dbl.matches("mouse_event(4,0,0,0").count(), 2);

    let scroll = windows_input_script(&Action::Scroll { x: 3, y: 4, dy: -2 }).unwrap();
    assert!(scroll.contains("mouse_event(0x800,0,0,-240"));

    let key = windows_input_script(&Action::Key {
        combo: "ctrl+s".into(),
    })
    .unwrap();
    assert!(key.contains("keybd_event(17,0,0"));
    assert!(key.contains("keybd_event(83,0,0"));
    assert!(key.contains("keybd_event(17,0,2"));
    assert!(
        windows_input_script(&Action::Key {
            combo: "ctrl+nope".into()
        })
        .is_err()
    );

    let typed = windows_input_script(&Action::Type {
        text: "a+b!".into(),
    })
    .unwrap();
    assert!(typed.contains("BD_TEXT_HEX"));
    assert!(typed.contains("SendKeys"));
    // The text itself is never placed in the script.
    assert!(!typed.contains("a+b!"));
}

#[test]
fn windows_screenshot_script_uses_env_path() {
    assert!(WINDOWS_SCREENSHOT_SCRIPT.contains("$env:BD_SHOT_PATH"));
    assert!(WINDOWS_SCREENSHOT_SCRIPT.contains("CopyFromScreen"));
}

#[test]
fn windows_shrink_script_uses_env_and_resizes() {
    assert!(WINDOWS_SHRINK_SCRIPT.contains("$env:BD_SRC"));
    assert!(WINDOWS_SHRINK_SCRIPT.contains("$env:BD_OUT"));
    assert!(WINDOWS_SHRINK_SCRIPT.contains("$env:BD_SCALE"));
    assert!(WINDOWS_SHRINK_SCRIPT.contains("InvariantCulture"));
    assert!(WINDOWS_SHRINK_SCRIPT.contains("HighQualityBicubic"));
    assert!(WINDOWS_SHRINK_SCRIPT.contains("DrawImage"));
}

#[cfg(windows)]
#[test]
fn windows_shrink_png_resizes_a_synthetic_image() {
    let dir = std::env::temp_dir().join(format!("bd-shrink-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("big.png");
    let dst = dir.join("small.png");
    let make = r#"Add-Type -AssemblyName System.Drawing
$bmp=New-Object System.Drawing.Bitmap 64,32
$g=[System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::CornflowerBlue)
$bmp.Save($env:BD_OUT,[System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose()
$bmp.Dispose()
"#;
    let out = run_hidden_ps(make, &[("BD_OUT", src.to_string_lossy().into_owned())]).unwrap();
    assert!(
        out.status.success(),
        "make png failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        png_dimensions(&std::fs::read(&src).unwrap()),
        Some((64, 32))
    );

    shrink_png(&src, &dst, 0.5).unwrap();
    let bytes = std::fs::read(&dst).unwrap();
    assert_eq!(png_dimensions(&bytes), Some((32, 16)));

    assert!(shrink_png(&src, &dst, 1.0).is_err());
    assert!(shrink_png(&src, &dst, 0.0).is_err());
    assert!(shrink_png(&dir.join("missing.png"), &dst, 0.5).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn linux_input_plan_uses_ydotool_and_wtype() {
    let click = linux_input_plan(&Action::Click { x: 7, y: 8 }, true, false).unwrap();
    assert_eq!(click[0].0, "ydotool");
    assert_eq!(click[0].1, vec!["mousemove", "-a", "7", "8"]);
    assert_eq!(click[1].1, vec!["click", "0xC0"]);

    let typed = linux_input_plan(
        &Action::Type {
            text: "hi there".into(),
        },
        false,
        true,
    )
    .unwrap();
    assert_eq!(
        typed[0],
        ("wtype".to_string(), vec!["hi there".to_string()])
    );

    let keys = linux_input_plan(
        &Action::Key {
            combo: "ctrl+shift+s".into(),
        },
        false,
        true,
    )
    .unwrap();
    assert_eq!(
        keys[0].1,
        vec![
            "-M", "ctrl", "-M", "shift", "-k", "s", "-m", "shift", "-m", "ctrl"
        ]
    );

    assert!(linux_input_plan(&Action::Move { x: 1, y: 1 }, false, false).is_err());
    assert!(
        linux_input_plan(
            &Action::Key {
                combo: "ctrl+c".into()
            },
            true,
            false
        )
        .is_err()
    );
    assert!(linux_input_plan(&Action::Scroll { x: 0, y: 0, dy: 1 }, true, true).is_err());
}

#[test]
fn fake_screenshot_command_is_used_and_png_is_validated() {
    let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("bd-computer-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Fake command: a PowerShell/cmd script that copies a tiny PNG to argv[1].
    #[cfg(windows)]
    {
        let png = dir.join("tiny.png");
        std::fs::write(&png, tiny_png_bytes()).unwrap();
        let fake = dir.join("fake-shot.cmd");
        std::fs::write(
            &fake,
            format!(
                "@echo off\r\ncopy /Y \"{}\" \"%~1\" >nul\r\n",
                png.display()
            ),
        )
        .unwrap();
        let fake_in = dir.join("fake-input.cmd");
        std::fs::write(&fake_in, "@echo off\r\nexit /b 0\r\n").unwrap();
        let prev_shot = std::env::var_os("BUFFDECK_SCREENSHOT_CMD");
        let prev_in = std::env::var_os("BUFFDECK_INPUT_CMD");
        unsafe {
            std::env::set_var("BUFFDECK_SCREENSHOT_CMD", &fake);
            std::env::set_var("BUFFDECK_INPUT_CMD", &fake_in);
        }
        let caps = caps();
        assert!(caps.screenshot && caps.input);
        assert!(caps.backend.contains("custom command"));
        let shot = screenshot(&dir.join("shots")).unwrap();
        assert_eq!((shot.width, shot.height), (1, 1));
        assert!(shot.bytes >= 60);
        assert!(shot.path.is_file());

        // Fake input command accepts the words and exits 0.
        let done = perform(&Action::Click { x: 2, y: 3 }).unwrap();
        assert!(done.contains("click 2,3"));
        match prev_shot {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_SCREENSHOT_CMD", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_SCREENSHOT_CMD") },
        }
        match prev_in {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_INPUT_CMD", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_INPUT_CMD") },
        }
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::PermissionsExt;
        let png = dir.join("tiny.png");
        std::fs::write(&png, tiny_png_bytes()).unwrap();
        let fake = dir.join("fake-shot.sh");
        std::fs::write(&fake, format!("#!/bin/sh\ncp '{}' \"$1\"\n", png.display())).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let fake_in = dir.join("fake-input.sh");
        std::fs::write(&fake_in, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake_in, std::fs::Permissions::from_mode(0o755)).unwrap();
        let prev_shot = std::env::var_os("BUFFDECK_SCREENSHOT_CMD");
        let prev_in = std::env::var_os("BUFFDECK_INPUT_CMD");
        unsafe {
            std::env::set_var("BUFFDECK_SCREENSHOT_CMD", &fake);
            std::env::set_var("BUFFDECK_INPUT_CMD", &fake_in);
        }
        let caps = caps();
        assert!(caps.screenshot && caps.input);
        let shot = screenshot(&dir.join("shots")).unwrap();
        assert_eq!((shot.width, shot.height), (1, 1));
        let done = perform(&Action::Move { x: 4, y: 5 }).unwrap();
        assert!(done.contains("move 4,5"));
        match prev_shot {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_SCREENSHOT_CMD", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_SCREENSHOT_CMD") },
        }
        match prev_in {
            Some(v) => unsafe { std::env::set_var("BUFFDECK_INPUT_CMD", v) },
            None => unsafe { std::env::remove_var("BUFFDECK_INPUT_CMD") },
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
