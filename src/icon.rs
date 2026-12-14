//! Small raster version of the repository's file-and-check brand mark.
pub const SIZE: u32 = 64;

fn in_circle(x: f32, y: f32, cx: f32, cy: f32, radius: f32) -> bool {
    (x - cx).powi(2) + (y - cy).powi(2) <= radius * radius
}

fn near_line(x: f32, y: f32, a: [f32; 2], b: [f32; 2], radius: f32) -> bool {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    in_circle(x, y, a[0] + dx * t, a[1] + dy * t, radius)
}

pub fn rgba() -> Vec<u8> {
    let mut out = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (x, y) = (x as f32 * 2.0 + 1.0, y as f32 * 2.0 + 1.0);
            let qx = x.clamp(31.0, 97.0);
            let qy = y.clamp(31.0, 97.0);
            let mut color = if in_circle(x, y, qx, qy, 27.0) {
                [23, 43, 70, 255]
            } else {
                [0, 0, 0, 0]
            };
            if (31.0..=97.0).contains(&x)
                && (22.0..=105.0).contains(&y)
                && (x <= 74.0 || y >= x - 52.0)
            {
                color = [245, 248, 252, 255];
            }
            if x >= 74.0 && x <= 97.0 && y <= 45.0 && y >= x - 52.0 {
                color = [182, 203, 228, 255];
            }
            if near_line(x, y, [42.0, 58.0], [76.0, 58.0], 2.5)
                || near_line(x, y, [42.0, 70.0], [67.0, 70.0], 2.5)
                || near_line(x, y, [42.0, 82.0], [60.0, 82.0], 2.5)
            {
                color = [129, 154, 182, 255];
            }
            if in_circle(x, y, 82.0, 82.0, 20.0) {
                color = [245, 248, 252, 255];
            }
            if in_circle(x, y, 82.0, 82.0, 17.0) {
                color = [40, 105, 185, 255];
            }
            if near_line(x, y, [74.0, 82.0], [79.0, 87.0], 2.2)
                || near_line(x, y, [79.0, 87.0], [90.0, 76.0], 2.2)
            {
                color = [255, 255, 255, 255];
            }
            out.extend_from_slice(&color);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_icon_dimensions_and_transparency() {
        let icon = rgba();
        assert_eq!(icon.len(), (SIZE * SIZE * 4) as usize);
        assert_eq!(icon[3], 0);
        assert!(icon.chunks_exact(4).any(|p| p == [40, 105, 185, 255]));
    }
}
