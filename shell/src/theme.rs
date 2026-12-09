//! Design tokens (see MECHANICS.md): the dark palette, light mapping, tints and their 240 ms easing.
use eframe::egui::Color32;

macro_rules! palette {
    ($($name:ident = $hex:expr),* $(,)?) => {
        #[allow(non_camel_case_types, dead_code)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(usize)]
        pub enum C { $($name),* , _Count }
        pub const DARK: &[&str] = &[$($hex),*];
        /// The slots' names, for the zgx shell's scripts (zgx_host.rs `theme_json`).
        #[allow(dead_code)]
        pub const NAMES: &[&str] = &[$(stringify!($name)),*];
    };
}

// ui/kit/theme_engine.luau DARK, ui/kit/tokens.luau (toast/dialog palettes), settings/tokens.luau.
palette! {
    window = "0A0A09", inset = "0F0F0E", panel = "121211", page = "161615", tray = "151514", group = "1D1D1B",
    elevated = "1A1A18", raised = "1F1F1D", selected = "262624", active = "343430", chip = "1C1C1A",
    field_focus = "141413", line_subtle = "222220", line = "262521", line_strong = "33322D", line_hover = "3A3934",
    line_active = "46463F", line_focus = "5A5850", card_line = "1F1E1B",
    text = "EDEBE5", text_body = "D4D2CB", text_secondary = "A3A199", text_tab = "B7B5AC", text_asleep = "929087",
    text_tertiary = "858379", text_muted = "6E6C65", text_faint = "4A4943",
    ink = "EDEBE5", ink_hover = "FFFFFF", on_ink = "121211", error = "E8A898", info = "A9BABF", waiting = "E2C98F",
    done = "C3CEB2", audio = "C2C5A5", unread = "A9BABF", glass = "1C1C1AEB", bar_divider = "2E2D29",
    hover_wash = "FFFFFF0D", pressed_wash = "FFFFFF14", wash = "FFFFFF0A", wash_line = "FFFFFF24",
    scrim = "0A0A0980", card = "181816", hover_fill = "232321", selection = "393933",
    toast_card = "282826", dialog_wash = "FFFFFF12", dialog_wash_hover = "FFFFFF1F", dialog_field = "0000004D",
    set_control = "FFFFFF0D", set_control_hover = "FFFFFF14", set_key_line = "33322D",
    group_hover = "FFFFFF0F", window_close = "C42B1C", on_window_close = "FFFFFF", accent = "EDEBE5", on_accent = "121211",
}

/// A dark-palette colour as a private window draws it (tokens.luau `privateHex`): a neutral takes the iris hue, most
/// in the mid-tones; a colour stays.
pub fn private_tint(c: Color32) -> Color32 {
    let (ca, cb) = (0.042 * 292f32.to_radians().cos(), 0.042 * 292f32.to_radians().sin());
    let (l, a, b) = lab_of(c);
    if (a * a + b * b).sqrt() >= 0.03 {
        return c;
    }
    let k = 4.0 * l * (1.0 - l);
    let (r, g, bb) = from_oklab(l, k * ca, k * cb);
    Color32::from_rgb(r, g, bb)
}

/// A private window's accent (tokens.luau PRIVATE_ACCENT); its marks sit on a wash of it.
pub const PRIVATE_ACCENT: &str = "6E7CF7";

