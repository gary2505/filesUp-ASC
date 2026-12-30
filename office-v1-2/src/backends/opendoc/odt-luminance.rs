//! Reproduce the grayscale sampling of Writer's default PDF preview for
//! downscaled drawing fragments. Operate on transient luminance only. No
//! encoded file, external renderer or changes to the source package.
//! The integer transform uses the IJG slow DCT basis and the Loeffler
//! inverse rounding conventions used by PDF.js (Apache-2.0).

pub(super) fn preview(data: &mut [u8], width: usize, height: usize) {
    if width.min(height) < 32
        || !data
            .chunks_exact(4)
            .all(|p| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) <= 2)
    {
        return;
    }
    // Writer decodes into a premultiplied surface before separating the
    // luminance and the lossless alpha mask. Recover that rounded gray.
    for p in data.chunks_exact_mut(4) {
        let a = u32::from(p[3]);
        if a != 0 {
            let luma = (77 * u32::from(p[0]) + 151 * u32::from(p[1]) + 28 * u32::from(p[2])) >> 8;
            let v = (luma * a + 127) / 255;
            let gray = ((v * 255 + a / 2) / a) as u8;
            p[..3].fill(gray);
        }
    }
    transfer(data, width, height);
}
// Luminance-only quality 90 transfer, with no intermediate JPEG stream.
const Q: [i32; 64] = [
    3, 2, 2, 3, 5, 8, 10, 12, 2, 2, 3, 4, 5, 12, 12, 11, 3, 3, 3, 5, 8, 11, 14, 11, 3, 3, 4, 6, 10,
    17, 16, 12, 4, 4, 7, 11, 14, 22, 21, 15, 5, 7, 11, 13, 16, 21, 23, 18, 10, 13, 16, 17, 21, 24,
    24, 20, 14, 18, 19, 20, 22, 20, 21, 20,
];
type Row = [i32; 8];
fn forward(a: Row, shift: u32) -> Row {
    // 13-bit fixed point cosine basis, folded at the midpoint.
    const BASIS: [[i32; 4]; 8] = [
        [8192; 4],
        [11363, 9633, 6437, 2260],
        [10703, 4433, -4433, -10703],
        [9633, -2259, -11362, -6436],
        [8192, -8192, -8192, 8192],
        [6437, -11362, 2261, 9633],
        [4433, -10704, 10704, -4433],
        [2260, -6436, 9633, -11363],
    ];
    std::array::from_fn(|i| {
        let mut sum = 1 << (shift - 1);
        for j in 0..4 {
            let mirror = if i % 2 == 0 { a[7 - j] } else { -a[7 - j] };
            sum += BASIS[i][j] * (a[j] + mirror);
        }
        sum >> shift
    })
}
fn inverse(a: Row, vertical: bool) -> Row {
    let shift = if vertical { 12 } else { 8 };
    let round = |x: i32, s: u32| (x + (1 << (s - 1))) >> s;
    if a[1..].iter().all(|v| *v == 0) {
        return [round(a[0] * 5793, shift + 2) + if vertical { 2056 } else { 0 }; 8];
    }
    let pair = |a, b| {
        let m = (a + b + 1) >> 1;
        (m, m - b)
    };
    let rotate =
        |a: i32, b: i32, c: i32, s: i32, n| (round(a * c - b * s, n), round(a * s + b * c, n));
    let (dc, mid) = pair(round(a[0] * 5793, shift), round(a[4] * 5793, shift));
    let (u, v) = rotate(a[2], a[6], 1567, 3784, shift);
    let (l, r) = rotate(a[1], a[7], 2896, 2896, shift);
    let scale = if vertical { 1 } else { 16 };
    let (d, f) = pair(l, a[5] * scale);
    let (g, e) = pair(r, a[3] * scale);
    let (p, q) = pair(dc, v);
    let (t, h) = pair(mid, u);
    let (i, j) = rotate(d, g, 3406, 2276, 12);
    let (k, l) = rotate(e, f, 4017, 799, 12);
    let bias = if vertical { 2056 } else { 0 };
    [p + j, t + l, h + k, q + i, q - i, h - k, t - l, p - j].map(|x| x + bias)
}
fn transfer(data: &mut [u8], width: usize, height: usize) {
    for y in (0..height).step_by(8) {
        for x in (0..width).step_by(8) {
            let at =
                |i: usize, j: usize| 4 * ((y + i).min(height - 1) * width + (x + j).min(width - 1));
            let mut rows: [Row; 8] =
                std::array::from_fn(|i| std::array::from_fn(|j| data[at(i, j)] as i32 - 128));
            if rows.iter().flatten().all(|v| *v == rows[0][0]) {
                continue;
            }
            for r in &mut rows {
                *r = forward(*r, 11);
            }
            for j in 0..8 {
                let coeff = forward(rows.map(|r| r[j]), 15);
                for i in 0..8 {
                    let q = Q[8 * i + j];
                    let n = coeff[i];
                    rows[i][j] = n.signum() * ((n.abs() + 4 * q) / (8 * q)) * q;
                }
            }
            for r in &mut rows {
                *r = inverse(*r, false);
            }
            for j in 0..8.min(width - x) {
                let samples = inverse(rows.map(|r| r[j]), true);
                for i in 0..8.min(height - y) {
                    let n = at(i, j);
                    data[n..n + 3].fill((samples[i] >> 4).clamp(0, 255) as u8);
                }
            }
        }
    }
}

#[test]
fn gray_preview_preserves_alpha_and_color_sources() {
    let mut gray = [48, 48, 48, 128].repeat(33 * 35);
    gray[0..4].copy_from_slice(&[0, 0, 0, 0]);
    preview(&mut gray, 33, 35);
    assert_eq!(gray[3], 0);
    assert!(
        gray.chunks_exact(4)
            .skip(1)
            .all(|p| p[3] == 128 && p[0] == p[1] && p[1] == p[2])
    );
    let mut color = [1, 48, 98, 128].repeat(32 * 32);
    let original = color.clone();
    preview(&mut color, 32, 32);
    assert_eq!(color, original);
}
