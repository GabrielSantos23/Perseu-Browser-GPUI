//! The timer that drives CEF's message loop.
//!
//! # Why not gpui's executor
//!
//! The first attempt ran the pump on `cx.spawn` plus
//! `background_executor().timer()`. When the app is idle, gpui's foreground
//! executor barely makes progress — measured at one tick every one to five
//! seconds. CEF only advances here, so at that rate a page never even finishes
//! loading.
//!
//! Worse, the dependency is circular: the pump does not run, so CEF produces no
//! frames, so gpui does not repaint, so the executor does not run, so the pump
//! does not run.
//!
//! So this bypasses gpui with a message-only window of its own and a Win32
//! timer on it. gpui's message loop dispatches to every window of the thread,
//! and so does the modal loop Windows runs while a window is dragged or
//! resized, so the pump keeps ticking then too.
//!
//! Because the callback comes straight from the message loop, nobody is
//! borrowing gpui's `App` at that moment. That matters: `do_message_loop_work()` runs
//! Chromium tasks, and gpui's paint callbacks can re-enter from inside them.
//!
//! # One timer for the whole process
//!
//! `do_message_loop_work()` drives all of CEF, not one browser, so there is a
//! single timer per process and webviews register with it. A timer per webview
//! would pump CEF once per webview per tick, which is pure waste as soon as an
//! app shows more than one.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    rc::Rc,
    sync::atomic::{AtomicPtr, AtomicU64, Ordering},
};

use gpui::{AnyWindowHandle, AppContext as _, AsyncApp, WeakEntity};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, KillTimer, PeekMessageW,
            PostMessageW, RegisterClassW, SetTimer, TranslateMessage, HWND_MESSAGE, MSG, PM_REMOVE,
            WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_TIMER, WNDCLASSW,
        },
    },
};

use super::{
    native::{LooseView, NativeView},
    shared::Shared,
    Webview,
};

/// How often to drive CEF, in seconds. Roughly 60fps.
const INTERVAL: f64 = 1. / 60.;

/// How often to drive CEF once nothing has happened for [`IDLE_AFTER`]. With
/// `external_message_pump`, Chromium asks for the pump through
/// `on_schedule_message_pump_work` whenever it has work, delayed work
/// included, and what Orbit queues for the pump asks too, so an idle browser
/// needs the regular tick only as a safety net. Waking 60 times a second for
/// nothing costs battery all day. 30Hz is what CEF's own reference pump
/// (cefclient's `MainMessageLoopExternalPump`, `kMaxTimerDelay`) waits at
/// most between calls, so this goes no further than CEF itself does.
const IDLE_INTERVAL: f64 = 1. / 30.;

/// How long after the last sign of work the pump keeps its full pace.
const IDLE_AFTER: f64 = 1.;

/// When work was last asked for, as [`now`] bits. Written from any
/// thread by [`schedule`].
static LAST_WORK: AtomicU64 = AtomicU64::new(0);

fn note_work(now: f64) {
    LAST_WORK.store(now.to_bits(), Ordering::Release);
}

fn last_work() -> f64 {
    f64::from_bits(LAST_WORK.load(Ordering::Acquire))
}

/// Seconds since the pump's clock started, from any thread.
fn now() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
}

/// The pump's window, so it can be woken from any thread. Set once when the
/// pump starts; the window lives for the rest of the process.
static WINDOW: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// When the next tick is due, as [`now`] bits.
static NEXT_TICK: AtomicU64 = AtomicU64::new(0);

/// Posted to the pump's window when the next tick has been pulled earlier.
const WM_PUMP: u32 = WM_APP + 0x0CEF;

/// The pump's one Win32 timer.
const TIMER_ID: usize = 1;

/// Gets rid of a closed page's native view on the next tick.
pub(crate) fn dispose(view: NativeView) {
    DISPOSALS.with(|disposals| disposals.borrow_mut().push(Disposal::Wrapped(view)));
    schedule(0.);
}

/// Takes a closed page's view out of its window on the next tick, for a page
/// whose view was never wrapped, or whose wrapper has already gone (see
/// `LifeSpanHandler::do_close`).
pub(crate) fn dispose_loose(view: LooseView) {
    DISPOSALS.with(|disposals| disposals.borrow_mut().push(Disposal::Loose(view)));
    schedule(0.);
}

/// A view to get rid of. In the order they came: a wrapper's own disposal
/// comes before a loose hold on the same view.
enum Disposal {
    Wrapped(NativeView),
    Loose(LooseView),
}