/// Settings › Appearance › Tint picks a preset (theme_engine.luau `fromAppearance`); each preset's seeds (`E.presets`).
pub const TINTS: &[(&str, &str, &str)] = &[
    ("stone", "Stone", "ask"), ("slate", "Slate", "ink"), ("sage", "Sage", "sage"),
    ("sand", "Sand", "paper"), ("rose", "Rose", "rose"), ("iris", "Iris", "dusk"),
    ("ember", "Ember", "ember"), ("mono", "Mono", "mono"),
];
/// The Appearance tray's order and names (theme_engine.luau `E.presetOrder`), as tint ids.
pub const PRESET_ORDER: &[(&str, &str)] = &[
    ("stone", "Ask"), ("slate", "Ink"), ("sand", "Paper"), ("sage", "Sage"),
    ("iris", "Dusk"), ("rose", "Rose"), ("ember", "Ember"), ("mono", "Mono"),
];
/// The tray's seed colours (theme_engine.luau `E.swatches`).
pub const SEEDS: &[&str] = &["6E93F1", "A99FE0", "E07AA8", "E3655B", "E39A5B", "D9B44A", "7FB07A", "1A1720"];
struct Preset {
    id: &'static str,
    light: bool,
    window: &'static str,
    page: &'static str,
    accent: &'static str,
}
const PRESETS: &[Preset] = &[
    Preset { id: "ask", light: true, window: "FBFAF8", page: "EFEDF3", accent: "1A1720" },
    Preset { id: "ink", light: false, window: "161615", page: "24231F", accent: "EDEBE5" },
    Preset { id: "paper", light: true, window: "EFEDE8", page: "E2DFD8", accent: "1D1C1A" },
    Preset { id: "sage", light: false, window: "141B12", page: "202A1D", accent: "A9C2A0" },
    Preset { id: "dusk", light: false, window: "15131F", page: "221F31", accent: "A99FE0" },
    Preset { id: "rose", light: true, window: "F3E8E9", page: "E6D6D8", accent: "A15F6E" },
    Preset { id: "ember", light: false, window: "1C1410", page: "2B1F18", accent: "E39A5B" },
    Preset { id: "mono", light: false, window: "0A0A0A", page: "1C1C1C", accent: "FFFFFF" },
];

fn preset(tint: &str) -> &'static Preset {
    let pid = TINTS.iter().find(|t| t.0 == tint).map(|t| t.2).unwrap_or("ask");
    PRESETS.iter().find(|p| p.id == pid).unwrap_or(&PRESETS[0])
}

pub fn hex(s: &str) -> Color32 {
    let v = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0);
    let a = if s.len() >= 8 { v(6) } else { 255 };
    Color32::from_rgba_unmultiplied(v(0), v(2), v(4), a)
}

