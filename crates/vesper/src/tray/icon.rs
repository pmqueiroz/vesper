const ONLINE: [f32; 3] = [43.0, 179.0, 163.0];
const OFFLINE: [f32; 3] = [138.0, 143.0, 152.0];

fn coverage(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

pub fn rgba(size: usize, online: bool) -> Vec<u8> {
    let n = size as f32;
    let color = if online { ONLINE } else { OFFLINE };
    let (cx, cy) = (n / 2.0, n / 2.0);
    let (source_x, stroke) = (n * 0.34, n * 0.075);
    let mut pixels = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let disc = coverage((px - cx).hypot(py - cy) - n * 0.47);
            let (dx, dy) = (px - source_x, py - cy);
            let radius = dx.hypot(dy);
            let in_arc = dx > 0.0 && dy.abs() < dx * 1.1;
            let mut ink = coverage(radius - n * 0.08);
            if in_arc {
                for arc in [0.2, 0.34] {
                    ink = ink.max(coverage((radius - n * arc).abs() - stroke / 2.0));
                }
            }
            let mix = |channel: f32| (channel + (255.0 - channel) * ink).round() as u8;
            pixels.extend_from_slice(&[
                mix(color[0]),
                mix(color[1]),
                mix(color[2]),
                (disc * 255.0).round() as u8,
            ]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_an_opaque_disc_on_a_transparent_square() {
        let size = 32;
        let pixels = rgba(size, true);
        assert_eq!(pixels.len(), size * size * 4);
        assert_eq!(pixels[3], 0);
        let center = (size / 2 * size + size / 2) * 4;
        assert_eq!(pixels[center + 3], 255);
        let edge = (size / 2 * size + 1) * 4;
        assert_eq!(&pixels[edge..edge + 3], &[43, 179, 163]);
        assert_ne!(rgba(size, false)[edge..edge + 3], pixels[edge..edge + 3]);
    }
}
