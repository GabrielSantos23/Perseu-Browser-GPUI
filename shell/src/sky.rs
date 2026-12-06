//! The sky behind setup's first and last steps (Ask's features/welcome/sky.luau): an eclipse, a dark planet lit from
//! behind with its rim bright where the light meets it, on a dithered starfield and nebula. Ask runs it as a shader at
//! 12 fps; here it is the same arithmetic run once per stage on the CPU, at its 2-point cells, into a picture drawn
//! with nearest filtering so the dither stays crisp. No drifting clouds; the splash's entrance is a run of pictures
//! at the entrance's steps (`render_at`), played at the shader's 12 fps.
use eframe::egui::{Color32, ColorImage};

type V2 = (f32, f32);

const INK: [f32; 3] = [0.929, 0.922, 0.898];
const PLANET: [f32; 3] = [0.7255, 0.7137, 0.6745];
const GLOW: [f32; 3] = [0.9569, 0.9490, 0.9255];
const BODY: [f32; 3] = [0.0510, 0.0510, 0.0471];
const MID: f32 = 0.38;
const CURVE: f32 = 1.3;
const SCALE: f32 = 2.4;
const SEED: f32 = 21.0;
const LIFE: f32 = 7.0;
const DECAY: f32 = 3.5;
const QNOISE: f32 = 0.14;
const QSOFT: f32 = 0.14;
const TFADE: f32 = 0.18;
const DAWN: f32 = 0.6;
const PSCALE: f32 = 1.4;
const LIGHTS: f32 = 0.7;
const BQ: f32 = 0.9;
const HALO: f32 = 0.45;
const LZ: f32 = 0.85;
/// The points one cell covers (Ask's `PIXEL`).
pub const CELL: f32 = 2.0;
/// The moment the clouds and stars are frozen at.
const T: f32 = 20.0;
/// The splash's entrance (sky.luau `M.ENTER_MS`) and its frames, at the shader's 12 fps.
pub const ENTER_S: f32 = 2.4;
pub const ENTER_FRAMES: usize = 29;

/// A stage's numbers (sky.luau `M.STAGES`): the planet's centre (shares of the window), its radius (share of half the
/// short side), the light's angle, nebula and star density, and the quiet zone that keeps the copy readable (points
/// from the middle, half sizes in points).
pub struct Stage {
    pub pcx: f32,
    pub pcy: f32,
    pub pr: f32,
    pub angle: f32,
    pub neb: f32,
    pub stars: f32,
    pub quiet: f32,
    pub qx: f32,
    pub qy: f32,
    pub qw: f32,
    pub qh: f32,
}

pub const SPLASH: Stage = Stage { pcx: 0.5, pcy: 0.5, pr: 0.9, angle: 300.0, neb: 0.42, stars: 0.5, quiet: 0.9, qx: 0.0, qy: 0.0, qw: 229.0, qh: 128.0 };
pub const READY: Stage = Stage { pcx: 0.873, pcy: 0.51, pr: 0.76, angle: 200.0, neb: 0.34, stars: 0.4, quiet: 0.9, qx: -176.0, qy: 12.0, qw: 194.0, qh: 290.0 };

