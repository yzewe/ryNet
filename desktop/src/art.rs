use std::cell::RefCell;

use i_slint_renderer_software::{Dot, dots_image};
use slint::Image;

const LOBES: usize = 20;
const INNER: f64 = 0.9;
const ROUND: f64 = 0.1;
const PITCH: f32 = 7.0;

pub fn wave(phase: f64, size: f64) -> String {
    use std::f64::consts::{PI, TAU};
    use std::fmt::Write;
    let half = PI / LOBES as f64;
    let turn = phase.rem_euclid(1.0) * 2.0 * half;
    let side = (1.0 + INNER * INNER - 2.0 * INNER * half.cos()).sqrt();
    let tip = (INNER * half.sin()).atan2(1.0 - INNER * half.cos());
    let dent = tip + half;
    let at = |r: f64, a: f64| (r * a.cos(), r * a.sin());
    let along = |p: (f64, f64), q: (f64, f64), d: f64| (p.0 + (q.0 - p.0) * d / side, p.1 + (q.1 - p.1) * d / side);
    let corner = |half: f64| {
        let cut = ROUND / half.tan();
        (cut, cut - ROUND * 4.0 / 3.0 * ((PI - 2.0 * half) / 4.0).tan())
    };
    let mut out = String::with_capacity(LOBES * 120);
    for i in 0..LOBES {
        let a = turn + i as f64 * TAU / LOBES as f64;
        let (before, p, q, next) = (at(INNER, a - half), at(1.0, a), at(INNER, a + half), at(1.0, a + 2.0 * half));
        for (n, (from, by, to, half)) in [(before, p, q, tip), (p, q, next, dent)].into_iter().enumerate() {
            let (cut, pull) = corner(half);
            let points = [along(by, from, cut), along(by, from, pull), along(by, to, pull), along(by, to, cut)];
            for (k, (x, y)) in points.into_iter().enumerate() {
                let mark = if k > 1 {
                    " "
                } else if k == 1 {
                    "C"
                } else if i + n == 0 {
                    "M"
                } else {
                    "L"
                };
                let _ = write!(out, "{mark}{:.1} {:.1}", 500.0 + 500.0 * size * x, 500.0 + 500.0 * size * y);
            }
        }
    }
    out.push('Z');
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub w: f32,
    pub h: f32,
    pub full: f32,
    pub inset: f32,
    pub x: f32,
    pub y: f32,
    pub core: f32,
    pub scale: f32,
    pub accent: [u8; 3],
    pub bg: [u8; 3],
    pub dark: bool,
}

pub fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let f = |n: f32| {
        let k = (n + h * 6.0) % 6.0;
        (v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0
    };
    [f(5.0), f(3.0), f(1.0)]
}

pub fn warm(hue: f32) -> f32 {
    let away = (30.0 / 360.0 - hue + 1.5).fract() - 0.5;
    if away.abs() <= 1.0 / 6.0 { 30.0 / 360.0 } else { (hue + away.clamp(-1.0 / 18.0, 1.0 / 18.0) + 1.0).fract() }
}

pub fn hue_sat(c: [u8; 3]) -> (f32, f32) {
    let [r, g, b] = c.map(|x| x as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    if d <= 0.0 {
        return (0.0, 0.0);
    }
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, d / max)
}

#[derive(Clone, Copy)]
struct Seat {
    x: f32,
    y: f32,
    r: f32,
    a: f32,
    ink: [f32; 3],
    d: f32,
    seed: f32,
}

struct Grid {
    of: Field,
    seats: Vec<Seat>,
    near: f32,
    far: f32,
}

fn jitter(i: i32) -> f32 {
    let x = i.wrapping_mul(374_761_393).wrapping_add(668_265_263);
    let x = (x ^ ((x as u32) >> 13) as i32).wrapping_mul(1_274_126_177);
    ((x ^ ((x as u32) >> 16) as i32) & 0xffff) as f32 / 65535.0
}

fn soft(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn grid(f: &Field) -> Grid {
    let (hue, sat) = hue_sat(f.accent);
    let tone = |hue: f32, s: f32, v: f32| hsv(hue, s * (sat * 3.6).min(1.0), v * if f.dark { 1.0 } else { 0.92 });
    let tones = [tone(hue, 0.52, 0.98), tone(hue, 0.63, 0.75), tone(warm(hue), 0.52, 0.9)];
    let unit = (f.full + f.inset).max(f.h * 1.6) / 1280.0;
    let blobs = [
        (f.x + 60.0 * unit, f.y - 106.0 * unit, 430.0 * unit),
        (60.0, f.h - 60.0 * unit, 330.0 * unit),
        (f.x + 310.0 * unit, 30.0, 260.0 * unit),
    ];
    let cols = (f.w / PITCH).ceil() as i32;
    let rows = (f.h / PITCH).ceil() as i32;
    let far_from = |x: f32, y: f32| (x * x + y * y).sqrt();
    let mut seats = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let (x, y) = ((col as f32 + 0.5) * PITCH, (row as f32 + 0.5) * PITCH);
            let parts = blobs.map(|(bx, by, r)| 1.0 - far_from(x - bx, y - by) / r);
            if parts.iter().all(|p| *p <= 0.0) {
                continue;
            }
            let left = if f.inset > 0.0 { soft(x / 90.0) } else { 1.0 };
            let right = if f.full > f.w { soft((f.w - x) / 90.0) } else { 1.0 };
            let part = parts.map(|p| if p > 0.0 { p.powf(1.6) * left * right } else { 0.0 });
            let sum: f32 = part.iter().sum();
            if sum < 0.02 {
                continue;
            }
            let m = sum.min(1.0);
            let ink = std::array::from_fn(|i| (0..3).map(|k| tones[k][i] * part[k]).sum::<f32>() / sum);
            let d = far_from(x - f.x, y - f.y);
            seats.push(Seat { x, y, r: PITCH * (0.07 + 0.24 * m), a: 0.1 + 0.42 * m, ink, d, seed: jitter(row * cols + col) });
        }
    }
    let near = seats.iter().map(|d| d.d).reduce(f32::min).unwrap_or(0.0);
    let far = seats.iter().map(|d| d.d).fold(near + 1.0, f32::max);
    Grid { of: *f, seats, near, far }
}