fn srgb_to_lin(c: f32) -> f32 { if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
fn lin_to_srgb(c: f32) -> f32 { if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }

pub fn oklab(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (srgb_to_lin(r as f32 / 255.0), srgb_to_lin(g as f32 / 255.0), srgb_to_lin(b as f32 / 255.0));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    (
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    )
}

pub fn from_oklab(l: f32, a: f32, b: f32) -> (u8, u8, u8) {
    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    let r = 4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_;
    let g = -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_;
    let bb = -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_;
    let q = |v: f32| (lin_to_srgb(v).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    (q(r), q(g), q(bb))
}

fn lab_of(c: Color32) -> (f32, f32, f32) {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    oklab(r, g, b)
}

/// theme_engine.luau `lch`, keeping in gamut by shrinking chroma.
pub fn lch(l: f32, c: f32, h: f32, alpha: u8) -> Color32 {
    let l = l.clamp(0.0, 1.0);
    let (a, b) = (c * h.cos(), c * h.sin());
    let inside = |k: f32| {
        let (r, g, bb) = lin_rgb(l, a * k, b * k);
        r.min(g).min(bb) >= -1e-4 && r.max(g).max(bb) <= 1.0001
    };
    let mut k = 1.0;
    if !inside(1.0) {
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..18 {
            let m = (lo + hi) / 2.0;
            if inside(m) { lo = m } else { hi = m }
        }
        k = lo;
    }
    let (r, g, bb) = from_oklab(l, a * k, b * k);
    Color32::from_rgba_unmultiplied(r, g, bb, alpha)
}

fn lin_rgb(l: f32, a: f32, b: f32) -> (f32, f32, f32) {
    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    (
        4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
        -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
        -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_,
    )
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let (l1, a1, b1) = lab_of(a);
    let (l2, a2, b2) = lab_of(b);
    let (r, g, bb) = from_oklab(l1 + (l2 - l1) * t, a1 + (a2 - a1) * t, b1 + (b2 - b1) * t);
    Color32::from_rgb(r, g, bb)
}

#[derive(Clone)]
pub struct Palette(pub Vec<Color32>);

impl Palette {
    /// theme_engine.luau `E.generate` for a preset at the default intensity: every neutral of the dark palette moves to
    /// the preset's page hue and lightness, the accent and ink follow the seeds. The contrast repair pass is left out
    /// (the presets already read at 4.5:1).
    pub fn build(light: bool, tint: &str, seed: Option<Color32>) -> Palette {
        let pr = preset(tint);
        let page_seed = hex(pr.page);
        let (pl, pa, pb) = lab_of(page_seed);
        // A seed colour (the tray's swatches and picker) takes the page's and the accent's hue (`E.generate` custom).
        let (_, sa, sb) = seed.map(lab_of).unwrap_or((pl, pa, pb));
        let h = sb.atan2(sa);
        let c = (sa * sa + sb * sb).sqrt();
        let (al, aa, ab) = lab_of(seed.unwrap_or(hex(pr.accent)));
        let (ah, ac) = (ab.atan2(aa), (aa * aa + ab * ab).sqrt());
        let anchor_mode = pr.light == light && seed.is_none();
        let chroma = if seed.is_some() { c.min(0.07) } else if pr.id == "mono" { 0.0 } else { c.min(0.045) } * (0.35 + 1.3 * 0.5);
        let page_l = if anchor_mode { pl } else if light { 0.965 } else { 0.205 };
        let surface = |l: f32, a: u8| lch(l.clamp(if light { 0.82 } else { 0.14 }, if light { 0.99 } else { 0.36 }), chroma, h, a);
        let mut cols: Vec<Color32> = DARK
            .iter()
            .map(|d| {
                let base = hex(&d[..6]);
                let alpha = if d.len() >= 8 { u8::from_str_radix(&d[6..8], 16).unwrap_or(255) } else { 255 };
                let (l, a, b) = lab_of(base);
                let cc = (a * a + b * b).sqrt();
                if cc < 0.03 {
                    if l < 0.4 {
                        surface(page_l + (l - 0.20) * if light { -0.6 } else { 1.0 }, alpha)
                    } else {
                        lch(if light { (1.03 - l).clamp(0.16, 0.59) } else { l }, chroma.min(0.025), h, alpha)
                    }
                } else if light {
                    lch(if l > 0.6 { 0.47 } else { 0.95 }, cc.min(if l > 0.6 { 0.14 } else { 0.035 }), b.atan2(a), alpha)
                } else {
                    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha)
                }
            })
            .collect();
        let mut set = |c: C, v: Color32| cols[c as usize] = v;
        set(C::window, if anchor_mode { hex(pr.window) } else { surface(if light { 0.925 } else { 0.16 }, 255) });
        set(C::page, if anchor_mode { page_seed } else { surface(page_l, 255) });
        set(C::panel, surface(page_l + 0.012, 255));
        set(C::elevated, surface(page_l + 0.025, 255));
        set(C::inset, surface(page_l - 0.025, 255));
        let neutral = ac < 0.03;
        let accent_l = if light {
            if neutral { al.min(1.0 - al).clamp(0.15, 0.3) } else { al.min(0.62) }
        } else if neutral {
            al.max(1.0 - al).clamp(0.85, 0.97)
        } else {
            al.clamp(0.70, 0.88)
        };
        let accent = if anchor_mode { hex(pr.accent) } else { lch(accent_l, ac.min(0.16), ah, 255) };
        let on_accent = if light { Color32::WHITE } else { lch(0.17, ac.min(0.02), ah, 255) };
        let white = if light { Color32::BLACK } else { Color32::WHITE };
        set(C::accent, accent);
        set(C::on_accent, on_accent);
        if neutral {
            set(C::ink, accent);
            set(C::ink_hover, mix(accent, white, 0.07));
            set(C::on_ink, on_accent);
        } else {
            let ic = chroma.min(0.02);
            set(C::ink, lch(if light { 0.24 } else { 0.93 }, ic, h, 255));
            set(C::ink_hover, lch(if light { 0.30 } else { 0.98 }, ic, h, 255));
            set(C::on_ink, lch(if light { 0.985 } else { 0.18 }, chroma.min(0.01), h, 255));
        }
        let wash = |a: u8| if light { Color32::from_black_alpha(a) } else { Color32::from_white_alpha(a) };
        set(C::hover_wash, wash(0x0D));
        set(C::pressed_wash, wash(0x14));
        let el = cols[C::elevated as usize];
        cols[C::glass as usize] = Color32::from_rgba_unmultiplied(el.r(), el.g(), el.b(), 0xEB);
        let pg = cols[C::page as usize];
        cols[C::selection as usize] = mix(pg, accent, 0.2);
        for (c, hue_deg) in [(C::error, 25.0f32), (C::done, 145.0)] {
            cols[c as usize] = lch(if light { 0.45 } else { 0.80 }, 0.12, hue_deg.to_radians(), 255);
        }
        // The light board's own values for the toast and the dialog (tokens.luau lightOverrides).
        if light {
            cols[C::toast_card as usize] = Color32::WHITE;
            cols[C::dialog_wash as usize] = hex("1A1A180F");
            cols[C::dialog_wash_hover as usize] = hex("1A1A1817");
            cols[C::dialog_field as usize] = hex("1A1A180A");
        }
        // Windows' close keeps the system's red and white in every appearance.
        cols[C::window_close as usize] = hex("C42B1C");
        cols[C::on_window_close as usize] = Color32::WHITE;
        Palette(cols)
    }
    /// A private window's palette, whatever Settings › Appearance says (tokens.luau `PRIVATE`, "ask-private"): the dark
    /// palette with its neutrals turned to an iris hue (292°, chroma 0.042, strongest in the mid-tones), and a
    /// blue-violet accent for focus, selection and the private marks.
    pub fn private() -> Palette {
        let mut cols: Vec<Color32> = DARK
            .iter()
            .map(|d| {
                let base = hex(&d[..6]);
                let alpha = if d.len() >= 8 { u8::from_str_radix(&d[6..8], 16).unwrap_or(255) } else { 255 };
                let c = private_tint(base);
                Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
            })
            .collect();
        for (c, v) in [(C::line_focus, PRIVATE_ACCENT), (C::accent, PRIVATE_ACCENT), (C::on_accent, "FFFFFF"), (C::selection, "34306A"), (C::info, "AEB6F5"), (C::unread, "AEB6F5")] {
            cols[c as usize] = hex(v);
        }
        Palette(cols)
    }

    /// A preset's own seeds, for its tile in the tray: (light, window, page, accent).
    pub fn seeds_of(tint: &str) -> (bool, Color32, Color32, Color32) {
        let p = preset(tint);
        (p.light, hex(p.window), hex(p.page), hex(p.accent))
    }

    pub fn lerp(a: &Palette, b: &Palette, t: f32) -> Palette {
        Palette(a.0.iter().zip(&b.0).map(|(x, y)| lerp_color(*x, *y, t)).collect())
    }
}

impl std::ops::Index<C> for Palette {
    type Output = Color32;
    fn index(&self, c: C) -> &Color32 { &self.0[c as usize] }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let a = a.to_srgba_unmultiplied();
    let b = b.to_srgba_unmultiplied();
    let m = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(0), m(1), m(2), m(3))
}

