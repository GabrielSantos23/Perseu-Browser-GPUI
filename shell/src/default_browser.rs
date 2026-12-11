//! Being Windows' default browser (from app/src/default_browser.rs). Windows lets no program make itself the default:
//! Perseus registers itself as a browser for this user (HKCU, no admin needed) and opens Settings' Default apps at its
//! page, where the person picks it.
use std::os::windows::process::CommandExt;

/// The class links are handed to Perseus under.
const PROG_ID: &str = "PerseusURL";
const CLIENT: &str = r"HKCU\Software\Clients\StartMenuInternet\Perseus";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Whether Windows sends https links here: the class it chose for them (a registry read, cheap enough per frame).
pub fn is_default() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let read = |key: &str| {
        let mut buf = [0u16; 128];
        let mut len = (buf.len() * 2) as u32;
        let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from("ProgId"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
        ok.is_ok().then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
    };
    // Newer Windows 11 keeps the choice in UserChoiceLatest, leaving UserChoice at the browser picked before it.
    let base = r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https";
    let Some(prog_id) = read(&format!(r"{base}\UserChoiceLatest\ProgId")).or_else(|| read(&format!(r"{base}\UserChoice"))) else {
        return false;
    };
    match crate::win::package_aumid() {
        // A packaged app's class is an AppX hash; the class names the app it belongs to.
        Some(aumid) => {
            let mut buf = [0u16; 256];
            let mut len = (buf.len() * 2) as u32;
            let key = HSTRING::from(format!(r"Software\Classes\{prog_id}\Application"));
            let ok = unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &HSTRING::from("AppUserModelID"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
            ok.is_ok() && String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]).eq_ignore_ascii_case(&aumid)
        }
        None => prog_id == PROG_ID,
    }
}

/// Registers Perseus as a browser and opens Default apps at it. Blocking (it runs `reg` a few times).
pub fn make_default() {
    // Packaged, Windows already knows Perseus as a browser from its manifest, and registry writes stay in the package.
    if let Some(aumid) = crate::win::package_aumid() {
        let uri = format!("ms-settings:defaultapps?registeredAUMID={aumid}");
        let _ = std::process::Command::new("cmd").args(["/c", "start", "", &uri]).creation_flags(CREATE_NO_WINDOW).spawn();
        return;
    }
    let Some(exe) = std::env::current_exe().ok().map(|exe| exe.display().to_string()) else { return };
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    let classes = format!(r"HKCU\Software\Classes\{PROG_ID}");
    let caps = format!(r"{CLIENT}\Capabilities");
    // (key, value name or None for the default, data)
    let entries: Vec<(String, Option<&str>, String)> = vec![
        (classes.clone(), None, "Perseus HTML Document".into()),
        (classes.clone(), Some("URL Protocol"), String::new()),
        (format!(r"{classes}\DefaultIcon"), None, icon.clone()),
        (format!(r"{classes}\shell\open\command"), None, open),
        (CLIENT.into(), None, "Perseus".into()),
        (format!(r"{CLIENT}\DefaultIcon"), None, icon.clone()),
        (format!(r"{CLIENT}\shell\open\command"), None, format!("\"{exe}\"")),
        (caps.clone(), Some("ApplicationName"), "Perseus".into()),
        (caps.clone(), Some("ApplicationDescription"), "The fast, quiet browser".into()),
        (caps.clone(), Some("ApplicationIcon"), icon),
        (format!(r"{caps}\URLAssociations"), Some("http"), PROG_ID.into()),
        (format!(r"{caps}\URLAssociations"), Some("https"), PROG_ID.into()),
        (format!(r"{caps}\FileAssociations"), Some(".html"), PROG_ID.into()),
        (format!(r"{caps}\FileAssociations"), Some(".htm"), PROG_ID.into()),
        (r"HKCU\Software\RegisteredApplications".into(), Some("Perseus"), r"Software\Clients\StartMenuInternet\Perseus\Capabilities".into()),
    ];
    for (key, name, data) in entries {
        let mut command = std::process::Command::new("reg");
        command.args(["add", &key, "/f", "/t", "REG_SZ", "/d", &data]);
        match name {
            Some(name) => command.args(["/v", name]),
            None => command.arg("/ve"),
        };
        if !command.creation_flags(CREATE_NO_WINDOW).status().is_ok_and(|s| s.success()) {
            eprintln!("could not register Perseus as a browser at {key}");
        }
    }
    // Through the shell's `start`: explorer.exe given this URI opens a File Explorer window instead.
    let _ = std::process::Command::new("cmd").args(["/c", "start", "", "ms-settings:defaultapps?registeredAppUser=Perseus"]).creation_flags(CREATE_NO_WINDOW).spawn();
}

/// The links in a command line Windows handed over (`"perseus-shell.exe" "%1"`): web addresses as they are, a file
/// that exists as its file:// address; switches and the program itself are skipped.
pub fn links(args: impl IntoIterator<Item = String>) -> Vec<String> {
    args.into_iter()
        .filter(|a| !a.starts_with('-') && !a.to_lowercase().ends_with(".exe"))
        .filter_map(|a| {
            let lower = a.to_lowercase();
            if ["http://", "https://", "ftp://", "file://"].iter().any(|s| lower.starts_with(s)) {
                Some(a)
            } else if std::path::Path::new(&a).is_file() {
                Some(format!("file:///{}", a.replace('\\', "/")))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn only_links_are_opened() {
    let got = links(["C:\\Perseus\\perseus-shell.exe", "--type=renderer", "https://example.com/a?b=1", "not a link"].map(String::from));
    assert_eq!(got, vec!["https://example.com/a?b=1".to_string()]);
}
