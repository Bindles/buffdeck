use super::*;
use std::fs;
use std::path::PathBuf;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "bd_peers_test_{}_{}_{}",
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

#[test]
fn sha256_known_vectors() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    // 56-byte message: padding needs a second block.
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn hmac_sha256_rfc4231_vector() {
    assert_eq!(
        hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"),
        "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
    );
    // Key longer than the 64-byte block is hashed first (RFC 4231 case 6).
    let key = [0xaa; 131];
    assert_eq!(
        hmac_sha256_hex(
            &key,
            b"Test Using Larger Than Block-Size Key - Hash Key First"
        ),
        "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
    );
}

#[test]
fn constant_time_eq_works() {
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"ab"));
}

#[test]
fn sign_and_verify_valid_request() {
    let key = [7u8; 32];
    let now = 1_700_000_000_000i64;
    let sig = sign(&key, "POST", "/msg", now, "n1", b"{\"text\":\"hi\"}");
    let mut nonces = NonceCache::new();
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n1",
            b"{\"text\":\"hi\"}",
            &sig,
            now + 1000,
            &mut nonces
        ),
        Ok(())
    );
    // Method case does not matter.
    let sig_lower = sign(&key, "post", "/msg", now, "n2", b"x");
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n2",
            b"x",
            &sig_lower,
            now,
            &mut nonces
        ),
        Ok(())
    );
}

#[test]
fn verify_rejects_bad_requests() {
    let key = [7u8; 32];
    let other = [8u8; 32];
    let now = 1_700_000_000_000i64;
    let sig = sign(&key, "POST", "/msg", now, "n1", b"body");
    let mut nonces = NonceCache::new();

    // Missing signature.
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n1",
            b"body",
            "  ",
            now,
            &mut nonces
        ),
        Err(AuthError::MissingSignature)
    );
    // Stale timestamp (more than 60 s off, both directions).
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n1",
            b"body",
            &sig,
            now + MAX_CLOCK_SKEW_MS + 1,
            &mut nonces
        ),
        Err(AuthError::StaleTimestamp)
    );
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n1",
            b"body",
            &sig,
            now - MAX_CLOCK_SKEW_MS - 1,
            &mut nonces
        ),
        Err(AuthError::StaleTimestamp)
    );
    // Changed body.
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n1",
            b"other",
            &sig,
            now,
            &mut nonces
        ),
        Err(AuthError::BadSignature)
    );
    // Changed path.
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg-reply",
            now,
            "n1",
            b"body",
            &sig,
            now,
            &mut nonces
        ),
        Err(AuthError::BadSignature)
    );
    // Wrong key.
    assert_eq!(
        verify_request(
            &other,
            "POST",
            "/msg",
            now,
            "n1",
            b"body",
            &sig,
            now,
            &mut nonces
        ),
        Err(AuthError::BadSignature)
    );
    // None of the failed checks consumed the nonce: the valid request passes.
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n1",
            b"body",
            &sig,
            now,
            &mut nonces
        ),
        Ok(())
    );
    // Replay of the same nonce fails.
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n1",
            b"body",
            &sig,
            now,
            &mut nonces
        ),
        Err(AuthError::ReusedNonce)
    );
}

#[test]
fn nonce_expires_after_two_minutes() {
    let key = [3u8; 32];
    let now = 1_700_000_000_000i64;
    let sig = sign(&key, "POST", "/msg", now, "n1", b"b");
    let mut nonces = NonceCache::new();
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n1",
            b"b",
            &sig,
            now,
            &mut nonces
        ),
        Ok(())
    );
    // Inside the 2-minute window (and inside the 60 s clock skew) a replay fails.
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            now,
            "n1",
            b"b",
            &sig,
            now + 30_000,
            &mut nonces
        ),
        Err(AuthError::ReusedNonce)
    );
    // After the window the same nonce is accepted again with a fresh signature.
    let later = now + NONCE_TTL_MS;
    let sig2 = sign(&key, "POST", "/msg", later, "n1", b"b");
    assert_eq!(
        verify_request(
            &key,
            "POST",
            "/msg",
            later,
            "n1",
            b"b",
            &sig2,
            later,
            &mut nonces
        ),
        Ok(())
    );
    assert_eq!(nonces.len(), 1);
    // check_and_insert prunes expired entries.
    let mut c = NonceCache::new();
    assert!(c.check_and_insert("a", now));
    assert!(!c.check_and_insert("a", now + NONCE_TTL_MS - 1));
    assert!(c.check_and_insert("a", now + NONCE_TTL_MS));
}

