//! The new tab's mark, Perseus' winged helmet in dots, drawn as a picture.
use egui::Color32;

/// The new tab's mark as a picture for the zgx shell (ui/newtab.luau shows it as `host:nt_mark`): dots, the figure of
/// the logo, light and entrance (`orb_k` 0 to 1), in a 150-point square at `scale` pixels a point. On a light
/// page (`light`) the dark dots are fainter to the eye than light ones on dark: they come out bigger and denser.
pub fn mark_rgba(t: f32, orb_k: f32, ink: Color32, scale: f32, light: bool) -> (u32, u32, Vec<u8>) {
    let (a_k, r_k) = if light { (1.5, 1.2) } else { (1.0, 1.0) };
    let side = (150.0 * scale).round() as u32;
    let mut px_buf = vec![0u8; (side * side * 4) as usize];
    let [ir, ig, ib, ia] = ink.to_srgba_unmultiplied();
    let soft = 1.0 - orb_k;
    let (rad, step, mask) = (70.0f32, 3.0f32, mark_mask());
    let (lx, ly) = ((t * 0.35).cos(), (t * 0.35).sin());
    let mut yy = -rad;
    while yy <= rad {
        let row = ((yy + rad) / step) as i32;
        let off = if row % 2 == 0 { 0.0 } else { step / 2.0 };
        let mut xx = -rad;
        while xx <= rad {
            let (px, py) = (xx + off, yy);
            let (u, v) = (px / rad * 0.5 + 0.5, py / rad * 0.5 + 0.5);
            let m = if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) { mask[(v * (MASK - 1) as f32).round() as usize * MASK + (u * (MASK - 1) as f32).round() as usize] } else { 0.0 };
            if m > 0.08 {
                let top = (0.5 - py / rad * 0.5).clamp(0.0, 1.0);
                let lit_side = (0.5 + 0.5 * (px * lx + py * ly) / rad).clamp(0.0, 1.0);
                let lit = 0.55 * top + 0.45 * lit_side;
                let keep = m * (0.6 + 0.4 * lit);
                let hash = (((px * 12.9898 + py * 78.233).sin() * 43758.547).fract()).abs();
                if hash < keep {
                    let a = a_k * (0.45 + 0.55 * lit) * (0.9 + 0.1 * (t * 1.3 + px * 0.05).sin()) * orb_k / (1.0 + 2.0 * soft);
                    let r = r_k * (0.7 + 0.35 * lit) * (1.0 + 1.6 * soft) * scale;
                    let (cx, cy) = ((75.0 + px) * scale, (75.0 + py) * scale);
                    let (x0, x1) = ((cx - r - 1.0).max(0.0) as u32, ((cx + r + 1.0) as u32).min(side - 1));
                    let (y0, y1) = ((cy - r - 1.0).max(0.0) as u32, ((cy + r + 1.0) as u32).min(side - 1));
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                            let cov = (r - d + 0.5).clamp(0.0, 1.0) * a.clamp(0.0, 1.0) * ia as f32;
                            let i = ((y * side + x) * 4) as usize;
                            if cov > px_buf[i + 3] as f32 {
                                px_buf[i..i + 4].copy_from_slice(&[ir, ig, ib, cov as u8]);
                            }
                        }
                    }
                }
            }
            xx += step;
        }
        yy += step;
    }
    (side, side, px_buf)
}

/// The mark's grid: how much of each cell of the logo the white figure covers (its pixels box-averaged).
const MASK: usize = 64;

fn mark_mask() -> &'static [f32] {
    static M: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    M.get_or_init(|| {
        let mut m = vec![0.0; MASK * MASK];
        let Ok(img) = image::load_from_memory(include_bytes!("../assets/perseus.png")).map(|i| i.to_rgba8()) else { return m };
        let (bx, by) = (img.width() as usize / MASK, img.height() as usize / MASK);
        for gy in 0..MASK {
            for gx in 0..MASK {
                let mut s = 0.0;
                for y in 0..by {
                    for x in 0..bx {
                        let px = img.get_pixel((gx * bx + x) as u32, (gy * by + y) as u32);
                        s += (px[0] as f32 + px[1] as f32 + px[2] as f32) / 765.0 * px[3] as f32 / 255.0;
                    }
                }
                m[gy * MASK + gx] = s / (bx * by).max(1) as f32;
            }
        }
        m
    })
}

#[test]
fn the_mark_is_the_logos_figure() {
    let m = mark_mask();
    let covered = m.iter().filter(|v| **v > 0.5).count();
    assert!(covered > MASK * MASK / 8 && covered < MASK * MASK * 7 / 8, "{covered}");
}
