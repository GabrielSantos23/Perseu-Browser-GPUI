//! Every setting Perseus keeps, with its value until one is saved (ui/settings.luau shows and sets them).
/// Those that follow the person to their other computers (account.rs): how it looks and works. Left out: what's this
/// computer's (folders, files, devices, DRM), what's been shown once, and what protects it, set on each by hand.
pub const SYNCED: &[&str] = &[
    "placement", "sidebar_bar", "sidebar_side", "auto_hide_top", "top_on_newtab", "loading_bar", "expand_on_hover", "theme", "tint", "seed", "site_color",
    "omnibox_style", "show_full_url", "bookmarks_bar", "assistant_button", "downloads_button", "extensions_button", "reduce_motion",
    "search_engine", "custom_engine", "ctrl_t", "new_tab_button", "suggestions", "links_open", "links_beside", "close_notice", "language", "tab_size", "scroll_tabs", "sticky_tab",
    "sleep_after", "memory_saver", "never_sleep", "sleep_soon", "keep_pinned_awake", "translate", "translate_to", "translate_others", "translate_langs",
    "reader_button", "ask_provider", "ask_open", "ask_tab", "ask_remember", "newtab_mode", "archive_idle", "archive_after", "archive_keep", "archive_audio",
    "archive_pinned", "archive_scope", "pins_everywhere", "spaces_style", "keymap", "ctrl_tab", "ctrl_digits", "show_chats", "show_bookmarks", "text_size", "card_style", "notifications",
    "nt_live", "nt_clock", "nt_weather", "nt_city", "nt_sites", "nt_recent", "history_view",
];

