//! The new tab's swoop (features/newtab/swoop.luau, newtab-flow-swoop.glsl): one band of wind crossing the page as a
//! new tab arrives, parting around the content in the middle and closing behind it, then gone. The original is a
//! fragment shader over 2-point cells; this runs the same field on the CPU, cell by cell, and paints the cells that
//! are on as one mesh. Only the cells inside the band and outside the quiet middle take the noise, as there.
use eframe::egui::{epaint::Mesh, Color32, Painter, Rect, Shape, Vec2};

/// How long it takes to cross, in seconds (`M.MS`).
pub const SECONDS: f32 = 2.0;
/// The cell, in points: the original's is 2; 3 keeps a debug build's frame short.
const CELL: f32 = 3.0;
const SEED: f32 = 41.0;
const DENSITY: f32 = 0.5;

fn fract(x: f32) -> f32 { x - x.floor() }
fn ss(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn bayer2(x: f32, y: f32) -> f32 {
    let (mx, my) = (x.floor() - 2.0 * (x.floor() / 2.0).floor(), y.floor() - 2.0 * (y.floor() / 2.0).floor());
    fract(mx * 0.5 + my * my * 0.75)
}
fn bayer4(x: f32, y: f32) -> f32 { bayer2(0.5 * x, 0.5 * y) * 0.25 + bayer2(x, y) }
fn bayer8(x: f32, y: f32) -> f32 { bayer4(0.5 * x, 0.5 * y) * 0.25 + bayer2(x, y) }
fn hash(x: f32, y: f32) -> f32 {
    let (mut px, mut py) = (fract(x * 123.34), fract(y * 456.21));
    let d = px * (px + 45.32) + py * (py + 45.32);
    px += d;
    py += d;
    fract(px * py)
}
fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (jx, jy) = (ix + 1.0, iy + 1.0);
    let a = hash(ix, iy) + (hash(jx, iy) - hash(ix, iy)) * ux;
    let b = hash(ix, jy) + (hash(jx, jy) - hash(ix, jy)) * ux;
    a + (b - a) * uy
}
fn fbm(x: f32, y: f32) -> f32 {
    let (mut x, mut y, mut v, mut a) = (x, y, 0.0, 0.5);
    for _ in 0..3 {
        v += a * noise(x, y);
        x = x * 2.03 + 1.7;
        y = y * 2.03 + 9.2;
        a *= 0.5;
    }
    v / 0.875
}

/// How much of a cell is on (0 to 1) and how far its ink goes from `ink` to `crest`, at `progress` (0 to 1).
fn cell(id: (f32, f32), size: Vec2, progress: f32) -> Option<(f32, f32)> {
    let uv = ((id.0 + 0.5) * CELL / size.x, (id.1 + 0.5) * CELL / size.y);
    let aspect = size.x / size.y;
    let q = ((uv.0 - 0.5) * aspect / 0.46, (uv.1 - 0.5) / 0.36);
    let r2 = (q.0 * q.0 + q.1 * q.1).max(0.0001);
    if r2 <= 1.0 {
        return None;
    }
    // easeInOutCubic entered part way along: already moving as the tab opens, settling as it leaves.
    let t0 = 0.18;
    let c0 = 4.0 * t0 * t0 * t0;
    let t = t0 + (1.0 - t0) * progress;
    let c = if t >= 0.5 { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 } else { 4.0 * t * t * t };
    let e = (c - c0) / (1.0 - c0);
    let half_page = 0.5 * aspect / 0.46;
    let (band, edge) = (1.1, 1.0);
    let begin_at = half_page - 0.25 + band + edge;
    let end_at = half_page + 0.34 + band + edge + 0.5;
    let centre = -begin_at + (begin_at + end_at) * e;
    let a = (-14.0f32).to_radians();
    let f = (a.cos() * q.0 - a.sin() * q.1, a.sin() * q.0 + a.cos() * q.1);
    if (f.0 - centre).abs() > band + edge + 0.5 {
        return None;
    }
    let phi = f.0 * (1.0 + 1.0 / r2);
    let mut psi = f.1 * (1.0 - 1.0 / r2);
    psi += (noise(phi * 0.5 + SEED, psi * 0.9 + SEED) - 0.5) * 0.35;
    let s = phi - centre;
    let wisps = ss(0.42, 0.78, fbm(s * 0.6 + SEED, psi * 12.0 + SEED));
    if wisps <= 0.0 {
        return None;
    }
    let clumps = ss(0.3, 0.68, fbm(s * 0.35 + SEED + 17.0, psi * 1.4 + SEED + 17.0));
    let quiet = ss(1.0, 1.55, r2.sqrt());
    let body = wisps * clumps;
    let lag = noise(psi * 2.4 + SEED, SEED * 0.5) - 0.5;
    let filled = 1.0 - ss(centre + band + lag, centre + band + edge + lag, f.0);
    let cleared = ss(centre - band - edge + lag, centre - band + lag, f.0);
    let level = body * quiet * filled * cleared * DENSITY;
    let threshold = bayer8(id.0, id.1) + 0.5 / 64.0;
    let on = ss(threshold, threshold + 0.03, level);
    (on > 0.0).then(|| (on, ss(0.35, 0.9, body)))
}

