//! What makes the sync end to end encrypted: each document is sealed here (AES-256-GCM) before it goes up, with a key
//! only the person's computers have. The key comes from a recovery code made on the first computer and typed once on
//! each other one; the code is kept in the profile, sealed to the Windows account, and never sent. Without it and
//! every computer that has it, what's in the cloud can't be read by anyone.
use base64::{engine::general_purpose::STANDARD, Engine as _};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};

/// Crockford's base 32: no I, L, O or U to mistake.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// 130 bits, too many to guess: so the key is made from them with one hash, not a slow one.
const LEN: usize = 26;

/// A new recovery code, bare. None when Windows gives no random bytes.
pub fn new_code() -> Option<String> {
    let mut b = [0u8; LEN];
    SystemRandom::new().fill(&mut b).ok()?;
    Some(b.iter().map(|b| LETTERS[(b & 31) as usize] as char).collect())
}

/// A typed code as `new_code` made it (spaces, dashes, small letters, and O, I and L for 0 and 1), or None.
pub fn read_code(typed: &str) -> Option<String> {
    let code: String = typed.chars().filter(|c| !c.is_whitespace() && *c != '-').map(|c| match c.to_ascii_uppercase() { 'O' => '0', 'I' | 'L' => '1', c => c }).collect();
    (code.len() == LEN && code.bytes().all(|b| LETTERS.contains(&b))).then_some(code)
}

/// A code as it's shown: in fours, and a last pair.
pub fn shown(code: &str) -> String { code.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-") }

fn key(code: &str) -> Option<LessSafeKey> {
    let hash = ring::digest::digest(&ring::digest::SHA256, format!("perseus sync key 1\n{code}").as_bytes());
    Some(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, hash.as_ref()).ok()?))
}
/// What a document is bound to: moved to another account or kind, it doesn't open.
fn bound(user: &str, kind: &str) -> Aad<String> { Aad::from(format!("perseus sync 1\n{user}\n{kind}")) }

pub fn seal(code: &str, user: &str, kind: &str, doc: &Value) -> Option<String> {
    let mut nonce = [0u8; 12];
    SystemRandom::new().fill(&mut nonce).ok()?;
    let mut data = doc.to_string().into_bytes();
    key(code)?.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), bound(user, kind), &mut data).ok()?;
    Some(STANDARD.encode([&nonce[..], &data].concat()))
}
/// None when it was sealed with another code, or changed since.
pub fn open(code: &str, user: &str, kind: &str, sealed: &str) -> Option<Value> {
    let bytes = STANDARD.decode(sealed).ok()?;
    let (nonce, data) = bytes.split_at_checked(12)?;
    let mut data = data.to_vec();
    let plain = key(code)?.open_in_place(Nonce::try_assume_unique_for_key(nonce).ok()?, bound(user, kind), &mut data).ok()?;
    serde_json::from_slice(plain).ok()
}

/// Forgotten, for Start over: the next sync makes another.
pub fn forget() { let _ = std::fs::remove_file(path()); }
fn path() -> std::path::PathBuf { crate::store::profile().join("sync_code.dat") }
/// This computer's code for account `user`, and whether the person said they've saved it. Kept after signing out: it
/// may be the last copy.
pub fn load(user: &str) -> Option<(String, bool)> {
    let v: Value = serde_json::from_slice(&crate::passwords::dpapi(&std::fs::read(path()).ok()?, false)?).ok()?;
    (v["user"] == user).then_some(())?;
    Some((read_code(v["code"].as_str()?)?, v["saved"].as_bool().unwrap_or(false)))
}
/// Whether it was written: a code that couldn't be kept must not seal anything.
pub fn save(user: &str, code: &str, saved: bool) -> bool {
    let text = json!({"user": user, "code": code, "saved": saved}).to_string();
    let tmp = path().with_extension("tmp");
    crate::passwords::dpapi(text.as_bytes(), true).is_some_and(|d| std::fs::write(&tmp, d).and_then(|()| std::fs::rename(&tmp, path())).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_opens_only_with_its_code_account_and_kind() {
        let (a, b) = (new_code().unwrap(), new_code().unwrap());
        assert_ne!(a, b);
        let doc = json!([{"u": "https://a.com/", "t": "É"}]);
        let sealed = seal(&a, "me", "history", &doc).unwrap();
        assert!(!sealed.contains("a.com"));
        assert_ne!(sealed, seal(&a, "me", "history", &doc).unwrap(), "each seal has a nonce of its own");
        assert_eq!(open(&a, "me", "history", &sealed), Some(doc));
        assert_eq!(open(&b, "me", "history", &sealed), None);
        assert_eq!(open(&a, "you", "history", &sealed), None);
        assert_eq!(open(&a, "me", "bookmarks", &sealed), None);
        let mut bytes = STANDARD.decode(&sealed).unwrap();
        bytes[14] ^= 1;
        assert_eq!(open(&a, "me", "history", &STANDARD.encode(bytes)), None);
        assert_eq!(open(&a, "me", "history", "AAAA"), None);
    }

    #[test]
    fn a_code_reads_back_however_it_is_typed() {
        let code = new_code().unwrap();
        assert_eq!(read_code(&shown(&code)).as_ref(), Some(&code));
        assert_eq!(read_code(&format!(" {} ", shown(&code).to_lowercase().replace('-', " "))).as_ref(), Some(&code));
        assert_eq!(read_code("oil0 1111 1111 1111 1111 1111 11").as_deref(), Some("01101111111111111111111111"));
        assert_eq!(read_code("short"), None);
        assert_eq!(read_code(&"U".repeat(26)), None);
    }
}