pub fn fade(c: Color32, k: f32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * k.clamp(0.0, 1.0)).round() as u8)
}

/// Tab-group colours (tokens.luau `T.swatches`).
/// A space's colours, as Settings › Spaces offers them: grey, sand, orange, pink, violet, blue, teal, green.
pub const SPACE_COLORS: &[&str] = &["A3A199", "D9B77E", "E0906B", "E07FA0", "A88BF0", "6FA3EC", "5CC4B0", "8CC56B"];
/// The icons a space may take.
pub const SPACE_ICONS: &[&str] = &[
    "briefcase", "house", "flask-conical", "book-open", "code", "palette", "plane",
    "heart", "graduation-cap", "shopping-cart", "music", "device-gamepad-2", "globe", "star",
    "plant", "coffee", "camera", "sparkles", "rocket", "bulb", "chart-bar",
    "paw", "ball-football", "map-pin", "users", "device-tv", "sun", "moon",
];
pub const SWATCHES: &[&str] = &["A3A199", "E9A696", "E6B887", "E5CB89", "BDC9AB", "A8BFC4", "A7B0EF", "C9A6D3"];

// Sizes (tokens.luau T.size, navbar/model.luau compact metrics, sidebar/init.luau).
pub mod size {
    pub const ICON_BUTTON: f32 = 28.0;
    pub const ROW: f32 = 28.0;
    pub const MENU_ROW: f32 = 30.0;
    pub const MENU_HEADER: f32 = 24.0;
    pub const MENU_SEP: f32 = 9.0;
    pub const MENU_PAD: f32 = 4.0;
    pub const MENU_W: f32 = 248.0;
    pub const SUBMENU_W: f32 = 220.0;
    pub const TOOLTIP: f32 = 26.0;
    pub const BAR_FIELD: f32 = 28.0;
    pub const BAR_BUTTON: f32 = 26.0;
    pub const SIDEBAR: f32 = 240.0;
    pub const STRIP: f32 = 36.0; // windows controls fill the strip: always the compact one
    pub const BAR: f32 = 36.0; // compact padding
    pub const FLOAT_BAR: f32 = 40.0;
    pub const GUTTER: f32 = 4.0;
    pub const CONTROL_W: f32 = 46.0;
}