#[test]
fn pairing_code_verify_and_expiry() {
    let now = 1_700_000_000_000i64;
    let p = new_pairing(now);
    assert_eq!(p.code.len(), 6);
    assert!(p.code.chars().all(|c| c.is_ascii_digit()));
    assert_eq!(p.expires_at, now + PAIRING_TTL_MS);
    assert!(verify_code(&p, &p.code, now));
    assert!(verify_code(&p, &format!(" {} ", p.code), now));
    assert!(!verify_code(&p, "000000", now) || p.code == "000000");
    let wrong = if p.code == "000000" {
        "000001"
    } else {
        "000000"
    };
    assert!(!verify_code(&p, wrong, now));
    assert!(!verify_code(&p, &p.code, p.expires_at + 1));
    // Two offers are different with overwhelming probability.
    let q = new_pairing(now);
    assert_ne!(p.secret, q.secret);
    // Both sides derive the same key from the secret and code.
    let k1 = derive_key(&p.secret, &p.code);
    let k2 = derive_key(&p.secret, &p.code);
    assert_eq!(k1, k2);
    assert_ne!(k1, derive_key(&p.secret, wrong));
}

#[test]
fn key_hex_roundtrip_and_legacy_key() {
    let key = [0xabu8; 32];
    let hex = key_to_hex(&key);
    assert_eq!(hex.len(), 64);
    assert_eq!(key_from_hex(&hex), Some(key));
    assert_eq!(key_from_hex("zz"), None);
    assert_eq!(key_from_hex("abcd"), None);
    assert_eq!(legacy_key("secret"), sha256(b"secret"));
    assert_eq!(legacy_key("secret"), legacy_key("secret"));
    assert_ne!(legacy_key("a"), legacy_key("b"));
}

