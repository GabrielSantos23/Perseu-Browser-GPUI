//! Saved passwords (Ask Passwords, navbar/passwords.luau): Alloy has no password manager of its own, so the page's
//! script (`web::LOGIN_SCRIPT`) reports a sign-in, the shell offers to keep it, and fills it back on request. Kept in
//! `passwords.dat` in the profile, sealed with Windows' DPAPI: only this Windows account on this computer opens it.
use serde_json::{json, Value};

#[derive(Clone, PartialEq, Debug)]
pub struct Login {
    /// Where it was saved: scheme, host and port (`https://example.com`); it fills only there.
    pub origin: String,
    pub user: String,
    pub pass: String,
    /// Seconds since 1970, when it was saved or last changed.
    pub at: u64,
}

#[derive(Default)]
pub struct Vault {
    pub logins: Vec<Login>,
    /// Sites the person said never to offer for.
    pub never: Vec<String>,
}

/// A page's origin from its address, or None for one that isn't on the web.
pub fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    (!host.is_empty()).then(|| format!("{scheme}://{}", host.to_ascii_lowercase()))
}

/// The site's name for people: the origin without its scheme and www.
pub fn site(origin: &str) -> &str { origin.split_once("://").map(|(_, h)| h).unwrap_or(origin).trim_start_matches("www.") }

fn path() -> std::path::PathBuf { crate::store::profile().join("passwords.dat") }

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

impl Vault {
    pub fn load() -> Vault {
        let Some(plain) = std::fs::read(path()).ok().and_then(|b| dpapi(&b, false)) else { return Vault::default() };
        Vault::parse(&String::from_utf8_lossy(&plain))
    }

    fn parse(text: &str) -> Vault {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let s = |x: &Value, k: &str| x[k].as_str().unwrap_or_default().to_string();
        Vault {
            logins: v["logins"].as_array().into_iter().flatten().map(|l| Login { origin: s(l, "origin"), user: s(l, "user"), pass: s(l, "pass"), at: l["at"].as_u64().unwrap_or(0) }).collect(),
            never: v["never"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(str::to_string)).collect(),
        }
    }

    fn text(&self) -> String {
        json!({
            "logins": self.logins.iter().map(|l| json!({"origin": l.origin, "user": l.user, "pass": l.pass, "at": l.at})).collect::<Vec<_>>(),
            "never": self.never,
        }).to_string()
    }

    /// Written whole, through a temporary file, so a crash mid-write never loses what was there.
    pub fn save(&self) {
        let Some(sealed) = dpapi(self.text().as_bytes(), true) else { return };
        let tmp = path().with_extension("dat.tmp");
        if std::fs::write(&tmp, sealed).is_ok() {
            let _ = std::fs::rename(&tmp, path());
        }
    }

    pub fn for_origin(&self, origin: &str) -> Vec<(usize, &Login)> { self.logins.iter().enumerate().filter(|(_, l)| l.origin == origin).collect() }

    /// What a sign-in on `origin` is to the vault: nothing new (None), a new account, or a new password for one.
    pub fn offer(&self, origin: &str, user: &str, pass: &str) -> Option<bool> {
        if pass.is_empty() || self.never.iter().any(|n| n == origin) {
            return None;
        }
        match self.logins.iter().find(|l| l.origin == origin && l.user == user) {
            Some(l) if l.pass == pass => None,
            Some(_) => Some(true),
            None => Some(false),
        }
    }

    /// Keeps the sign-in, replacing the account's old password.
    /// One kept before its account was typed (a password just made, on a sign-up form) takes the account now.
    pub fn keep(&mut self, origin: &str, user: &str, pass: &str) {
        if let Some(l) = self.logins.iter_mut().find(|l| l.origin == origin && l.user.is_empty() && l.pass == pass) { l.user = user.into() }
        match self.logins.iter_mut().find(|l| l.origin == origin && l.user == user) {
            Some(l) => (l.pass, l.at) = (pass.to_string(), now()),
            None => self.logins.push(Login { origin: origin.into(), user: user.into(), pass: pass.into(), at: now() }),
        }
        self.save();
    }
}

/// What an import did: accounts added, and those left out as the one here has another password.
#[derive(Default, PartialEq, Debug)]
pub struct Imported {
    pub added: usize,
    pub kept: usize,
}