/// Runs the pump after `delay` seconds instead of waiting for its next regular
/// tick. Safe to call from any thread.
///
/// CEF says through `on_schedule_message_pump_work` when it has work, and a
/// resize wants handling right away: each hop that waits for the regular
/// 16ms tick shows up as the page lagging behind the window edge.
pub(crate) fn schedule(delay: f64) {
    let window = WINDOW.load(Ordering::Acquire);
    if window.is_null() {
        return;
    }
    // Never later than the regular tick would have run anyway: an idle tick
    // at the latest, and a busy one is never further out than this.
    let delay = delay.clamp(0., IDLE_INTERVAL);
    let now = now();
    // Work for now keeps the pump at full pace for a while. Work CEF has put
    // off is only a time to wake at.
    if delay <= INTERVAL {
        note_work(now);
    }
    let wanted = now + delay;
    // Only ever pull the tick earlier. CEF asks constantly, and pushing the
    // tick out on every request postpones it indefinitely: CEF then stops
    // painting until it goes quiet.
    let earlier = NEXT_TICK
        .try_update(Ordering::AcqRel, Ordering::Acquire, |next| {
            (wanted < f64::from_bits(next)).then_some(wanted.to_bits())
        })
        .is_ok();
    if earlier {
        // SAFETY: posting is thread-safe, and the window is never destroyed.
        unsafe {
            let _ = PostMessageW(Some(HWND(window)), WM_PUMP, WPARAM(0), LPARAM(0));
        }
    }
}

/// Hears what happens to the browser as a whole, from the pump.
pub(crate) type RuntimeListener = Box<dyn FnMut(crate::RuntimeEvent)>;

/// Queues `event` for the runtime's listener. CEF calls in from inside its
/// own message loop, where running application code is not safe, so it waits
/// for the pump like everything else.
pub(crate) fn post(event: crate::RuntimeEvent) {
    RUNTIME_EVENTS.with(|events| events.borrow_mut().push(event));
    schedule(0.);
}

pub(crate) fn set_runtime_listener(listener: RuntimeListener) {
    RUNTIME_LISTENER.with(|slot| *slot.borrow_mut() = Some(listener));
}

/// The application, for checking on gpui after a caught panic when no page
/// is open. Set when the runtime starts.
pub(crate) fn set_app(cx: AsyncApp) {
    APP.with(|slot| *slot.borrow_mut() = Some(cx));
}

/// Where the process is on its way out. See [`begin_quit`].
#[derive(Clone, Copy, PartialEq)]
enum Quit {
    Running,
    /// Every browser has been told to close; waiting for them to finish.
    Closing {
        since: f64,
    },
    /// CEF is shut down, and the pump must leave it alone.
    Done,
}

/// How long to wait for browsers to close before shutting down regardless, in
/// seconds. A hung renderer must not be able to keep the app from quitting.
const QUIT_TIMEOUT: f64 = 3.;

/// Starts closing every browser, for quitting. The pump takes it from there,
/// shutting CEF down once they have gone and calling `finished`.
///
/// It has to be the pump: gpui's own quit path exits the process from inside
/// `applicationWillTerminate`, without returning to `main`, so `cef_shutdown`
/// there would never run. Cookies and history would then not be flushed, and
/// the profile lock would stay behind.
pub(crate) fn begin_quit(finished: fn()) {
    QUIT_FINISHED.with(|slot| slot.set(Some(finished)));
    QUIT.with(|quit| {
        if quit.get() == Quit::Running {
            quit.set(Quit::Closing { since: now() });
        }
    });
    if PUMP.with(|slot| slot.borrow().is_none()) {
        // Nothing ever opened: nothing to wait for.
        finish_quit();
    }
    schedule(0.);
}

/// Whether the pump has finished with CEF, and the process can go.
pub(crate) fn quit_finished() -> bool {
    QUIT.with(|quit| quit.get() == Quit::Done)
}

fn finish_quit() {
    if QUIT.with(|quit| quit.replace(Quit::Done)) == Quit::Done {
        return;
    }
    log::info!("shutting CEF down");
    cef::shutdown();
    SHUT_DOWN.store(true, Ordering::SeqCst);
    if let Some(finished) = QUIT_FINISHED.with(|slot| slot.take()) {
        finished();
    }
}

/// Whether CEF has been shut down already.
pub(crate) fn is_shut_down() -> bool {
    SHUT_DOWN.load(Ordering::SeqCst)
}

