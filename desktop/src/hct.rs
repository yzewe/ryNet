use std::f64::consts::PI;
use std::sync::OnceLock;

struct View {
    n: f64,
    aw: f64,
    nbb: f64,
    c: f64,
    nc: f64,
    fl: f64,
    z: f64,
    d: [f64; 3],
}

fn y_of(l: f64) -> f64 {
    let t = (l + 16.0) / 116.0;
    let t3 = t * t * t;
    100.0 * if t3 > 216.0 / 24389.0 { t3 } else { (116.0 * t - 16.0) / (24389.0 / 27.0) }
}

fn linear(c: u8) -> f64 {
    let n = c as f64 / 255.0;
    100.0 * if n <= 0.040449936 { n / 12.92 } else { ((n + 0.055) / 1.055).powf(2.4) }
}

fn gamma(c: f64) -> u8 {
    let n = c / 100.0;
    let d = if n <= 0.0031308 { n * 12.92 } else { 1.055 * n.powf(1.0 / 2.4) - 0.055 };
    (d * 255.0).round().clamp(0.0, 255.0) as u8
}

fn cone(x: f64, y: f64, z: f64) -> [f64; 3] {
    [0.401288 * x + 0.650173 * y - 0.051461 * z, -0.250268 * x + 1.204414 * y + 0.045854 * z, -0.002079 * x + 0.048952 * y + 0.953127 * z]
}

fn squash(v: f64) -> f64 {
    let af = v.abs().powf(0.42);
    v.signum() * 400.0 * af / (af + 27.13)
}

fn view() -> &'static View {
    static V: OnceLock<View> = OnceLock::new();
    V.get_or_init(|| {
        let white = cone(95.047, 100.0, 108.883);
        let adapting = 200.0 / PI * y_of(50.0) / 100.0;
        let d = (1.0 - (1.0 / 3.6) * ((-adapting - 42.0) / 92.0).exp()).clamp(0.0, 1.0);
        let k = 1.0 / (5.0 * adapting + 1.0);
        let k4 = k.powi(4);
        let k4f = 1.0 - k4;
        let fl = k4 * adapting + 0.1 * k4f * k4f * (5.0 * adapting).cbrt();
        let n = y_of(50.0) / 100.0;
        let nbb = 0.725 / n.powf(0.2);
        let d = white.map(|w| d * (100.0 / w) + 1.0 - d);
        let a: Vec<f64> = (0..3).map(|i| squash(fl * d[i] * white[i] / 100.0)).collect();
        View { n, aw: (2.0 * a[0] + a[1] + 0.05 * a[2]) * nbb, nbb, c: 0.69, nc: 1.0, fl, z: 1.48 + n.sqrt(), d }
    })
}

fn linrgb(j: f64, chroma: f64, hue: f64) -> [f64; 3] {
    let v = view();
    let alpha = if chroma == 0.0 || j == 0.0 { 0.0 } else { chroma / (j / 100.0).sqrt() };
    let t = (alpha / (1.64 - 0.29f64.powf(v.n)).powf(0.73)).powf(1.0 / 0.9);
    let h = hue.to_radians();
    let p1 = 0.25 * ((h + 2.0).cos() + 3.8) * (50000.0 / 13.0) * v.nc * v.nbb;
    let p2 = v.aw * (j / 100.0).powf(1.0 / v.c / v.z) / v.nbb;
    let (hs, hc) = h.sin_cos();
    let g = 23.0 * (p2 + 0.305) * t / (23.0 * p1 + 11.0 * t * hc + 108.0 * t * hs);
    let (a, b) = (g * hc, g * hs);
    let rgb = [
        (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0,
        (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0,
        (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0,
    ];
    let f: Vec<f64> = (0..3)
        .map(|i| {
            let base = (27.13 * rgb[i].abs() / (400.0 - rgb[i].abs())).max(0.0);
            rgb[i].signum() * (100.0 / v.fl) * base.powf(1.0 / 0.42) / v.d[i]
        })
        .collect();
    let x = 1.86206786 * f[0] - 1.01125463 * f[1] + 0.14918677 * f[2];
    let y = 0.38752654 * f[0] + 0.62144744 * f[1] - 0.00897398 * f[2];
    let z = -0.01584150 * f[0] - 0.03412294 * f[1] + 1.04996444 * f[2];
    [
        3.2413774792388685 * x - 1.5376652402851851 * y - 0.49885366846268053 * z,
        -0.9691452513005321 * x + 1.8758853451067872 * y + 0.04156585616912061 * z,
        0.05562093689691305 * x - 0.20395524564742123 * y + 1.0571799111220335 * z,
    ]
}

fn luminance(c: &[f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn pack(c: [u8; 3]) -> u32 {
    (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}

pub fn hue(rgb: u32) -> f64 {
    let v = view();
    let [r, g, b] = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8].map(linear);
    let x = 0.41233895 * r + 0.35762064 * g + 0.18051042 * b;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = 0.01932141 * r + 0.11916382 * g + 0.95034478 * b;
    let c = cone(x, y, z);
    let a: Vec<f64> = (0..3).map(|i| squash(v.fl * v.d[i] * c[i] / 100.0)).collect();
    let (p, q) = ((11.0 * a[0] - 12.0 * a[1] + a[2]) / 11.0, (a[0] + a[1] - 2.0 * a[2]) / 9.0);
    q.atan2(p).to_degrees().rem_euclid(360.0)
}

pub fn from(hue: f64, chroma: f64, tone: f64) -> u32 {
    let hue = hue.rem_euclid(360.0);
    let target = y_of(tone.clamp(0.0, 100.0));
    let gray = pack([gamma(target); 3]);
    if chroma < 1e-4 || !(1e-4..=99.9999).contains(&tone) {
        return gray;
    }
    let solve = |c: f64| {
        let (mut lo, mut hi) = (0.0, 100.0);
        for _ in 0..30 {
            let mid = (lo + hi) / 2.0;
            let y = luminance(&linrgb(mid, c, hue));
            if y.is_nan() || y < target { lo = mid } else { hi = mid }
        }
        let out = linrgb(hi, c, hue);
        let near = (luminance(&out) - target).abs() <= 0.05 * target.max(0.1);
        (near && out.iter().all(|v| (-0.01..=100.01).contains(v))).then_some(out)
    };
    let mut best = solve(chroma);
    if best.is_none() {
        let (mut lo, mut hi) = (0.0, chroma);
        for _ in 0..16 {
            let mid = (lo + hi) / 2.0;
            match solve(mid) {
                Some(c) => {
                    best = Some(c);
                    lo = mid;
                }
                None => hi = mid,
            }
        }
    }
    best.map_or(gray, |c| pack(c.map(gamma)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones() {
        assert_eq!(from(0.0, 0.0, 100.0), 0xffffff);
        assert_eq!(from(120.0, 40.0, 0.0), 0);
        let h = hue(0x106b57);
        let c = from(h, 36.0, 40.0);
        let near = |a: u32, b: u32| (0..3).all(|i| ((a >> (8 * i) & 255) as i32 - (b >> (8 * i) & 255) as i32).abs() < 12);
        assert!(near(c, 0x106b57), "{c:06x}");
        assert!(near(from(h, 36.0, 80.0), 0x87d6bd));
    }
}
