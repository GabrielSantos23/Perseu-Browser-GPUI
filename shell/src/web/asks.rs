//! What sites ask for: permissions and devices, and other apps' links.
use super::*;

pub(super) enum Answer {
    /// With the site and what it asked for that is kept (permits.rs).
    Media(MediaAccessCallback, u32, String, Vec<&'static str>),
    Prompt(PermissionPromptCallback, String, Vec<&'static str>),
    /// The frame that asked for a device, its page's origin (Chromium lets devices through by it), the ask, and what fits it (none to pick: the answer is none).
    Device(Frame, String, crate::devices::Ask, Vec<crate::devices::Device>),
    /// The link another app opens (apps.rs).
    App(String),
}
pub(super) static PENDING: Mutex<Vec<(u64, AnyThread<Answer>)>> = Mutex::new(Vec::new());
pub(super) static NEXT_TICKET: AtomicU64 = AtomicU64::new(1);

/// The device picked, the `at`th of those a [`Event::Permission`] named: the list to save in `device_sites`, if any.
pub fn pick_device(ticket: u64, at: usize) -> Option<String> {
    let mut pending = PENDING.lock().unwrap();
    let i = pending.iter().position(|(t, _)| *t == ticket)?;
    let Answer::Device(frame, origin, ask, devices) = pending.remove(i).1.0 else { return None };
    let Some(d) = devices.get(at) else { answer_device(frame, &ask.id, None); return None };
    let list = crate::devices::allow(&origin, &ask.api, d);
    if let Some(l) = &list { crate::zgx_host::save_setting("device_sites", l) }
    answer_device(frame, &ask.id, Some((d.vid, d.pid)));
    list
}

/// Tells a page the device it asked for, once Chromium lets it through.
pub(super) fn answer_device(frame: Frame, id: &str, ids: Option<(u16, u16)>) {
    let script = format!("__perseusDevice({}, {})", serde_json::Value::from(id), ids.map_or("null".into(), |(v, p)| format!("[{v},{p}]")));
    post_task(ThreadId::UI, Some(&mut AnswerDevice::new(Some(AnyThread(frame)), script)));
}

/// `device_sites` changed in Settings: Chromium is told.
pub fn apply_devices() { post_task(ThreadId::UI, Some(&mut AnswerDevice::new(None, String::new()))); }

wrap_task! {
    pub(super) struct AnswerDevice {
        frame: Option<AnyThread<Frame>>,
        script: String,
    }

    impl Task {
        fn execute(&self) {
            crate::devices::apply();
            if let Some(AnyThread(f)) = &self.frame {
                f.execute_java_script(Some(&self.script.as_str().into()), None, 0);
            }
        }
    }
}

/// Answers a [`Event::Permission`], and keeps the answer for its site: which one, if it kept any.
pub fn answer_permission(ticket: u64, allow: bool) -> Option<String> {
    let mut pending = PENDING.lock().unwrap();
    let at = pending.iter().position(|(t, _)| *t == ticket)?;
    let (_, answer) = pending.remove(at);
    let (origin, kinds) = match answer.0 {
        Answer::Media(cb, wanted, origin, kinds) => { cb.cont(if allow { wanted } else { 0 }); (origin, kinds) }
        Answer::Prompt(cb, origin, kinds) => { cb.cont(if allow { PermissionRequestResult::ACCEPT } else { PermissionRequestResult::DENY }); (origin, kinds) }
        Answer::Device(frame, _, ask, _) => { answer_device(frame, &ask.id, None); return None }
        Answer::App(url) => { if allow { crate::apps::open(url) } return None }
    };
    if kinds.is_empty() || origin.is_empty() { return None }
    crate::permits::run(crate::store::private(), kinds.iter().map(|k| (origin.clone(), k.to_string(), Some(allow))).collect(), vec![]);
    Some(origin)
}

pub(super) fn ask(state: &Shared, origin: Option<&CefString>, what: String, answer: Answer) {
    let devices = if let Answer::Device(.., found) = &answer { found.iter().map(|d| d.name.clone()).collect() } else { vec![] };
    let ticket = NEXT_TICKET.fetch_add(1, Ordering::Relaxed);
    PENDING.lock().unwrap().push((ticket, AnyThread(answer)));
    push_from(state, Event::Permission { ticket, origin: string(origin), what, devices });
}

/// Whether `url`, asked for by the page at `by`, is another app's: the person is asked to open it there.
pub(super) fn app_link(state: &Shared, url: &str, by: &str, clicked: bool) -> bool {
    let Some(app) = crate::apps::opens(url) else { return false };
    {
        let mut s = state.lock().unwrap();
        if s.asked_app && !clicked { return true }
        s.asked_app = true;
    }
    let site = origin_of(by).map_or_else(|| by.to_string(), |(o, _)| o);
    ask(state, Some(&site.as_str().into()), format!("open {app}"), Answer::App(url.to_string()));
    true
}

/// What a permission prompt's bits ask for, in words (cef_permission_request_types_t).
pub(super) fn prompt_words(bits: u32) -> String {
    let names = [(4, "use your camera"), (4096, "use your microphone"), (256, "know your location"), (32768, "show notifications"), (16, "read the clipboard"), (8192, "use MIDI devices"), (16384, "download several files"), (131072, "lock your pointer"), (8388608, "place windows on your screens"), (33554432 | 67108864, "reach devices on your network"), (134217728, "reach apps on this computer")];
    let words: Vec<&str> = names.iter().filter(|(b, _)| bits & b != 0).map(|(_, w)| *w).collect();
    if words.is_empty() { "use a device".into() } else { words.join(" and ") }
}

wrap_permission_handler! {
    pub(super) struct PagePermissions {
        state: Shared,
    }

    impl PermissionHandler {
        fn on_request_media_access_permission(&self, _browser: Option<&mut Browser>, _frame: Option<&mut Frame>, origin: Option<&CefString>, requested: u32, callback: Option<&mut MediaAccessCallback>) -> ::std::os::raw::c_int {
            let _ = &self.state;
            let Some(cb) = callback else { return 0 };
            if requested == 0 {
                cb.cont(0);
                return 1;
            }
            // cef_media_access_permission_types_t: mic 1, camera 2, screen audio 4, screen video 8.
            let site = origin_of(&string(origin)).map(|(o, _)| o).unwrap_or_default();
            let kinds = crate::permits::media_kinds(requested);
            // The screen is asked for every time: what's on it changes.
            if requested & 12 == 0 {
                let (private, jar) = { let s = self.state.lock().unwrap(); (s.private, s.jar.clone()) };
                if let Some(yes) = crate::permits::settled(private, &jar, &site, &kinds) {
                    cb.cont(if yes { requested } else { 0 });
                    return 1;
                }
            }
            let mut what = vec![];
            if requested & 2 != 0 { what.push("use your camera"); }
            if requested & 1 != 0 { what.push("use your microphone"); }
            if requested & 12 != 0 { what.push("share your screen"); }
            ask(&self.state, origin, what.join(" and "), Answer::Media(cb.clone(), requested, site, kinds));
            1
        }

        fn on_show_permission_prompt(&self, _browser: Option<&mut Browser>, _prompt_id: u64, origin: Option<&CefString>, requested: u32, callback: Option<&mut PermissionPromptCallback>) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            // Hide My Location: a site asking where you are is told no, without asking you (cef_permission_request_types_t: 256).
            if self.state.lock().unwrap().private && hiding_location() && requested & 256 != 0 {
                cb.cont(PermissionRequestResult::DENY);
                return 1;
            }
            let site = origin_of(&string(origin)).map(|(o, _)| o).unwrap_or_default();
            ask(&self.state, origin, prompt_words(requested), Answer::Prompt(cb.clone(), site, crate::permits::prompt_kinds(requested)));
            1
        }
    }
}

