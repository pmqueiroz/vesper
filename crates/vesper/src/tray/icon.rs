const SUPERSAMPLE: usize = 6;
const CURVE_STEPS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    #[cfg(any(target_os = "macos", test))]
    Template,
    #[cfg(any(not(target_os = "macos"), test))]
    OnLight,
    #[cfg(any(not(target_os = "macos"), test))]
    OnDark,
}

impl Ink {
    fn rgb(self) -> [u8; 3] {
        match self {
            #[cfg(any(target_os = "macos", test))]
            Ink::Template => [0, 0, 0],
            #[cfg(any(not(target_os = "macos"), test))]
            Ink::OnLight => [0x1B, 0x17, 0x33],
            #[cfg(any(not(target_os = "macos"), test))]
            Ink::OnDark => [0xFF, 0xFF, 0xFF],
        }
    }
}

#[derive(Clone, Copy)]
struct Star {
    half_height: f32,
    half_width: f32,
    bend_x: f32,
    bend_y: f32,
}

#[derive(Clone, Copy)]
struct Layout {
    size: f32,
    center_y: f32,
    connected: Star,
    idle: Star,
    stroke: f32,
    bar_y: f32,
    bar_height: f32,
    bar_inset: f32,
    idle_bar_width: f32,
}

const fn star(half_height: f32, half_width: f32, bend_x: f32, bend_y: f32) -> Star {
    Star {
        half_height,
        half_width,
        bend_x,
        bend_y,
    }
}

const HINTED: [Layout; 5] = [
    Layout {
        size: 16.0,
        center_y: 6.0,
        connected: star(5.0, 4.25, 0.5, 0.75),
        idle: star(4.0, 3.25, 0.5, 0.75),
        stroke: 1.5,
        bar_y: 13.0,
        bar_height: 2.0,
        bar_inset: 2.0,
        idle_bar_width: 4.0,
    },
    Layout {
        size: 18.0,
        center_y: 7.0,
        connected: star(6.0, 5.25, 0.75, 0.75),
        idle: star(5.0, 4.0, 0.75, 1.0),
        stroke: 1.5,
        bar_y: 15.0,
        bar_height: 2.0,
        bar_inset: 2.0,
        idle_bar_width: 5.0,
    },
    Layout {
        size: 20.0,
        center_y: 8.0,
        connected: star(7.0, 6.0, 0.75, 1.0),
        idle: star(5.5, 4.5, 0.75, 1.0),
        stroke: 2.0,
        bar_y: 17.0,
        bar_height: 2.0,
        bar_inset: 2.0,
        idle_bar_width: 6.0,
    },
    Layout {
        size: 22.0,
        center_y: 8.0,
        connected: star(7.0, 6.0, 0.75, 1.0),
        idle: star(5.5, 4.5, 0.75, 1.0),
        stroke: 2.0,
        bar_y: 18.0,
        bar_height: 3.0,
        bar_inset: 3.0,
        idle_bar_width: 5.0,
    },
    Layout {
        size: 24.0,
        center_y: 9.0,
        connected: star(7.0, 6.0, 0.75, 1.0),
        idle: star(5.5, 4.5, 0.75, 1.0),
        stroke: 2.0,
        bar_y: 19.0,
        bar_height: 3.0,
        bar_inset: 3.0,
        idle_bar_width: 6.0,
    },
];

impl Star {
    fn scaled(self, by: f32) -> Star {
        star(
            self.half_height * by,
            self.half_width * by,
            self.bend_x * by,
            self.bend_y * by,
        )
    }

    fn outline(self, cx: f32, cy: f32) -> Vec<(f32, f32)> {
        let (h, w, bx, by) = (self.half_height, self.half_width, self.bend_x, self.bend_y);
        let segments = [
            ((cx, cy - h), (cx + bx, cy - by), (cx + w, cy)),
            ((cx + w, cy), (cx + bx, cy + by), (cx, cy + h)),
            ((cx, cy + h), (cx - bx, cy + by), (cx - w, cy)),
            ((cx - w, cy), (cx - bx, cy - by), (cx, cy - h)),
        ];
        segments
            .iter()
            .flat_map(|&(start, control, end)| {
                (0..CURVE_STEPS).map(move |step| {
                    let t = step as f32 / CURVE_STEPS as f32;
                    let u = 1.0 - t;
                    (
                        u * u * start.0 + 2.0 * u * t * control.0 + t * t * end.0,
                        u * u * start.1 + 2.0 * u * t * control.1 + t * t * end.1,
                    )
                })
            })
            .collect()
    }
}

impl Layout {
    fn for_size(size: usize) -> Layout {
        let n = size as f32;
        if let Some(layout) = HINTED.iter().find(|layout| layout.size == n) {
            return *layout;
        }
        let base = HINTED
            .iter()
            .rev()
            .find(|layout| layout.size <= n)
            .unwrap_or(&HINTED[0]);
        let by = n / base.size;
        Layout {
            size: n,
            center_y: base.center_y * by,
            connected: base.connected.scaled(by),
            idle: base.idle.scaled(by),
            stroke: base.stroke * by,
            bar_y: (base.bar_y * by).round(),
            bar_height: (base.bar_height * by).round().max(1.0),
            bar_inset: (base.bar_inset * by).round(),
            idle_bar_width: (base.idle_bar_width * by).round(),
        }
    }

