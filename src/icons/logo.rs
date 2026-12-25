//! The program's own icon. It needs nothing else, for the build script draws it into the program file too.

/// The program's own icon: a blue tile with a thickness, a window on it and a taskbar with three apps.
/// Blue, green, red, alpha, premultiplied.
pub fn pixels(n: usize) -> Vec<u8> {
    const S: usize = 4; // steps to a pixel in both directions
    let k = 256. / (n * S) as f32;
    let rr = |x: f32, y: f32, l: f32, t: f32, r: f32, b: f32, rad: f32| {
        let (dx, dy) = ((l + rad - x).max(x - r + rad).max(0.0), (t + rad - y).max(y - b + rad).max(0.0));
        ((rad - (dx * dx + dy * dy).sqrt()) / k + 0.5).clamp(0., 1.)
    };
    let mut px = vec![0f32; n * n * 4];
    for y in 0..n * S {
        for x in 0..n * S {
            let (u, v) = ((x as f32 + 0.5) * k, (y as f32 + 0.5) * k);
            let t = v / 256.;
            let sky = [84. - 66. * t, 176. - 84. * t, 255. - 40. * t];
            let shapes = [
                (rr(u, v, 8., 26., 248., 252., 52.), [9., 48., 110.]),    // side
                (rr(u, v, 8., 4., 248., 230., 52.), [170., 216., 255.]),  // light edge
                (rr(u, v, 8., 10., 248., 230., 50.), sky),
                (rr(u, v, 58., 44., 198., 128., 16.) * 0.42, [255.; 3]),  // window
                (rr(u, v, 58., 44., 198., 66., 14.) * 0.5, [255.; 3]),
                (rr(u, v, 32., 156., 224., 214., 20.), [150., 172., 200.]), // taskbar, side and top
                (rr(u, v, 32., 146., 224., 204., 20.), [255.; 3]),
                (rr(u, v, 50., 158., 88., 194., 9.), [22., 108., 220.]),
                (rr(u, v, 109., 158., 147., 194., 9.), [28., 166., 106.]),
                (rr(u, v, 168., 158., 206., 194., 9.), [245., 158., 28.]),
            ];
            let mut o = [0f32; 4];
            for (a, c) in shapes {
                for (i, w) in [c[2], c[1], c[0], 255.].into_iter().enumerate() {
                    o[i] = w * a + o[i] * (1. - a);
                }
            }
            (0..4).for_each(|c| px[(y / S * n + x / S) * 4 + c] += o[c] / (S * S) as f32);
        }
    }
    px.into_iter().map(|v| v.round() as u8).collect()
}