pub const DEFAULTS: &[(&str, &str)] = &[
    ("placement", "sidebar"),
    ("sidebar_bar", "sidebar"),
    ("sidebar_side", "left"),
    ("show_sidebar", "1"),
    ("auto_hide_top", "0"),
    ("top_on_newtab", "0"),
    ("loading_bar", "1"),
    ("expand_on_hover", "1"),
    ("theme", "dark"),
    ("tint", "sage"),
    // The window takes the colour of the site in front (ui/model.luau `M.applyTheme`).
    ("site_color", "0"),
    ("omnibox_style", "floating"),
    // Once: the click on the address opens the command menu for everyone, whatever was saved before (app.luau).
    ("omnibox_v2", "0"),
    ("show_full_url", "0"),
    ("bookmarks_bar", "always"),
    ("assistant_button", "1"),
    ("downloads_button", "1"),
    ("extensions_button", "1"),
    ("zoom", "100"),
    ("reduce_motion", "0"),
    ("search_engine", "google"),
    ("ctrl_t", "tab"),
    ("new_tab_button", "top"),
    ("mail_signed_in", "????"),
    ("suggestions", "1"),
    ("links_open", "tab"),
    // Where sites' notifications show (zgx_host/notes.rs): on Perseus' cards ("perseus") or as Windows' ("windows").
    ("notifications", "perseus"),
    ("confirm_quit", "1"),
    ("warn_quit", "0"),
    ("update_channel", "stable"),
    ("language", "en"),
    ("onboarded", "0"),
    // Windows WebView for DRM sites (drm.rs), in beta: off, and the sites the user added to ours (space-separated).
    ("drm_webview", "0"),
    ("drm_sites_extra", ""),
    // The devices sites were let reach (devices.rs).
    ("device_sites", ""),
    // Hardware DRM: sharper protected video, but screenshots of the whole window come out black (drm.rs `prepare`).
    ("drm_hardware", "0"),
    ("tab_size", "normal"),
    ("scroll_tabs", "1"),
    ("sticky_tab", "1"),
    ("sleep_after", "60"),
    ("memory_saver", "1"),
    ("block_trackers", "1"),
    // Sites the blocker leaves alone, and those with a permission decided (permits.rs): space-separated.
    ("block_off_sites", ""),
    // Focus mode (focus.rs): the sites that wait, and when it ends.
    ("focus_sites", "youtube.com instagram.com facebook.com tiktok.com x.com twitter.com reddit.com"),
    ("focus_until", "0"),
    // What pages in the history said, kept to be searched (history_text.rs).
    ("history_text", "0"),
    // Cookie notices refused (cookies.rs), and the sites whose notices are left alone.
    ("cookie_decline", "1"),
    ("cookie_off_sites", ""),
    ("permission_sites", ""),
    // Settings › Translation: offered or not, into which language ("": the interface's), and for each language with a
    // choice of its own ("fr>es", "en>never", space-separated) and the rest.
    ("translate", "1"),
    ("translate_to", ""),
    ("translate_others", "1"),
    ("translate_langs", ""),
    ("reader_button", "0"),
    ("https_only", "1"),
    // Warn about dangerous sites (guard.rs).
    ("safe_sites", "1"),
    ("save_passwords", "1"),
    ("email_codes", "1"),
    ("code_mail_action", "leave"),
    ("password_manager", "builtin"),
    ("confirm_fill", "0"),
    // Offer addresses and cards on forms (autofill.rs).
    ("autofill", "1"),
    ("dev_frames", "0"),
    ("private_extensions", "0"),
    ("allow_screenshots", "0"),
    ("hide_location", "0"),
    // Ask (ui/ask.luau): the assistant a question opens with, where, and how the fields' switch behaves.
    ("ask_provider", "chatgpt"),
    ("ask_open", "tab"),
    ("ask_tab", "1"),
    ("ask_remember", "0"),
    // The assistant beside the page (assistant/, ui/chat.luau; Settings › Assistant). Its lists are in a file of its own.
    ("ai_on", "1"),
    ("ai_chats", "1"),
    ("ai_browser", "1"),
    ("ai_read", "1"),
    ("ai_panel_start", "0"),
    ("ai_attach", "1"),
    ("ai_steps", "folded"),
    ("ai_style", "default"),
    ("ai_reply", "same"),
    ("ai_voice", "0"),
    ("ai_voice_text", ""),
    ("ai_actions", "1"),
    ("ai_starters", "1"),
    ("ai_predict", "0"),
    ("ai_search", "exa"),
    // chat: this chat's own files; folders: those opened to it; full: any.
    ("ai_files", "folders"),
    ("ai_aware", "0"),
    ("ai_computer", "0"),
    ("ai_apps_other", "ask"),
    ("ai_memory", "1"),
    // Using a page: each action asks, once a site in each chat, or never.
    ("ai_perm_pages", "site"),
    // {provider, model, effort}, as JSON.
    ("ai_model", ""),
    // The member card's design (ui/cards.luau).
    ("card_style", "planet"),
    // The new tab's "Make Perseus your default browser" under its field, until it's put away.
    ("default_hint", "1"),
    // Settings › General › Downloads: the folder picked ("" for Downloads) and whether each file asks where it goes.
    ("download_dir", ""),
    ("ask_download", "0"),
    // Settings › General › Links from other apps: "site=target" lines (links.rs `target`).
    ("link_rules", ""),
    // A search engine added in Settings › General › Search: "name|https://…%s".
    ("custom_engine", ""),
    ("links_beside", "1"),
    ("after_close", "recent"),
    ("after_close_v2", "0"),
    // The notice with Undo as a tab closes (ui/model.luau `closeTabs`).
    ("close_notice", "0"),
    ("auto_pip", "0"),
    // Help improve Perseus (telemetry.rs): asked in setup, off until then.
    ("telemetry_crashes", "0"),
    ("telemetry_usage", "0"),
    // Settings › Your account › Sync (account.rs): on once signed in.
    ("sync", "1"),
    // The saved passwords too, once the person turns it on.
    ("sync_passwords", "0"),
    // The card that told of accounts (ui/app.luau), shown once; Settings' nav collapsed to icons.
    ("account_news", "0"),
    ("settings_nav_small", "0"),
    ("telemetry_asked", "0"),
    ("survey_done", "0"),
    ("on_startup", "last"),
    ("newtab_mode", "search"),
    ("archive_idle", "0"),
    ("archive_after", "720"),
    ("archive_keep", "30"),
    ("archive_audio", "0"),
    ("archive_pinned", "0"),
    ("archive_scope", "all"),
    ("keep_pinned_awake", "0"),
    ("wake_picture", "1"),
    // The new tab's wallpaper (ui/tray.luau): its file in the profile, how much of it shows, its dots and its controls' glass, in percent.
    ("nt_wallpaper", ""),
    ("nt_wall_opacity", "100"),
    ("nt_wall_dots", "50"),
    ("nt_wall_glass", "50"),
    // One that moves in its place (ui/living.luau): "", "aurora", "rain", "stars", "waves" or "weather".
    ("nt_live", ""),
    // The new tab's widgets (ui/widgets.luau), and the city the weather is asked for, as typed.
    ("nt_clock", "0"),
    ("nt_weather", "0"),
    ("nt_city", ""),
    ("nt_sites", "0"),
    ("nt_recent", "0"),
    // The History page as a list or as pictures (ui/history.luau).
    ("history_view", "list"),
    ("never_sleep", ""),
    ("pins_everywhere", "1"),
    ("spaces_style", "row"),
    ("keymap", ""),
    ("ctrl_tab", "recent"),
    ("ctrl_digits", "tabs"),
    ("sleep_soon", ""),
    ("instant_back", "1"),
    ("show_ext_ids", "0"),
    ("show_chats", "1"),
    ("seed", ""),
    ("text_size", "2"),
    ("show_bookmarks", "0"),
    ("chats_open", "0"),
    ("reading_open", "1"),
];