pub mod radius {
    pub const XS: u8 = 4;
    pub const SM: u8 = 6;
    pub const CONTROL: u8 = 7;
    pub const MD: u8 = 8;
    pub const LG: u8 = 10;
    pub const XL: u8 = 12;
}

// Type roles (points).
pub mod ty {
    pub const BODY: f32 = 12.5;
    pub const FIELD: f32 = 13.0;
    pub const LABEL: f32 = 12.0;
    pub const SMALL: f32 = 11.5;
    pub const NOTE: f32 = 11.0;
    pub const SECTION: f32 = 10.0;
    pub const KEYS: f32 = 10.5;
    pub const TITLE: f32 = 13.5;
    pub const HEADING: f32 = 15.0;
    pub const LEAD: f32 = 16.0;
    pub const PAGE_TITLE: f32 = 22.0;
    pub const DISPLAY: f32 = 20.0;
}

// Motion in ms (tokens.luau T.motion).
pub mod motion {
    pub const FAST: f32 = 90.0;
    pub const BASE: f32 = 140.0;
    pub const MEDIUM: f32 = 200.0;
    pub const EXIT: f32 = 100.0;
    pub const SLIDE: f32 = 160.0;
    pub const HOVER_OPEN: f32 = 120.0;
    pub const TOOLTIP_DELAY: f32 = 500.0;
    pub const TOOLTIP_ENTER: f32 = 120.0;
    pub const TOOLTIP_WARM: f32 = 800.0;
    pub const THEME: f32 = 240.0;
    pub const PRESS_SCALE: f32 = 0.94;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_palette_tints_the_neutrals_violet() {
        let p = Palette::private();
        let page = p.0[C::page as usize];
        assert!(page.b() > page.g(), "a violet-black page: {page:?}");
        assert_eq!(p.0[C::accent as usize], hex("6E7CF7"));
        // White washes stay white: no chroma at the ends.
        assert_eq!(p.0[C::hover_wash as usize], Color32::from_rgba_unmultiplied(255, 255, 255, 0x0D));
    }
}