impl Vault {
    /// Takes in a passwords file as browsers and password managers export them: CSV, its columns known by their names.
    /// An account already here keeps its password. Err when it has no such columns.
    pub fn import(&mut self, text: &str) -> Result<Imported, String> {
        let mut rows = csv(text.trim_start_matches('\u{feff}')).into_iter();
        let head: Vec<String> = rows.next().unwrap_or_default().iter().map(|h| h.trim().to_lowercase()).collect();
        let col = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
        let (Some(url), Some(pass)) = (col(&["url", "login_uri", "website", "web site", "hostname", "origin"]), col(&["password", "login_password"])) else {
            return Err("This file has no passwords Perseus can read".into());
        };
        let user = col(&["username", "login_username", "login", "user name", "user", "email"]);
        let mut done = Imported::default();
        for row in rows {
            let at = |i: usize| row.get(i).map(|s| s.trim()).unwrap_or_default();
            // Bitwarden puts an entry's addresses in one field, between commas.
            let address = at(url).split(',').next().unwrap_or_default().trim();
            let address = if address.contains("://") { address.to_string() } else { format!("https://{address}") };
            let (Some(origin), user, pass) = (origin(&address), user.map(at).unwrap_or_default(), row.get(pass).map(String::as_str).unwrap_or_default()) else { continue };
            if pass.is_empty() { continue }
            match self.logins.iter().find(|l| l.origin == origin && l.user == user) {
                Some(l) => done.kept += (l.pass != pass) as usize,
                None => {
                    self.logins.push(Login { origin, user: user.into(), pass: pass.into(), at: now() });
                    done.added += 1;
                }
            }
        }
        if done.added > 0 { self.save() }
        Ok(done)
    }
}

/// The saved passwords as Chrome exports them, which other browsers and password managers take.
pub fn export(logins: &[Login]) -> String {
    let field = |s: &str| if s.contains(['"', ',', '\n', '\r']) || s.trim() != s { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let rows = logins.iter().map(|l| format!("{},{},{},{}\r\n", field(site(&l.origin)), field(&format!("{}/", l.origin)), field(&l.user), field(&l.pass)));
    std::iter::once("name,url,username,password\r\n".to_string()).chain(rows).collect()
}

/// CSV's rows: fields between commas, those in quotes holding commas, line breaks and doubled quotes.
fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut field, mut quoted) = (vec![], vec![], String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => { chars.next(); field.push('"') }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            ',' if !quoted => row.push(std::mem::take(&mut field)),
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            '\n' if !quoted => { row.push(std::mem::take(&mut field)); rows.push(std::mem::take(&mut row)) }
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() { row.push(field); rows.push(row) }
    rows
}

/// A strong password: three groups of six letters and digits, none that look alike, with the hyphens, capital and digit
/// that sites ask for (about 100 bits).
pub fn generate() -> Option<String> {
    use ring::rand::SecureRandom as _;
    const FROM: &[u8] = b"abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let random = ring::rand::SystemRandom::new();
    loop {
        let mut bytes = [0u8; 64];
        random.fill(&mut bytes).ok()?;
        // Bytes past the last whole run of `FROM` are left out, so each character is as likely.
        let made: Vec<char> = bytes.iter().filter(|b| (**b as usize) < 256 / FROM.len() * FROM.len()).take(18).map(|b| FROM[*b as usize % FROM.len()] as char).collect();
        let has = |f: fn(&char) -> bool| made.iter().any(f);
        if made.len() == 18 && has(char::is_ascii_lowercase) && has(char::is_ascii_uppercase) && has(char::is_ascii_digit) {
            return Some(made.chunks(6).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-"));
        }
    }
}

/// The password managers Settings offers (Ask's `K.MANAGERS`): id, name, where it lives, and the words its extension's
/// name holds, to find it among the installed ones.
pub const MANAGERS: &[(&str, &str, &str, &str)] = &[
    ("builtin", "Perseus Passwords", "Built in · on this device", ""),
    ("bitwarden", "Bitwarden", "bitwarden.com", "bitwarden"),
    ("1password", "1Password", "1password.com", "1password"),
    ("proton-pass", "Proton Pass", "proton.me/pass", "proton pass"),
    ("dashlane", "Dashlane", "dashlane.com", "dashlane"),
    ("icloud", "Apple Passwords", "iCloud Keychain", "icloud"),
    ("lastpass", "LastPass", "lastpass.com", "lastpass"),
    ("nordpass", "NordPass", "nordpass.com", "nordpass"),
    ("keeper", "Keeper", "keepersecurity.com", "keeper"),
    ("roboform", "RoboForm", "roboform.com", "roboform"),
    ("enpass", "Enpass", "enpass.io", "enpass"),
    ("none", "None", "Don't fill from a password manager", ""),
];

/// Which managers' extensions are on, by id, in the order they're installed.
pub fn detected(exts: &[crate::ext::Info]) -> Vec<&'static str> {
    MANAGERS.iter().filter(|m| exts.iter().any(|e| e.enabled && manager_of(&e.name) == Some(m.0))).map(|m| m.0).collect()
}

