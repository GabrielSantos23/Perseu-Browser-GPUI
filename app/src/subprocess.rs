//! What CEF's child processes (renderer, GPU, utility, ...) run. They are
//! this same executable started again with `--type=`, as Chrome's are: one
//! program, so Task Manager files them all under the browser.
//!
//! In a renderer it also runs Orbit's page scripts, in every frame of every web
//! page before anything of the page's own: what Alloy-style pages lack, such
//! as `Notification`, can only be filled in from the inside, and only if the
//! page has not looked yet. They run in the page's own world, so the page can
//! read and overwrite them: what they report is input from the page.

mod renderer {
    use cef::{rc::Rc as _, *};

    /// Everything run in a page, in order. Each file is one function
    /// expression's worth of script that keeps its names to itself.
    const PAGE_SCRIPT: &str = concat!(
        include_str!("page_scripts/first_paint.js"),
        include_str!("page_scripts/notifications.js"),
        include_str!("page_scripts/audio.js"),
        include_str!("page_scripts/display_capture.js"),
        include_str!("page_scripts/web_store.js"),
    );

    /// Whether a frame showing `url` is a web page. Extension pages and
    /// Chromium's own have their own APIs and nothing to gain.
    pub(super) fn is_web_page(url: &str) -> bool {
        url.starts_with("http://") || url.starts_with("https://") || url == "about:blank"
    }

    wrap_render_process_handler! {
        pub(super) struct OrbitRenderProcessHandler;

        impl RenderProcessHandler {
            fn on_context_created(
                &self,
                _browser: Option<&mut Browser>,
                frame: Option<&mut Frame>,
                context: Option<&mut V8Context>,
            ) {
                let (Some(frame), Some(context)) = (frame, context) else {
                    return;
                };
                let url = CefStringUtf16::from(&frame.url()).to_string();
                if is_web_page(&url) {
                    let mut value = None;
                    let mut exception = None;
                    context.eval(
                        Some(&PAGE_SCRIPT.into()),
                        Some(&"orbit:page".into()),
                        1,
                        Some(&mut value),
                        Some(&mut exception),
                    );
                }
            }
        }
    }

    wrap_app! {
        pub(super) struct OrbitHelperApp;

        impl App {
            fn render_process_handler(&self) -> Option<RenderProcessHandler> {
                Some(OrbitRenderProcessHandler::new())
            }
        }
    }
}

/// Runs this process as one of CEF's children and exits, if it is one. Call
/// it first thing in `main`: nothing of the browser's may run before.
pub fn run_if_child() {
    use cef::{api_hash, args::Args, execute_process, sys};

    if !std::env::args_os()
        .skip(1)
        .any(|arg| arg.to_string_lossy().starts_with("--type="))
    {
        return;
    }
    let args = Args::new();
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    let mut app = renderer::OrbitHelperApp::new();
    std::process::exit(execute_process(
        Some(args.as_main_args()),
        Some(&mut app),
        std::ptr::null_mut(),
    ));
}
