//! Signed peer request verification for [`Control`] (`/msg`, `/msg-reply`,
//! `/msg-file` and peer trust).

use super::super::*;

impl Control {
    /// Verify a signed `/msg` or `/msg-reply` request from a paired peer.
    pub(in crate::control) fn verify_peer_request(
        &self,
        method: &str,
        path: &str,
        headers: &HashMap<String, String>,
        body: &str,
    ) -> Result<String, (u16, String)> {
        self.verify_peer_bytes(method, path, headers, body.as_bytes())
    }

    /// Trust level of a paired peer by name (`messages` when unknown).
    pub(in crate::control) fn peer_trust(&self, peer: &str) -> peers::TrustLevel {
        peers::load_peers()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(peer))
            .map(|p| p.trust)
            .unwrap_or(peers::TrustLevel::Messages)
    }

    /// Like [`Self::verify_peer_request`] for raw binary bodies (`/msg-file`).
    pub(in crate::control) fn verify_peer_bytes(
        &self,
        method: &str,
        path: &str,
        headers: &HashMap<String, String>,
        body: &[u8],
    ) -> Result<String, (u16, String)> {
        let h = |name: &str| headers.get(name).map(|s| s.trim()).unwrap_or("");
        let peer_name = h("x-buffdeck-peer");
        let ts = h("x-buffdeck-ts");
        let nonce = h("x-buffdeck-nonce");
        let sig = h("x-buffdeck-sig");
        if peer_name.is_empty() || ts.is_empty() || nonce.is_empty() || sig.is_empty() {
            return Err((
                403,
                "missing signature: paired peers must sign peer requests".into(),
            ));
        }
        let list = peers::load_peers();
        let Some(peer) = peers::find_peer(&list, peer_name) else {
            return Err((
                403,
                format!("unpaired peer: {} is not paired with this PC", peer_name),
            ));
        };
        let Some(key) = peers::peer_key(peer) else {
            return Err((
                403,
                format!("unpaired peer: {} has no valid key", peer.name),
            ));
        };
        if peer.trust == peers::TrustLevel::StatusOnly {
            return Err((
                403,
                format!(
                    "peer {} is status only: messages are not allowed",
                    peer.name
                ),
            ));
        }
        let Ok(ts_ms) = ts.parse::<i64>() else {
            return Err((403, peers::AuthError::BadSignature.as_str().into()));
        };
        let mut nonces = self.nonces.lock().unwrap_or_else(|e| e.into_inner());
        match peers::verify_request(
            &key,
            method,
            path,
            ts_ms,
            nonce,
            body,
            sig,
            now_ms(),
            &mut nonces,
        ) {
            Ok(()) => Ok(peer.name.clone()),
            Err(e) => Err((403, e.as_str().to_string())),
        }
    }
}
