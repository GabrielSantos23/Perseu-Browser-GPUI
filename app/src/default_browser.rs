//! Being Windows' default browser. Windows lets no program make itself the
//! default: Perseus registers itself as a browser for this user (HKCU, no
//! admin needed) and opens Settings' Default apps at its page, where the
//! person picks it.

use std::os::windows::process::CommandExt;

/// The class links are handed to Perseus under.
const PROG_ID: &str = "PerseusURL";
const CLIENT: &str = r"HKCU\Software\Clients\StartMenuInternet\Perseus";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Whether Windows sends https links here: the class it chose for them.
pub fn is_default() -> bool {
    std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            "/v",
            "ProgId",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains(PROG_ID))
}

/// Registers Perseus as a browser and opens Default apps at it. Blocking.
pub fn make_default() {
    let Some(exe) = std::env::current_exe()
        .ok()
        .map(|exe| exe.display().to_string())
    else {
        return;
    };
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    let classes = format!(r"HKCU\Software\Classes\{PROG_ID}");
    let caps = format!(r"{CLIENT}\Capabilities");
    // (key, value name or None for the default, data)
    let entries: Vec<(String, Option<&str>, String)> = vec![
        (classes.clone(), None, "Perseus HTML Document".into()),
        (classes.clone(), Some("URL Protocol"), String::new()),
        (format!(r"{classes}\DefaultIcon"), None, icon.clone()),
        (format!(r"{classes}\shell\open\command"), None, open.clone()),
        (CLIENT.into(), None, "Perseus".into()),
        (format!(r"{CLIENT}\DefaultIcon"), None, icon.clone()),
        (
            format!(r"{CLIENT}\shell\open\command"),
            None,
            format!("\"{exe}\""),
        ),
        (caps.clone(), Some("ApplicationName"), "Perseus".into()),
        (
            caps.clone(),
            Some("ApplicationDescription"),
            "The fast, quiet browser".into(),
        ),
        (caps.clone(), Some("ApplicationIcon"), icon),
        (
            format!(r"{caps}\URLAssociations"),
            Some("http"),
            PROG_ID.into(),
        ),
        (
            format!(r"{caps}\URLAssociations"),
            Some("https"),
            PROG_ID.into(),
        ),
        (
            format!(r"{caps}\FileAssociations"),
            Some(".html"),
            PROG_ID.into(),
        ),
        (
            format!(r"{caps}\FileAssociations"),
            Some(".htm"),
            PROG_ID.into(),
        ),
        (
            r"HKCU\Software\RegisteredApplications".into(),
            Some("Perseus"),
            r"Software\Clients\StartMenuInternet\Perseus\Capabilities".into(),
        ),
    ];
    for (key, name, data) in entries {
        let mut command = std::process::Command::new("reg");
        command.args(["add", &key, "/f", "/t", "REG_SZ", "/d", &data]);
        match name {
            Some(name) => command.args(["/v", name]),
            None => command.arg("/ve"),
        };
        let ok = command
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .is_ok_and(|status| status.success());
        if !ok {
            log::warn!("could not register Perseus as a browser at {key}");
        }
    }
    // Through the shell's `start`: explorer.exe given this URI opens a
    // File Explorer window instead.
    let shown = std::process::Command::new("cmd")
        .args([
            "/c",
            "start",
            "",
            "ms-settings:defaultapps?registeredAppUser=Perseus",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if let Err(error) = shown {
        log::warn!("could not open Default apps: {error}");
    }
}