fn fract(x: f32) -> f32 { x - x.floor() }
fn ss(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn powf(x: f32, y: f32) -> f32 { x.max(0.000001).powf(y) }
fn add(a: V2, b: V2) -> V2 { (a.0 + b.0, a.1 + b.1) }
fn mul(a: V2, k: f32) -> V2 { (a.0 * k, a.1 * k) }
fn len(a: V2) -> f32 { (a.0 * a.0 + a.1 * a.1).sqrt() }

fn bayer2(a: V2) -> f32 {
    let b = (a.0.floor(), a.1.floor());
    fract(b.0 * 0.5 + b.1 * b.1 * 0.75)
}
fn bayer4(a: V2) -> f32 { bayer2(mul(a, 0.5)) * 0.25 + bayer2(a) }
fn bayer8(a: V2) -> f32 { bayer4(mul(a, 0.5)) * 0.25 + bayer2(a) }
fn hash(q: V2) -> f32 {
    let mut p = (fract(q.0 * 123.34), fract(q.1 * 456.21));
    let d = p.0 * (p.0 + 45.32) + p.1 * (p.1 + 45.32);
    p = (p.0 + d, p.1 + d);
    fract(p.0 * p.1)
}
fn noise(p: V2) -> f32 {
    let i = (p.0.floor(), p.1.floor());
    let f = (fract(p.0), fract(p.1));
    let u = (f.0 * f.0 * (3.0 - 2.0 * f.0), f.1 * f.1 * (3.0 - 2.0 * f.1));
    let a = hash(i);
    let b = hash((i.0 + 1.0, i.1));
    let c = hash((i.0, i.1 + 1.0));
    let d = hash((i.0 + 1.0, i.1 + 1.0));
    let ab = a + (b - a) * u.0;
    let cd = c + (d - c) * u.0;
    ab + (cd - ab) * u.1
}
fn fbm(q: V2) -> f32 {
    let (mut p, mut v, mut a) = (q, 0.0, 0.5);
    for _ in 0..5 {
        v += a * noise(p);
        p = add(mul(p, 2.03), (1.7, 9.2));
        a *= 0.5;
    }
    v
}
fn ridged(q: V2) -> f32 {
    let (mut p, mut v, mut a) = (q, 0.0, 0.5);
    for _ in 0..4 {
        let n = 1.0 - (noise(p) * 2.0 - 1.0).abs();
        v += a * n * n;
        p = add(mul(p, 2.11), (3.1, 1.3));
        a *= 0.5;
    }
    v
}
fn edge(uv: V2, aspect: f32) -> f32 {
    let p = add((uv.0 * aspect * 3.2, uv.1 * 3.2), (SEED * 0.7, SEED * 0.7));
    let w = (fbm(add(p, (T * 0.03, 0.0))), fbm(add(p, (4.1, 7.3 - T * 0.025))));
    fbm(add(mul(p, 1.4), mul(w, 1.8))) - 0.5
}
fn quiet(uv: V2, en: f32, zone: [f32; 4], soft: f32) -> f32 {
    let d = ((uv.0 - zone[0]) / zone[2].max(0.001), (uv.1 - zone[1]) / zone[3].max(0.001));
    let r = powf(powf(d.0.abs(), 3.0) + powf(d.1.abs(), 3.0), 1.0 / 3.0);
    let sd = (r - 1.0) * zone[3] + en * QNOISE * 2.0;
    1.0 - ss(-soft * 0.35, soft, sd)
}
fn nebula(uv: V2, aspect: f32, density: f32) -> f32 {
    if density <= 0.0 {
        return 0.0;
    }
    let p = add((uv.0 * aspect * SCALE, uv.1 * SCALE), (SEED + T * 0.035, SEED - T * 0.012));
    let q = (fbm(add(p, (T * 0.05, T * 0.05))), fbm(add(p, (5.2 - T * 0.04, 1.3 - T * 0.04))));
    let p3 = add(p, mul(q, 3.0));
    let r = (fbm(add(p3, (1.7, 9.2))), fbm(add(p3, (8.3, 2.8))));
    let n = fbm(add(p, mul(r, 2.5)));
    let cloud = powf(ss(0.3, 0.85, n), CURVE);
    let fil = powf(ridged(add(mul(p, 1.6), mul(r, 2.0))), 3.0);
    density * (cloud + 0.55 * fil * ss(0.25, 0.6, n))
}
fn flare(h1: f32, h2: f32) -> f32 {
    let period = LIFE * (0.6 + 0.8 * h1);
    let x = fract(T / period + h2);
    ss(0.0, 0.035, x) * (-x * DECAY).exp()
}
fn star(id: V2, density: f32) -> f32 {
    let mut a = 0.0;
    if density <= 0.0 {
        return a;
    }
    if hash(add(id, (SEED * 3.7, SEED * 3.7))) > 1.0 - 0.004 * density {
        let kind = hash(add(mul(id, 1.71), (4.0, 4.0)));
        let h = hash(add(mul(id, 2.33), (9.0, 9.0)));
        a = if kind < 0.4 { 0.55 + 0.25 * (0.5 + 0.5 * (T * 0.7 + h * 40.0).sin()) } else { flare(h, kind * 7.0) };
    }
    let bid = ((id.0 / 2.0).floor(), (id.1 / 2.0).floor());
    if hash(add(bid, (SEED, SEED))) > 1.0 - 0.0035 * density {
        let kind = hash(add(mul(bid, 1.37), (2.0, 2.0)));
        let h = hash(add(mul(bid, 3.11), (5.0, 5.0)));
        a = f32::max(a, if kind < 0.5 { 0.8 + 0.2 * (T * 0.5 + h * 30.0).sin() } else { flare(h, kind * 5.0) });
    }
    a.clamp(0.0, 1.0)
}

#[derive(Default)]
struct Form {
    body: bool,
    v: f32,
    share: f32,
    glow: f32,
    bloom: f32,
    lights: f32,
}

/// The planet (a sphere: sky.luau's `sk_form` with no box) at a cell. p: from its centre in units of half the short
/// side; r: its radius; deg: the light's angle.
fn form(p: V2, r: f32, deg: f32, id: V2, pto: f32) -> Form {
    let mut o = Form::default();
    let a = deg.to_radians();
    let ld = (a.cos(), a.sin());
    let ll = (ld.0 * ld.0 + ld.1 * ld.1 + LZ * LZ).sqrt();
    let l = (ld.0 / ll, ld.1 / ll, -LZ / ll);
    let hot = mul(ld, r);
    let d = len(p);
    let sd = d - r;
    let nd = if d > 0.0 { mul(p, 1.0 / d) } else { (0.0, 1.0) };
    let face = (nd.0 * ld.0 + nd.1 * ld.1).max(0.0);
    let fl = len((p.0 - hot.0, p.1 - hot.1));
    o.bloom = pto * DAWN * ((-fl / 0.03).exp() * 1.2 + (-fl / 0.22).exp() * 0.35) * (1.0 + 0.06 * (T * 0.9).sin());
    if sd >= 0.0 {
        o.glow = pto * (-sd * 22.0).exp() * (HALO + 0.9 * face * face * face);
        return o;
    }
    o.body = true;
    let b = r.max(0.0001);
    let k = (-sd / b).clamp(0.0, 1.0);
    let nxy = mul(nd, 1.0 - k);
    let nz = (1.0 - (nxy.0 * nxy.0 + nxy.1 * nxy.1)).max(0.0).sqrt();
    let lam = nxy.0 * l.0 + nxy.1 * l.1 + nz * l.2;
    let c = mul(p, 1.0 / b);
    let rot = (262.0 - deg).to_radians();
    let turned = (rot.cos() * c.0 - rot.sin() * c.1, rot.sin() * c.0 + rot.cos() * c.1);
    let sp = add(mul(turned, PSCALE / (nz + 0.3)), (SEED + T * 0.05, SEED));
    let surf = if lam > 0.0 && pto > 0.0 { lam * (0.4 + 0.8 * ss(0.45, 0.8, fbm((sp.0, sp.1 * 2.5)))) } else { 0.0 };
    let x2 = (1.0 - nz) * (1.0 - nz);
    let atmo = x2 * x2 * (HALO * 0.75 + 1.3 * face * face);
    o.v = pto * (surf + atmo);
    o.share = x2 * x2 * x2 * 1.6;
    let lh = hash(add(id, (SEED, SEED)));
    if lh > 0.985 && pto > 0.0 {
        let land = ss(0.5, 0.65, fbm(add(mul(sp, 1.5), (9.0, 9.0)))) * ss(0.0, -0.3, lam);
        o.lights = pto * LIGHTS * land * 0.9 * flare(hash(mul(id, 1.9)), lh * 13.0);
    }
    o
}

/// One cell's colour, premultiplied (sky.luau `sk_compose`).
fn compose(f: &Form, v: f32, share: f32, id: V2, star: f32, qm: f32) -> [f32; 4] {
    let tt = v.clamp(0.0, 1.0);
    let s2 = tt * 2.0;
    let step = if fract(s2) >= bayer8(id) + 0.5 / 64.0 { 1.0 } else { 0.0 };
    let level = if tt >= 1.0 { 1.0 } else { (s2.floor() + step) * 0.5 };
    let tinted = share > hash(add(mul(id, 0.731), (11.3, 4.7)));
    let ink = if tinted { GLOW } else if f.body { PLANET } else { INK };
    let mut pm = if level >= 0.75 {
        [ink[0], ink[1], ink[2], 1.0]
    } else if level >= 0.25 {
        [ink[0] * MID * MID, ink[1] * MID * MID, ink[2] * MID * MID, MID]
    } else {
        [0.0; 4]
    };
    let over = |pm: [f32; 4], c: [f32; 3], a: f32| [c[0] * a + pm[0] * (1.0 - a), c[1] * a + pm[1] * (1.0 - a), c[2] * a + pm[2] * (1.0 - a), a + pm[3] * (1.0 - a)];
    if f.body {
        let k = 1.0 - pm[3];
        pm = [pm[0] + BODY[0] * k, pm[1] + BODY[1] * k, pm[2] + BODY[2] * k, pm[3] + k];
        pm = over(pm, GLOW, f.lights * (1.0 - qm));
    } else {
        pm = over(pm, INK, star * (1.0 - qm));
    }
    pm
}

/// The stage drawn over `ground` at a window of `w` × `h` points: one pixel a cell.
pub fn render(s: &Stage, w: f32, h: f32, ground: Color32) -> ColorImage { render_at(s, w, h, ground, 1.0) }

/// The stage at a step `e` of the splash's entrance (sky.luau's fill, 0 nothing to 1 settled): a star comes up where
/// the light will meet the planet, opens into a ring around it as the planet grows out of the dark, and the sky
/// condenses after.
pub fn render_at(s: &Stage, w: f32, h: f32, ground: Color32, e: f32) -> ColorImage {
    let e = e.clamp(0.0, 1.0);
    let open = ss(0.06, 0.62, e);
    let light = ss(0.1, 0.55, e);
    let flaring = ss(0.0, 0.1, e) * (1.0 - ss(0.3, 0.72, e));
    let sky = ss(0.4, 1.0, e);
    let radius = (s.pr * open).max(0.0001);
    let a = s.angle.to_radians();
    let ld = (a.cos(), a.sin());
    let (cw, ch) = ((w / CELL).ceil() as usize, (h / CELL).ceil() as usize);
    let (rx, ry) = (w.max(1.0), h.max(1.0));
    let aspect = rx / ry;
    let zone = [0.5 + s.qx / rx, 0.5 + s.qy / ry, s.qw / rx, s.qh / ry];
    let unit = 0.5 * rx.min(ry);
    let g = [ground.r() as f32 / 255.0, ground.g() as f32 / 255.0, ground.b() as f32 / 255.0];
    let mut px = Vec::with_capacity(cw * ch);
    for iy in 0..ch {
        for ix in 0..cw {
            let id = (ix as f32, iy as f32);
            let at = ((id.0 + 0.5) * CELL, (id.1 + 0.5) * CELL);
            let uv = (at.0 / rx, at.1 / ry);
            let en = edge(uv, aspect);
            let mut qm = s.quiet * quiet(uv, en, zone, QSOFT);
            // The top fade keeps the title bar clear.
            qm = qm.max(1.0 - ss(TFADE * 0.2, TFADE * 1.2, uv.1 + en * QNOISE));
            let p = ((at.0 - s.pcx * rx) / unit, (at.1 - s.pcy * ry) / unit);
            let f = form(p, radius, s.angle, id, light);
            let (v, share) = if f.body {
                let calm = 1.0 - qm * BQ;
                let over = f.bloom * calm;
                let v = f.v * calm + over;
                (v, (f.share + over / v.max(0.001)).clamp(0.0, 1.0))
            } else {
                let gv = (f.glow + f.bloom) * (1.0 - qm);
                let v = (nebula(uv, aspect, s.neb * sky) - qm * 0.35).max(0.0) * (1.0 - qm * 0.75) + gv;
                (v, gv / v.max(0.001))
            };
            let mut pm = compose(&f, v, share, id, star(id, s.stars * sky), qm);
            // The star rides the ring as it opens.
            if flaring > 0.0 {
                let fl = len((p.0 - ld.0 * radius, p.1 - ld.1 * radius));
                let a = (flaring * ((-fl / 0.035).exp() * 1.1 + (-fl / 0.32).exp() * 0.3)).clamp(0.0, 1.0);
                pm = [GLOW[0] * a + pm[0] * (1.0 - a), GLOW[1] * a + pm[1] * (1.0 - a), GLOW[2] * a + pm[2] * (1.0 - a), a + pm[3] * (1.0 - a)];
            }
            let c = |i: usize| ((pm[i] + g[i] * (1.0 - pm[3])).clamp(0.0, 1.0) * 255.0).round() as u8;
            px.push(Color32::from_rgb(c(0), c(1), c(2)));
        }
    }
    ColorImage::new([cw, ch], px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_planet_is_dark_and_its_rim_lit() {
        let ground = Color32::from_rgb(10, 10, 9);
        let img = render(&SPLASH, 880.0, 580.0, ground);
        assert_eq!(img.size, [440, 290]);
        // The middle of the planet is its dark body; somewhere it is lit well above the ground.
        let mid = img.pixels[145 * 440 + 220];
        assert!(mid.r() < 40, "{mid:?}");
        assert!(img.pixels.iter().any(|c| c.r() > 150));
    }

    #[test]
    fn the_entrance_starts_dark_flares_then_settles() {
        let ground = Color32::from_rgb(10, 10, 9);
        let lit = |img: &ColorImage| img.pixels.iter().filter(|c| c.r() > 60).count();
        let [start, star, done] = [0.0, 0.15, 1.0].map(|e| render_at(&SPLASH, 880.0, 580.0, ground, e));
        assert_eq!(lit(&start), 0, "nothing at the start");
        assert!(lit(&star) > 0, "the star is up");
        assert_eq!(done.pixels, render(&SPLASH, 880.0, 580.0, ground).pixels);
    }
}