#[test]
fn peers_save_load_roundtrip_with_mode_0600() {
    let dir = temp_dir("store");
    let path = dir.join("peers.json");
    let peers = vec![
        Peer {
            name: "PC-B".into(),
            key_hex: key_to_hex(&[1u8; 32]),
            trust: TrustLevel::Messages,
            paired_at: 1000,
            ..Default::default()
        },
        Peer {
            name: "PC-C".into(),
            key_hex: key_to_hex(&[2u8; 32]),
            trust: TrustLevel::Control,
            paired_at: 2000,
            ..Default::default()
        },
    ];
    save_peers_to(&path, &peers).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "peers.json must be private");
    }
    let loaded = load_peers_from(&path);
    assert_eq!(loaded, peers);
    // No temp files left behind.
    let names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["peers.json".to_string()]);
    // Missing and corrupt files load as an empty list.
    assert!(load_peers_from(&dir.join("missing.json")).is_empty());
    fs::write(&path, "not json").unwrap();
    assert!(load_peers_from(&path).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn agent_trust_allows_chat_and_messages_does_not() {
    assert!(!TrustLevel::StatusOnly.allows_chat());
    assert!(!TrustLevel::Messages.allows_chat());
    assert!(TrustLevel::Agent.allows_chat());
    assert!(TrustLevel::Control.allows_chat());
    assert_eq!(TrustLevel::Agent.as_str(), "agent");
    // Old and new trust strings round-trip through JSON.
    assert_eq!(
        serde_json::to_string(&TrustLevel::Agent).unwrap(),
        "\"agent\""
    );
    assert_eq!(
        serde_json::from_str::<TrustLevel>("\"messages\"").unwrap(),
        TrustLevel::Messages
    );
    assert_eq!(
        serde_json::from_str::<TrustLevel>("\"agent\"").unwrap(),
        TrustLevel::Agent
    );
}

#[test]
fn peer_lookup_upsert_and_remove() {
    let mut peers = vec![Peer {
        name: "PC-B".into(),
        key_hex: key_to_hex(&[1u8; 32]),
        trust: TrustLevel::StatusOnly,
        paired_at: 1,
        ..Default::default()
    }];
    assert!(find_peer(&peers, "pc-b").is_some());
    assert!(find_peer(&peers, "PC-C").is_none());
    assert_eq!(peer_key(&peers[0]), Some([1u8; 32]));
    upsert_peer(
        &mut peers,
        Peer {
            name: "pc-b".into(),
            key_hex: key_to_hex(&[9u8; 32]),
            trust: TrustLevel::Control,
            paired_at: 2,
            ..Default::default()
        },
    );
    assert_eq!(peers.len(), 1);
    assert_eq!(peers[0].key_hex, key_to_hex(&[9u8; 32]));
    assert_eq!(peers[0].trust, TrustLevel::Control);
    upsert_peer(
        &mut peers,
        Peer {
            name: "PC-C".into(),
            key_hex: "bad".into(),
            trust: TrustLevel::Messages,
            paired_at: 3,
            ..Default::default()
        },
    );
    assert_eq!(peers.len(), 2);
    assert_eq!(peer_key(&peers[1]), None);
    assert!(remove_peer(&mut peers, "PC-B"));
    assert!(!remove_peer(&mut peers, "PC-B"));
    assert_eq!(peers.len(), 1);
    assert_eq!(TrustLevel::default(), TrustLevel::Messages);
    assert_eq!(TrustLevel::StatusOnly.as_str(), "status only");
}

#[test]
fn trust_level_serde_names() {
    let p = Peer {
        name: "x".into(),
        key_hex: String::new(),
        trust: TrustLevel::StatusOnly,
        paired_at: 0,
        ..Default::default()
    };
    let json = serde_json::to_string(&p).unwrap();
    assert!(json.contains("\"trust\":\"status\""), "{}", json);
    let back: Peer = serde_json::from_str(&json).unwrap();
    assert_eq!(back.trust, TrustLevel::StatusOnly);
    // Old peer rows without trust default to messages.
    let old: Peer = serde_json::from_str(r#"{"name":"y","key_hex":"00"}"#).unwrap();
    assert_eq!(old.trust, TrustLevel::Messages);
    assert!(!old.auto);
    assert!(old.beacon_id.is_empty());
}

#[test]
fn old_peers_file_upgrades_messages_to_agent_once() {
    let dir = temp_dir("schema");
    let path = dir.join("peers.json");
    fs::create_dir_all(&dir).unwrap();
    // Version 0 file: messages peers get chat prompts back (agent).
    let old = r#"{"peers":[{"name":"PC-B","key_hex":"00","trust":"messages"},{"name":"PC-C","key_hex":"00","trust":"status"}]}"#;
    fs::write(&path, old).unwrap();
    let list = load_peers_from(&path);
    assert_eq!(list[0].trust, TrustLevel::Agent);
    assert_eq!(list[1].trust, TrustLevel::StatusOnly);
    // Saved files carry the schema, so a chosen `messages` stays passive.
    let saved = vec![Peer {
        name: "PC-D".into(),
        key_hex: "00".into(),
        trust: TrustLevel::Messages,
        ..Default::default()
    }];
    save_peers_to(&path, &saved).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.contains(&format!("\"trust_schema\": {}", TRUST_SCHEMA)),
        "{}",
        text
    );
    assert_eq!(load_peers_from(&path)[0].trust, TrustLevel::Messages);
    let _ = fs::remove_dir_all(&dir);
}