/// The manager an extension is, by its name.
pub fn manager_of(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase();
    MANAGERS.iter().find(|m| !m.3.is_empty() && name.contains(m.3)).map(|m| m.0)
}

/// Each manager's extension in the Chrome Web Store, for Settings to add the one picked.
pub fn store_id(id: &str) -> Option<&'static str> {
    Some(match id {
        "bitwarden" => "nngceckbapebfimnlniiiahkandclblb",
        "1password" => "aeblfdkhhhdcdjpifhhbdiojplfjncoa",
        "proton-pass" => "ghmbeldphafepmbegfdlkpapadhbakde",
        "dashlane" => "fdjamakpfbbddfjaooikfcpapjohcfmg",
        "icloud" => "pejdijmoenmkgeppbflobdenhhabjlaj",
        "lastpass" => "hdokiejnpimakedhajhdlcegeplioahd",
        "nordpass" => "eiaeiblijfjekdanodkjadfinkhbfgcd",
        "keeper" => "bfogiafebfohielmmehodmfbbebbbpei",
        "roboform" => "pnlccmojcmeohlpggmfnbbiapkmbliob",
        "enpass" => "kmcfomidfpdkfieipokbalgegidffkal",
        _ => return None,
    })
}

/// A password too easy to guess: short, one kind of character, or one of the commonest.
pub fn weak(pass: &str) -> bool {
    const COMMON: &[&str] = &["password", "123456", "12345678", "123456789", "qwerty", "senha", "senha123", "abc123", "111111", "iloveyou", "admin", "letmein", "welcome", "000000", "password1"];
    let kinds = [pass.chars().any(|c| c.is_ascii_lowercase()), pass.chars().any(|c| c.is_ascii_uppercase()), pass.chars().any(|c| c.is_ascii_digit()), pass.chars().any(|c| !c.is_ascii_alphanumeric())];
    pass.chars().count() < 8 || COMMON.contains(&pass.to_lowercase().as_str()) || (kinds.iter().filter(|k| **k).count() < 2 && pass.chars().count() < 12)
}

/// The saved passwords, by place, that another saved account also uses.
pub fn reused(logins: &[Login]) -> Vec<usize> {
    let mut uses = std::collections::HashMap::new();
    for l in logins { *uses.entry(&l.pass).or_insert(0) += 1 }
    (0..logins.len()).filter(|&i| uses[&logins[i].pass] > 1).collect()
}

/// A password's SHA-1, in capital hex, as Have I Been Pwned keys them.
pub fn sha1(pass: &str) -> String {
    ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, pass.as_bytes()).as_ref().iter().map(|b| format!("{b:02X}")).collect()
}

/// Whether a password is in a known breach, asked of Have I Been Pwned by the first five characters of its hash only
/// (k-anonymity: the password, and its whole hash, never leave this computer). None when it couldn't ask.
pub fn pwned(pass: &str) -> Option<bool> {
    let hash = sha1(pass);
    let (prefix, suffix) = hash.split_at(5);
    let body = ureq::get(&format!("https://api.pwnedpasswords.com/range/{prefix}")).set("Add-Padding", "true").timeout(std::time::Duration::from_secs(10)).call().ok()?.into_string().ok()?;
    Some(body.lines().any(|l| l.split_once(':').is_some_and(|(s, n)| s.eq_ignore_ascii_case(suffix) && n.trim() != "0")))
}

/// The password check's last run: when, whether it's running, and the hashes of the breached passwords found.
#[derive(Default, Clone)]
pub struct Check {
    pub at: u64,
    pub running: bool,
    pub failed: bool,
    pub breached: Vec<String>,
}

