//! Compact direct-encryption JWE. Only authenticated, context-bound records
//! can determine a delivery destination.
use super::*;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as URL},
};
use ring::{
    aead::{self, Aad, LessSafeKey, Nonce, UnboundKey},
    hmac,
    rand::{SecureRandom, SystemRandom},
};
use sha2::{Digest, Sha256};
pub fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0u8; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "No secure randomness")?;
    Ok(bytes)
}
fn canonical(v: &V) -> Vec<u8> {
    let mut sorted = v.clone();
    sorted.sort_all_objects();
    serde_json::to_vec(&sorted).expect("JSON value")
}
pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|x| format!("{x:02x}")).collect()
}
pub fn principal(issuer: &str, subject: &str, client: &str) -> String {
    URL.encode(&Sha256::digest(canonical(&json!([issuer, subject, client])))[..16])
}
pub fn id(prefix: &str, v: &V) -> String {
    format!("{prefix}_{}", hex(&Sha256::digest(canonical(v))[..16]))
}
pub struct Key {
    kid: String,
    cipher: LessSafeKey,
    signing: hmac::Key,
}
impl Key {
    fn new(kid: &str, raw: &[u8]) -> Option<Self> {
        let cipher = LessSafeKey::new(UnboundKey::new(&aead::AES_256_GCM, raw).ok()?);
        let prk = ring::hkdf::Salt::new(ring::hkdf::HKDF_SHA256, &[]).extract(raw);
        let signing = hmac::Key::from(
            prk.expand(&[b"mcp-events/appwrite-signature/v1"], hmac::HMAC_SHA256)
                .ok()?,
        );
        Some(Self {
            kid: kid.into(),
            cipher,
            signing,
        })
    }
    pub fn signing_key(&self, id: &str) -> String {
        hex(hmac::sign(&self.signing, id.as_bytes()).as_ref())
    }
    pub fn seal(&self, ctx: &V, record: &V) -> Result<String, String> {
        let header=URL.encode(canonical(&json!({"alg":"dir","enc":"A256GCM","kid":self.kid,"typ":"mcp-subscription+jwe","cty":"application/json"})));
        let iv = random::<12>()?;
        let mut data = canonical(
            &json!({"profile":"mcp-subscription-envelope-v1","context":ctx,"subscription":record}),
        );
        let tag = self
            .cipher
            .seal_in_place_separate_tag(
                Nonce::assume_unique_for_key(iv),
                Aad::from(header.as_bytes()),
                &mut data,
            )
            .map_err(|_| "Cannot seal subscription")?;
        let token = format!(
            "{header}..{}.{}.{}",
            URL.encode(iv),
            URL.encode(data),
            URL.encode(tag.as_ref())
        );
        if token.len() > 2048 {
            return Err("Subscription envelope exceeds the webhook password limit.".into());
        }
        Ok(token)
    }
}
pub struct Keyring(pub Vec<Key>);
impl Keyring {
    pub fn parse(text: &str) -> Option<Self> {
        let mut ids = HashSet::new();
        let mut keys = vec![];
        for pair in text.split(',') {
            let (kid, raw) = pair.trim().split_once(':')?;
            if !ids.insert(kid)
                || kid.is_empty()
                || kid.len() > 128
                || !kid
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            {
                return None;
            }
            let raw = STANDARD
                .decode(raw)
                .or_else(|_| URL.decode(raw.trim_end_matches('=')))
                .ok()?;
            if raw.len() != 32 || raw.iter().collect::<HashSet<_>>().len() < 16 {
                return None;
            }
            keys.push(Key::new(kid, &raw)?);
        }
        (!keys.is_empty()).then_some(Self(keys))
    }
    pub fn open(&self, token: &str, ctx: &V) -> Option<V> {
        if token.len() > 2048 {
            return None;
        }
        let [header, "", iv, body, tag]: [&str; 5] =
            token.split('.').collect::<Vec<_>>().try_into().ok()?
        else {
            return None;
        };
        let protected: V = serde_json::from_slice(&URL.decode(header).ok()?).ok()?;
        let key = self.0.iter().find(|k| protected["kid"] == k.kid)?;
        if protected
            != json!({"alg":"dir","enc":"A256GCM","kid":key.kid,"typ":"mcp-subscription+jwe","cty":"application/json"})
        {
            return None;
        }
        let nonce = Nonce::try_assume_unique_for_key(&URL.decode(iv).ok()?).ok()?;
        let mut data = URL.decode(body).ok()?;
        let mac = URL.decode(tag).ok()?;
        if mac.len() != 16 {
            return None;
        }
        data.extend(mac);
        let plain = key
            .cipher
            .open_in_place(nonce, Aad::from(header.as_bytes()), &mut data)
            .ok()?;
        let mut doc: V = serde_json::from_slice(plain).ok()?;
        if doc["profile"] != "mcp-subscription-envelope-v1"
            || doc["context"] != *ctx
            || doc["subscription"]["version"] != 1
            || doc["subscription"]["id"] != ctx["resource"]
        {
            return None;
        }
        Some(doc["subscription"].take())
    }
    pub fn verify(&self, id: &str, url: &str, body: &[u8], signature: &str) -> bool {
        let Ok(tag) = STANDARD.decode(signature) else {
            return false;
        };
        let mut bytes = Vec::with_capacity(url.len() + body.len());
        bytes.extend_from_slice(url.as_bytes());
        bytes.extend_from_slice(body);
        let mut ok = false;
        for key in &self.0 {
            let mac = hmac::Key::new(
                hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
                key.signing_key(id).as_bytes(),
            );
            ok |= hmac::verify(&mac, &bytes, &tag).is_ok();
        }
        ok
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_jwe_vector() {
        let v: V =
            serde_json::from_str(include_str!("../../tests/unit/fixtures/jwe-v1.json")).unwrap();
        let keys = Keyring::parse(&format!(
            "fixture-k1:{}",
            STANDARD.encode((0..32).collect::<Vec<u8>>())
        ))
        .unwrap();
        let ctx = &v["context"];
        let record = &v["plaintext"]["subscription"];
        assert_eq!(keys.open(string(&v["token"]), ctx).as_ref(), Some(record));
        let compact = keys.0[0].seal(ctx, record).unwrap();
        assert_eq!(keys.open(&compact, ctx).as_ref(), Some(record));
        let mut wrong = ctx.clone();
        wrong["tenant"] = json!("different");
        assert!(keys.open(&compact, &wrong).is_none());
    }
}