    fn bars(&self, online: bool) -> Vec<(f32, f32)> {
        let (left, right) = (self.bar_inset, self.size - self.bar_inset);
        if online {
            vec![(left, right)]
        } else {
            vec![(left, left + self.idle_bar_width), (right - self.idle_bar_width, right)]
        }
    }
}

fn contains(polygon: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut previous = polygon[polygon.len() - 1];
    for &point in polygon {
        if (point.1 > y) != (previous.1 > y)
            && x < (previous.0 - point.0) * (y - point.1) / (previous.1 - point.1) + point.0
        {
            inside = !inside;
        }
        previous = point;
    }
    inside
}

fn distance_to_outline(polygon: &[(f32, f32)], x: f32, y: f32) -> f32 {
    let mut nearest = f32::MAX;
    let mut previous = polygon[polygon.len() - 1];
    for &point in polygon {
        let (dx, dy) = (point.0 - previous.0, point.1 - previous.1);
        let length = dx * dx + dy * dy;
        let t = if length == 0.0 {
            0.0
        } else {
            (((x - previous.0) * dx + (y - previous.1) * dy) / length).clamp(0.0, 1.0)
        };
        nearest = nearest.min((x - previous.0 - t * dx).hypot(y - previous.1 - t * dy));
        previous = point;
    }
    nearest
}

pub fn rgba(size: usize, online: bool, ink: Ink) -> Vec<u8> {
    let layout = Layout::for_size(size);
    let cx = layout.size / 2.0;
    let outline = if online { layout.connected } else { layout.idle }.outline(cx, layout.center_y);
    let bars = layout.bars(online);
    let bar_rows = layout.bar_y..layout.bar_y + layout.bar_height;
    let painted = |x: f32, y: f32| {
        let on_bar = bar_rows.contains(&y) && bars.iter().any(|&(left, right)| (left..right).contains(&x));
        on_bar
            || if online {
                contains(&outline, x, y)
            } else {
                distance_to_outline(&outline, x, y) <= layout.stroke / 2.0
            }
    };
    let [r, g, b] = ink.rgb();
    let samples = (SUPERSAMPLE * SUPERSAMPLE) as f32;
    let mut pixels = Vec::with_capacity(size * size * 4);
    for row in 0..size {
        for column in 0..size {
            let mut hits = 0;
            for sy in 0..SUPERSAMPLE {
                for sx in 0..SUPERSAMPLE {
                    let x = column as f32 + (sx as f32 + 0.5) / SUPERSAMPLE as f32;
                    let y = row as f32 + (sy as f32 + 0.5) / SUPERSAMPLE as f32;
                    hits += painted(x, y) as usize;
                }
            }
            pixels.extend_from_slice(&[r, g, b, (hits as f32 / samples * 255.0).round() as u8]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha(pixels: &[u8], size: usize, x: usize, y: usize) -> u8 {
        pixels[(y * size + x) * 4 + 3]
    }

    #[test]
    fn connected_glyph_has_a_solid_star_over_an_unbroken_horizon() {
        let size = 16;
        let pixels = rgba(size, true, Ink::OnLight);
        assert_eq!(pixels.len(), size * size * 4);
        assert_eq!(alpha(&pixels, size, 0, 0), 0);
        assert_eq!(alpha(&pixels, size, 8, 6), 255);
        assert_eq!(alpha(&pixels, size, 8, 13), 255);
        assert_eq!(&pixels[..3], &[0x1B, 0x17, 0x33]);
    }

    #[test]
    fn idle_glyph_has_a_hollow_star_over_a_broken_horizon() {
        let size = 24;
        let pixels = rgba(size, false, Ink::OnDark);
        assert_eq!(alpha(&pixels, size, 12, 9), 0);
        assert_eq!(alpha(&pixels, size, 12, 4), 255);
        assert_eq!(alpha(&pixels, size, 12, 20), 0);
        assert_eq!(alpha(&pixels, size, 4, 20), 255);
        assert_eq!(&pixels[..3], &[0xFF, 0xFF, 0xFF]);
    }

    #[test]
    fn unhinted_sizes_scale_and_keep_the_horizon_on_whole_pixels() {
        for size in [32, 36, 40, 48] {
            let layout = Layout::for_size(size);
            assert_eq!(layout.bar_y.fract(), 0.0);
            assert_eq!(layout.bar_height.fract(), 0.0);
            assert!(layout.bar_y + layout.bar_height <= size as f32);
            let pixels = rgba(size, true, Ink::Template);
            assert_eq!(alpha(&pixels, size, size / 2, layout.center_y as usize), 255);
        }
    }
}