/// Asks Windows Hello (a face, a finger or the PIN) before a saved password is used. Yes when this computer has no
/// Windows Hello set up: there's nothing to ask with.
pub fn verify(hwnd: isize, message: &str) -> bool {
    use windows::Security::Credentials::UI::{UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability};
    use windows::Win32::System::WinRT::{IUserConsentVerifierInterop, RoInitialize, RO_INIT_MULTITHREADED};
    let run = || -> windows::core::Result<bool> {
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        if UserConsentVerifier::CheckAvailabilityAsync()?.join()? != UserConsentVerifierAvailability::Available {
            return Ok(true);
        }
        let interop = windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        let op: windows_future::IAsyncOperation<UserConsentVerificationResult> =
            unsafe { interop.RequestVerificationForWindowAsync(windows::Win32::Foundation::HWND(hwnd as _), &windows::core::HSTRING::from(message))? };
        Ok(op.join()? == UserConsentVerificationResult::Verified)
    };
    run().unwrap_or(false)
}

/// Seals (`protect`) or opens bytes with the user's DPAPI key.
pub(crate) fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let done = if protect {
            CryptProtectData(&input, windows::core::w!("Perseus passwords"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        if done.is_err() || out.pbData.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData.cast())));
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passwords_file_comes_in_and_goes_out() {
        // `added` stays 0 for what's already here, so nothing is written to the profile.
        let l = |o: &str, u: &str, p: &str| Login { origin: o.into(), user: u.into(), pass: p.into(), at: 0 };
        let all = vec![l("https://a.com", "me", "x,\"y\"\n z "), l("http://b.org:8080", "", "=1+1")];
        let mut v = Vault { logins: all.clone(), never: vec![] };
        assert_eq!(v.import(&export(&all)), Ok(Imported::default()), "what goes out comes back the same");
        assert_eq!(v.import("folder,favorite,type,name,login_uri,login_username,login_password\n,,login,A,\"a.com,b.com\",me,other\n"), Ok(Imported { added: 0, kept: 1 }), "Bitwarden's");
        assert_eq!(v.import("\u{feff}\"url\",\"username\",\"password\"\r\n\"android://x@app/\",\"u\",\"p\"\r\n\"https://a.com\",\"u\",\"\"\r\n"), Ok(Imported::default()), "apps and empty ones are left out");
        assert!(v.import("a,b\n1,2").is_err());
        assert_eq!(v.logins, all);
    }

    #[test]
    fn a_made_password_is_strong_and_its_own() {
        let (a, b) = (generate().unwrap(), generate().unwrap());
        assert!(a != b && a.len() == 20 && !weak(&a), "{a}");
    }

    #[test]
    fn a_sign_in_is_new_changed_or_known() {
        let mut v = Vault { logins: vec![Login { origin: "https://a.com".into(), user: "me".into(), pass: "1".into(), at: 0 }], never: vec!["https://b.com".into()] };
        assert_eq!(v.offer("https://a.com", "me", "1"), None, "already saved");
        assert_eq!(v.offer("https://a.com", "me", "2"), Some(true), "a new password");
        assert_eq!(v.offer("https://a.com", "you", "1"), Some(false), "a new account");
        assert_eq!(v.offer("https://b.com", "me", "1"), None, "never for this site");
        assert_eq!(v.offer("https://a.com", "me", ""), None);
        v.logins.push(Login { origin: "https://c.com".into(), user: "x".into(), pass: "y\"\n".into(), at: 3 });
        let back = Vault::parse(&v.text());
        assert_eq!(back.logins, v.logins);
        assert_eq!(back.never, v.never);
    }

    #[test]
    fn origins_keep_scheme_host_and_port() {
        assert_eq!(origin("https://Accounts.Example.com:8443/login?x=1").as_deref(), Some("https://accounts.example.com:8443"));
        assert_eq!(origin("http://user@site.org/").as_deref(), Some("http://site.org"));
        assert_eq!(origin("chrome://settings"), None);
        assert_eq!(site("https://www.github.com"), "github.com");
    }

    #[test]
    fn weak_and_reused_passwords_are_found() {
        assert!(weak("senha123") && weak("abcdefgh") && weak("Ab1!"));
        assert!(!weak("Correct-Horse-7") && !weak("longlowercasephrase"));
        let l = |p: &str| Login { origin: "https://a.com".into(), user: "u".into(), pass: p.into(), at: 0 };
        assert_eq!(reused(&[l("x"), l("y"), l("x")]), vec![0, 2]);
        assert_eq!(sha1("password"), "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8");
    }

    #[test]
    fn dpapi_opens_what_it_sealed() {
        let sealed = dpapi(b"secret", true).unwrap();
        assert_ne!(sealed, b"secret");
        assert_eq!(dpapi(&sealed, false).unwrap(), b"secret");
    }
}