static SHUT_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    static QUIT: Cell<Quit> = const { Cell::new(Quit::Running) };
    static QUIT_FINISHED: Cell<Option<fn()>> = const { Cell::new(None) };
    static RUNTIME_EVENTS: RefCell<Vec<crate::RuntimeEvent>> = const { RefCell::new(Vec::new()) };
    static RUNTIME_LISTENER: RefCell<Option<RuntimeListener>> = const { RefCell::new(None) };
    static APP: RefCell<Option<AsyncApp>> = const { RefCell::new(None) };

    /// Native views of closed pages, to get rid of from the pump. AppKit calls
    /// on them run Chromium code, which must not happen from inside gpui, and
    /// a closing page may no longer have a pump registration of its own.
    static DISPOSALS: RefCell<Vec<Disposal>> = const { RefCell::new(Vec::new()) };

    /// The one timer, created on first use and left running for the life of the
    /// process. CEF still needs pumping for its own housekeeping after the last
    /// webview goes away.
    static PUMP: RefCell<Option<Pump>> = const { RefCell::new(None) };
}

#[derive(Clone)]
struct View {
    id: u64,
    shared: Rc<Shared>,
    media: Rc<super::media::MediaState>,
    page: Rc<super::page::PageState>,
    webview: WeakEntity<Webview>,
    /// The window the webview was made in, for handing it shortcuts and
    /// focus until it is first laid out (see `Shared::window`).
    window: AnyWindowHandle,
    cx: AsyncApp,
}

#[derive(Default)]
struct PumpState {
    next_id: Cell<u64>,
    views: RefCell<Vec<View>>,
}

struct Pump {
    state: Rc<PumpState>,
}

/// Keeps one webview registered with the pump; unregisters on drop.
pub(crate) struct Registration {
    id: u64,
}

impl Drop for Registration {
    fn drop(&mut self) {
        let id = self.id;
        PUMP.with(|slot| {
            // The pump never borrows this slot from inside the tick, but stay
            // defensive: failing to unregister is better than a panic on drop.
            if let Ok(slot) = slot.try_borrow() {
                if let Some(pump) = slot.as_ref() {
                    if let Ok(mut views) = pump.state.views.try_borrow_mut() {
                        views.retain(|view| view.id != id);
                    }
                }
            }
        });
    }
}

/// Starts the pump, for work CEF has to do before any webview exists.
pub(crate) fn ensure_running() {
    PUMP.with(|slot| {
        slot.borrow_mut().get_or_insert_with(Pump::start);
    });
}

/// Registers a webview with the process-wide pump, starting it if needed.
pub(crate) fn register(
    shared: Rc<Shared>,
    media: Rc<super::media::MediaState>,
    page: Rc<super::page::PageState>,
    webview: WeakEntity<Webview>,
    window: AnyWindowHandle,
    cx: AsyncApp,
) -> Registration {
    PUMP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let pump = slot.get_or_insert_with(Pump::start);

        let id = pump.state.next_id.get();
        pump.state.next_id.set(id + 1);
        pump.state.views.borrow_mut().push(View {
            id,
            shared,
            media,
            page,
            webview,
            window,
            cx,
        });

        Registration { id }
    })
}

impl Pump {
    fn start() -> Self {
        // SAFETY: a message-only window of a registered class, on this
        // thread. Its messages come through gpui's message loop.
        let window = unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(pump_proc),
                hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
                lpszClassName: w!("OrbitCefPump"),
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("OrbitCefPump"),
                None,
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        };
        match window {
            Ok(window) => {
                WINDOW.store(window.0, Ordering::Release);
                NEXT_TICK.store(f64::INFINITY.to_bits(), Ordering::Release);
                schedule(INTERVAL);
            }
            Err(error) => log::error!("could not make the pump's window: {error}"),
        }
        Self {
            state: Rc::new(PumpState::default()),
        }
    }
}