/// Paints the swoop over `rect` at `progress` (0 to 1; nothing at 1), its cells from `ink` to `crest`.
/// The swoop as a picture for the zgx shell (`host:nt_swoop`), a pixel a point over a page of `size` points: each
/// cell a `CELL`-pixel square, so it stays crisp without nearest filtering.
#[allow(dead_code)]
pub fn grid_rgba(size: Vec2, progress: f32, ink: Color32, crest: Color32) -> (u32, u32, Vec<u8>) {
    let (w, h) = (size.x.ceil().max(1.0) as u32, size.y.ceil().max(1.0) as u32);
    let mut buf = vec![0u8; (w * h * 4) as usize];
    if (0.0..1.0).contains(&progress) {
        let c = CELL as u32;
        for y in 0..h.div_ceil(c) {
            for x in 0..w.div_ceil(c) {
                let Some((on, mix)) = cell((x as f32, y as f32), size, progress) else { continue };
                let [r, g, b, a] = crate::theme::lerp_color(ink, crest, mix).to_srgba_unmultiplied();
                let px = [r, g, b, (a as f32 * on) as u8];
                for yy in y * c..((y + 1) * c).min(h) {
                    let row = (yy * w) as usize;
                    for xx in x * c..((x + 1) * c).min(w) {
                        let i = (row + xx as usize) * 4;
                        buf[i..i + 4].copy_from_slice(&px);
                    }
                }
            }
        }
    }
    (w, h, buf)
}

pub fn paint(p: &Painter, rect: Rect, progress: f32, ink: Color32, crest: Color32) {
    if !(0.0..1.0).contains(&progress) {
        return;
    }
    let size = rect.size();
    let mut mesh = Mesh::default();
    let (cols, rows) = ((size.x / CELL).ceil() as i32, (size.y / CELL).ceil() as i32);
    for y in 0..rows {
        for x in 0..cols {
            let Some((on, mix)) = cell((x as f32, y as f32), size, progress) else { continue };
            let c = crate::theme::lerp_color(ink, crest, mix);
            let min = rect.min + Vec2::new(x as f32 * CELL, y as f32 * CELL);
            mesh.add_colored_rect(Rect::from_min_size(min, Vec2::splat(CELL)).intersect(rect), crate::theme::fade(c, on));
        }
    }
    if !mesh.is_empty() {
        p.add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_band_crosses_and_leaves_the_middle_quiet() {
        let size = Vec2::new(1200.0, 800.0);
        let lit = |progress: f32| {
            let mut n = 0;
            for y in 0..(800 / 3) {
                for x in 0..(1200 / 3) {
                    n += cell((x as f32, y as f32), size, progress).is_some() as usize;
                }
            }
            n
        };
        assert!(lit(0.45) > 200, "the wind shows mid-way");
        assert_eq!(lit(0.999), 0, "and has left by the end");
        // The middle, where the content sits, stays clear.
        assert!(cell((200.0, 133.0), size, 0.5).is_none());
    }
}