impl Grid {
    fn moved(&self, d: &Seat, shown: f32, wave: f32) -> Option<Dot> {
        let f = &self.of;
        let (mut shift, mut r, mut a, mut shine) = (0.0, d.r, d.a, 0.0);
        if shown >= 1.0 {
            let t = (d.d - wave * (self.far + 168.0)) / 56.0;
            if wave > 0.0 && wave < 1.0 && t.abs() <= 3.0 {
                let g = (1.0 - 0.6 * wave) * (-t * t).exp();
                shift = if d.d > 0.0 { g * 2.0 / d.d } else { 0.0 };
                r *= 1.0 + 0.4 * g;
                a += 0.18 * g;
                shine = 0.35 * g;
            }
        } else {
            let n = (d.d - self.near) / (self.far - self.near);
            let p = (shown - d.seed * 0.18) / (0.32 + 0.5 * n.clamp(0.0, 1.0));
            if p <= 0.0 {
                return None;
            }
            let left = 1.0 - p.min(1.0);
            let cube = left * left * left;
            shine = left * left * 0.95;
            shift = if d.d > 0.0 { -cube * (d.d - (f.core * 0.85).min(d.d)) / d.d } else { 0.0 };
            r *= (1.0 - 3.4 * cube + 2.4 * left * left) * (1.0 + 0.35 * shine);
            a = a * (1.0 - 0.6 * cube) + 0.5 * shine;
        }
        let a = a.min(1.0);
        let ink = |k: usize| ((d.ink[k] + (d.ink[k] - f.bg[k] as f32) * shine).clamp(0.0, 255.0) * a + 0.5) as u8;
        Some(Dot {
            x: (d.x + (d.x - f.x) * shift) * f.scale,
            y: (d.y + (d.y - f.y) * shift) * f.scale,
            r: r.min(PITCH / 2.0) * f.scale,
            ink: [ink(0), ink(1), ink(2), (a * 255.0 + 0.5) as u8],
        })
    }
}

thread_local!(static GRID: RefCell<Option<Grid>> = const { RefCell::new(None) });

fn dots(f: &Field, shown: f32, wave: f32) -> Vec<Dot> {
    GRID.with_borrow_mut(|kept| {
        let grid = match kept {
            Some(g) if g.of == *f => g,
            old => old.insert(grid(f)),
        };
        let mut out = Vec::with_capacity(grid.seats.len());
        for d in &grid.seats {
            out.extend(grid.moved(d, shown, wave));
        }
        out
    })
}

pub fn sky(f: &Field, shown: f32, wave: f32) -> Image {
    dots_image(&dots(f, shown, wave))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_is_closed_and_repeats_every_lobe() {
        let path = wave(0.0, 1.0);
        assert!(path.starts_with('M') && path.ends_with('Z'));
        assert_eq!(path.matches('C').count(), LOBES * 2);
        assert_eq!(path, wave(1.0, 1.0));
        assert_ne!(path, wave(0.5, 1.0));
        let numbers = path.split(|c: char| c.is_ascii_uppercase() || c == ' ').filter_map(|x| x.parse::<f64>().ok());
        let points: Vec<f64> = numbers.collect();
        let radius = points.chunks(2).map(|p| (p[0] - 500.0).hypot(p[1] - 500.0));
        assert!(radius.clone().all(|r| (449.0..500.0).contains(&r)));
    }

    #[test]
    fn dots_keep_the_edge_clean_and_glow_near_the_button() {
        let f = Field {
            w: 700.0,
            h: 700.0,
            full: 700.0,
            inset: 88.0,
            x: 350.0,
            y: 280.0,
            core: 150.0,
            scale: 1.0,
            accent: [0x87, 0xd6, 0xbd],
            bg: [18, 19, 22],
            dark: true,
        };
        let all = dots(&f, 1.0, 0.0);
        let lit = |x: f32, y: f32| {
            let near = all.iter().filter(|d| (x..x + 7.0).contains(&d.x) && (y..y + 7.0).contains(&d.y));
            near.map(|d| d.ink[3]).max().unwrap_or(0)
        };
        assert_eq!(lit(0.0, 280.0), 0);
        assert!(lit(385.0, 210.0) > 60);
        assert!(dots(&f, 0.1, 0.0).len() < all.len());
        assert_eq!(hsv(0.0, 1.0, 1.0), [255.0, 0.0, 0.0]);
        assert_eq!(hue_sat([0, 255, 0]), (1.0 / 3.0, 1.0));
    }
}