thread_local! {
    /// Whether a tick is running. Chromium can pump messages from inside
    /// `do_message_loop_work`, and the pump must not run inside itself.
    static TICKING: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn pump_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message != WM_PUMP && !(message == WM_TIMER && wparam.0 == TIMER_ID) {
        // SAFETY: the default handling.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    // A message from a loop nested inside a gpui update: an activation, a
    // dialog. Updating gpui from here would panic, so the tick waits.
    let busy = APP.with(|app| app.borrow().as_ref().is_some_and(AsyncApp::is_busy));
    if busy {
        let later = (now() + INTERVAL).to_bits();
        let _ = NEXT_TICK.try_update(Ordering::AcqRel, Ordering::Acquire, |next| {
            (f64::from_bits(next) < f64::from_bits(later)).then_some(later)
        });
        arm(window);
        return LRESULT(0);
    }
    let due = f64::from_bits(NEXT_TICK.load(Ordering::Acquire));
    if now() + 0.0005 >= due && !TICKING.with(Cell::get) {
        let state = PUMP.with(|slot| {
            slot.try_borrow()
                .ok()?
                .as_ref()
                .map(|pump| pump.state.clone())
        });
        if let Some(state) = state {
            // The regular tick, unless something asks for an earlier one
            // while this one runs.
            let pace = if now() - last_work() < IDLE_AFTER {
                INTERVAL
            } else {
                IDLE_INTERVAL
            };
            NEXT_TICK.store((now() + pace).to_bits(), Ordering::Release);
            TICKING.with(|ticking| ticking.set(true));
            on_tick(&state);
            TICKING.with(|ticking| ticking.set(false));
        }
    }
    arm(window);
    LRESULT(0)
}

/// Sets the timer for the next tick. Win32 timers do not go below 10ms, so
/// a tick due sooner is posted instead.
fn arm(window: HWND) {
    let wait = f64::from_bits(NEXT_TICK.load(Ordering::Acquire)) - now();
    // SAFETY: the pump's own window, on its thread.
    unsafe {
        if wait <= 0.005 {
            let _ = KillTimer(Some(window), TIMER_ID);
            let _ = PostMessageW(Some(window), WM_PUMP, WPARAM(0), LPARAM(0));
        } else {
            let millis = (wait * 1000.).ceil().min(f64::from(u32::MAX)) as u32;
            SetTimer(Some(window), TIMER_ID, millis, None);
        }
    }
}

/// Drives CEF and the rest of the thread's windows until `done`, for
/// shutting down after gpui's message loop has ended.
pub(crate) fn run_until(done: impl Fn() -> bool) {
    let mut message = MSG::default();
    while !done() {
        // SAFETY: a plain message loop on this thread.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn on_tick(state: &PumpState) {
    if quit_finished() {
        return;
    }

    // Driving CEF here, with gpui's App unborrowed, is the whole point. Calling
    // this while the App is borrowed lets gpui's paint re-enter from the
    // message loop Chromium pumps, which panics with "RefCell already borrowed".
    log::trace!(target: "perf", "tick");
    cef::do_message_loop_work();

    for view in DISPOSALS.with(|disposals| disposals.take()) {
        match view {
            Disposal::Wrapped(view) => view.dispose(),
            Disposal::Loose(view) => view.dispose(),
        }
    }

    if let Quit::Closing { since } = QUIT.with(|quit| quit.get()) {
        tick_quitting(state, since);
        return;
    }

    // Everything from here on runs application code, each event and each
    // page on its own: one that panics is dropped, and the rest go on. The
    // message loop work above is CEF's and stays outside, so CEF is never
    // left halfway through it.
    let events = RUNTIME_EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()));
    if !events.is_empty() {
        // Taken out of its slot while it runs: a panic must not leave the
        // slot borrowed for good.
        let listener = RUNTIME_LISTENER.with(|slot| slot.borrow_mut().take());
        if let Some(mut listener) = listener {
            for event in events {
                crate::panics::guard("a browser event", || listener(event));
            }
            RUNTIME_LISTENER.with(|slot| {
                slot.borrow_mut().get_or_insert(listener);
            });
        }
        check_after_panics(None);
    }

    // Snapshot, because the updates below run application code that may add or
    // remove webviews.
    let views = match state.views.try_borrow() {
        Ok(views) => views.clone(),
        Err(_) => return,
    };

    crate::perf::flush();
    for view in views {
        crate::panics::guard("a page's events", || tick_view(&view));
        check_after_panics(Some(&view.cx));
    }
}

/// Once a panic has been caught (see `crate::panics`), makes sure gpui came
/// through it, and ends the process if it did not: a browser whose windows
/// never redraw again, and that cannot be quit, is worse than one that
/// crashed and comes back on the next launch.
fn check_after_panics(cx: Option<&AsyncApp>) {
    if !crate::panics::take_caught() {
        return;
    }
    let app = APP.with(|slot| slot.borrow().clone());
    let Some(cx) = cx.cloned().or(app) else {
        log::error!("a panic was caught before the browser was up; ending");
        std::process::abort();
    };
    if gpui_still_runs(&cx) {
        log::warn!("gpui came through the panic; carrying on");
        return;
    }
    log::error!("gpui cannot go on after the panic; ending, as the panic would have");
    std::process::abort();
}

