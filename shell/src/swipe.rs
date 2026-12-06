//! A theme change carried across the window by a distortion wave (kit/theme_swipe.luau): the window is pictured as it
//! last showed, the new palette applies at once under that picture, and the picture, drawn over everything, goes out
//! through the wave (swipe.glsl, Libraries.dev's Distortion Waves, MIT). Reduce motion fades it out in 150 ms instead.
//! shortcut: pages are CEF windows over ours, so the wave passes under them; Ask pictures the page too.
use crate::anim::Ease;
use eframe::egui::{self, Color32, Rect, TextureHandle};
use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use std::sync::Arc;

const DURATION: f32 = 2.19;
const TRAVEL: f32 = 2.28;
const LINGER: f32 = -0.35;
const RIM_FADE: f32 = 2.0;
const HAIR_LINGER: f32 = 0.47;
const HAIR_FADE: f32 = 2.0;
const FADE: f32 = 0.15;
const TRAVEL_EASE: Ease = Ease::Bezier(0.22, 1.0, 0.36, 1.0);
const WIPE_EASE: Ease = Ease::Bezier(0.42, 0.0, 0.58, 1.0);
/// What marks our own screenshot among egui's.
pub const TAG: &str = "theme_swipe";

pub struct Gpu {
    program: glow::Program,
    vao: glow::VertexArray,
}

/// The wave's program, built once with the window's GL context; None (the change then fades) where it won't build.
pub fn init(gl: &glow::Context) -> Option<Arc<Gpu>> {
    let es = matches!(egui_glow::ShaderVersion::get(gl), egui_glow::ShaderVersion::Es100 | egui_glow::ShaderVersion::Es300);
    let head = if es { "#version 300 es\nprecision highp float;\nprecision highp int;\n" } else { "#version 330\n" };
    let vs = format!("{head}const vec2 V[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));\nvoid main() {{ gl_Position = vec4(V[gl_VertexID], 0.0, 1.0); }}\n");
    let fs = format!("{head}{}", include_str!("swipe.glsl"));
    unsafe {
        let program = gl.create_program().ok()?;
        let mut shaders = vec![];
        for (kind, src) in [(glow::VERTEX_SHADER, vs.as_str()), (glow::FRAGMENT_SHADER, fs.as_str())] {
            let s = gl.create_shader(kind).ok()?;
            gl.shader_source(s, src);
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                eprintln!("theme swipe: {}", gl.get_shader_info_log(s));
                return None;
            }
            gl.attach_shader(program, s);
            shaders.push(s);
        }
        gl.link_program(program);
        let ok = gl.get_program_link_status(program);
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        if !ok {
            eprintln!("theme swipe: {}", gl.get_program_info_log(program));
            return None;
        }
        let vao = gl.create_vertex_array().ok()?;
        Some(Arc::new(Gpu { program, vao }))
    }
}

pub struct Swipe {
    tex: TextureHandle,
    at: f64,
    /// The control's middle and half its size, in points (x below 0: from the left edge's middle).
    origin: [f32; 4],
    accent: [f32; 3],
    fade: bool,
}

/// A colour as OKLab, for the palette's lean toward the theme's accent.
fn oklab(c: Color32) -> [f32; 3] {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (lin(c.r()), lin(c.g()), lin(c.b()));
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s, 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s]
}

impl Swipe {
    /// The window's picture (`image`, as egui read it back) over the new theme, the wave from `origin`.
    pub fn new(ctx: &egui::Context, image: &egui::ColorImage, origin: Option<Rect>, accent: Color32, now: f64, fade: bool) -> Self {
        let mut img = image.clone();
        // The window is opaque: what was read back is too.
        img.pixels.iter_mut().for_each(|p| *p = Color32::from_rgb(p.r(), p.g(), p.b()));
        let tex = ctx.load_texture(TAG, img, egui::TextureOptions::LINEAR);
        let origin = origin.map_or([-1.0, -1.0, 0.0, 0.0], |r| [r.center().x, r.center().y, r.width() / 2.0, r.height() / 2.0]);
        Swipe { tex, at: now, origin, accent: oklab(accent), fade }
    }

    /// Draws it over everything; false once it's done.
    pub fn draw(&self, ctx: &egui::Context, gpu: Option<&Arc<Gpu>>, now: f64) -> bool {
        let screen = ctx.viewport_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Debug, egui::Id::new(TAG)));
        let since = (now - self.at) as f32;
        let gpu = match gpu {
            Some(g) if !self.fade => g.clone(),
            _ => {
                let k = since / FADE;
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                painter.image(self.tex.id(), screen, uv, Color32::WHITE.gamma_multiply(1.0 - k.clamp(0.0, 1.0)));
                return k < 1.0;
            }
        };
        let done = (since / DURATION).clamp(0.0, 1.0);
        let elapsed = done * DURATION;
        let params: [f32; 16] = [
            done,
            TRAVEL_EASE.at(elapsed / TRAVEL, TRAVEL),
            WIPE_EASE.at((elapsed - LINGER) / RIM_FADE, RIM_FADE),
            WIPE_EASE.at((elapsed - LINGER - HAIR_LINGER) / HAIR_FADE, HAIR_FADE),
            self.origin[0], self.origin[1], self.origin[2], self.origin[3],
            self.accent[0], self.accent[1], self.accent[2], 0.001,
            0.0, 0.0, 0.0, 0.0,
        ];
        let tex = self.tex.id();
        let cb = egui_glow::CallbackFn::new(move |info, p| {
            let Some(t) = p.texture(tex) else { return };
            let gl = p.gl();
            let [w, h] = info.screen_size_px;
            let ppp = info.pixels_per_point;
            unsafe {
                gl.use_program(Some(gpu.program));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                let at = |n: &str| gl.get_uniform_location(gpu.program, n);
                gl.uniform_1_i32(at("u_tex").as_ref(), 0);
                gl.uniform_4_f32_slice(at("u_params").as_ref(), &params);
                gl.uniform_2_f32(at("u_size").as_ref(), w as f32 / ppp, h as f32 / ppp);
                gl.uniform_1_f32(at("u_ppp").as_ref(), ppp);
                gl.uniform_2_f32(at("u_screen").as_ref(), w as f32, h as f32);
                gl.bind_vertex_array(Some(gpu.vao));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                gl.bind_vertex_array(None);
            }
        });
        painter.add(egui::PaintCallback { rect: screen, callback: Arc::new(cb) });
        done < 1.0
    }
}

#[test]
fn the_accent_leans_from_its_own_oklab() {
    let [l, a, b] = oklab(Color32::WHITE);
    assert!((l - 1.0).abs() < 1e-3 && a.abs() < 1e-3 && b.abs() < 1e-3);
    let [_, a, _] = oklab(Color32::from_rgb(255, 0, 0));
    assert!(a > 0.2);
}
