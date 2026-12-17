//! Pictures drawn for the tests: a white page, black dots, lines (solid or dashed) and curves y = f(x).

/// A white page `w` by `h` pixels.
pub(crate) fn page(w: usize, h: usize) -> crate::PageImage {
    crate::PageImage { width: w, height: h, rgba: vec![255u8; w * h * 4] }
}

/// A black pixel (off the page: nothing).
pub(crate) fn dot(img: &mut crate::PageImage, px: usize, py: usize) {
    if px < img.width && py < img.height {
        let i = (py * img.width + px) * 4;
        img.rgba[i..i + 3].copy_from_slice(&[0, 0, 0]);
    }
}

/// A black pixel at page point (x, y), `k` pixels a point.
pub(crate) fn put(img: &mut crate::PageImage, k: f32, x: f32, y: f32) {
    if x >= 0.0 && y >= 0.0 {
        dot(img, (x * k) as usize, (y * k) as usize);
    }
}

/// A line from `a` to `b` (page points), `wide` points thick, dashed `on`/`off` points (off 0: solid).
pub(crate) fn line(img: &mut crate::PageImage, k: f32, a: (f32, f32), b: (f32, f32), wide: f32, on: f32, off: f32) {
    let l = (b.0 - a.0).hypot(b.1 - a.1);
    let (ux, uy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
    let steps = (l / 0.05) as i32;
    for s in 0..=steps {
        let t = s as f32 * 0.05;
        if off > 0.0 && t % (on + off) >= on {
            continue;
        }
        let n = (wide / 0.1) as i32;
        for j in -n / 2..=n / 2 {
            put(img, k, a.0 + ux * t - uy * j as f32 * 0.1, a.1 + uy * t + ux * j as f32 * 0.1);
        }
    }
}

/// The curve y = f(x) from `x0` to `x1` (page points), `wide` points thick up and down.
pub(crate) fn draw(img: &mut crate::PageImage, k: f32, f: impl Fn(f32) -> f32, x0: f32, x1: f32, wide: f32) {
    let mut x = x0;
    while x <= x1 {
        let y = f(x);
        let n = (wide / 0.1) as i32;
        for j in -n / 2..=n / 2 {
            put(img, k, x, y + j as f32 * 0.1);
        }
        x += 0.02;
    }
}