/// Whether gpui still runs what is put off for it. A panic through one of
/// gpui's updates leaves it counting that update as under way for good, and
/// then nothing put off is run again: not a redraw, not a deferred call, not
/// this one.
fn gpui_still_runs(cx: &AsyncApp) -> bool {
    let ran = Rc::new(Cell::new(false));
    let flag = ran.clone();
    let asked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        cx.update(|cx| cx.defer(move |_| flag.set(true)));
    }));
    asked.is_ok() && ran.get()
}

/// Quitting: tells each browser to go, then waits for them to. What a page
/// has waiting is answered here, while CEF can still take it, and after the
/// close: a "Leave site?" turned down once a close is forced lets it through.
fn tick_quitting(state: &PumpState, since: f64) {
    if let Ok(views) = state.views.try_borrow() {
        for view in views.iter() {
            view.shared.close_for_quit();
            view.media.deny_all();
            view.page.cancel_all();
        }
    }
    let waited = now() - since;
    if super::handlers::live_browsers() == 0 || waited > QUIT_TIMEOUT {
        if waited > QUIT_TIMEOUT {
            log::warn!("browsers did not close in time; shutting down regardless");
        }
        finish_quit();
    }
}

fn tick_view(view: &View) {
    view.shared.end_target_session();
    if view.shared.browser_id() != 0 {
        view.page.take_auth_asks(view.shared.browser_id());
        if view.page.passwords.take_events(view.shared.browser_id()) {
            view.shared.mark_dirty();
        }
    }
    if view.shared.is_windowed() {
        tick_windowed(view);
    } else {
        tick_off_screen(view);
    }

    let stale = view.shared.take_stale_cpu_frames();
    let messages = view.shared.take_messages();
    let events = view.shared.take_events();
    let dirty = view.shared.take_dirty();
    if stale.is_empty() && messages.is_empty() && events.is_empty() && !dirty {
        return;
    }

    let mut cx = view.cx.clone();
    let _ = view.webview.update(&mut cx, |_, cx| {
        // Release the textures the CPU path is done with.
        crate::perf::count("texture freed", stale.len() as u64);
        for frame in stale {
            cx.drop_image(frame, None);
        }
        for message in messages {
            cx.emit(crate::WebviewEvent::Message(message));
        }
        for event in events {
            cx.emit(event);
        }
        if dirty {
            crate::perf::count("webview notify", 1);
            cx.notify();
        }
    });
}

/// Windowed mode: CEF draws, resizes and takes input by itself. What is left is
/// applying view changes gpui asked for, and passing shortcuts and focus the
/// page's view received back to gpui.
fn tick_windowed(view: &View) {
    view.shared.apply_native();
    view.shared.watch_minimized();

    let shortcuts = view.shared.take_shortcuts();
    let page_got_focus = view.shared.take_page_got_focus();
    if shortcuts.is_empty() && !page_got_focus {
        return;
    }
    let webview = view.webview.clone();
    let mut cx = view.cx.clone();
    // The window the page is laid out in now, which a page moved into
    // another window (a call popped out) no longer shares with its creator.
    let target = view.shared.window().unwrap_or(view.window);
    let result = cx.update_window(target, |_, window, cx| {
        if page_got_focus {
            if let Some(webview) = webview.upgrade() {
                let focus = webview.read(cx).focus_handle.clone();
                window.focus(&focus, cx);
            }
        }
        for keystroke in shortcuts {
            window.dispatch_keystroke(keystroke, cx);
        }
    });
    if let Err(error) = result {
        log::warn!("could not hand a page event to gpui: {error}");
    }
}

/// Off-screen mode: resizes and capture refreshes. CEF paints on its own
/// schedule, as no shared texture is in use.
fn tick_off_screen(view: &View) {
    if view.shared.take_resize_to_send() {
        if let Some(host) = view.shared.host() {
            use cef::ImplBrowserHost as _;
            log::trace!(target: "perf", "was_resized");
            host.was_resized();
        }
    }

    // See `Shared::take_capture_refresh`: without this, a resize can leave CEF
    // waiting forever for a frame its capturer never produces.
    if view.shared.take_capture_refresh() {
        if let Some(host) = view.shared.host() {
            use cef::ImplBrowserHost as _;
            log::trace!(target: "perf", "invalidate");
            host.invalidate(cef::PaintElementType::VIEW);
        }
    }
}
