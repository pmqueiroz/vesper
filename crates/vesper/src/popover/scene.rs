use super::theme::Rgba;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.h / 2.0
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn inset(&self, by: f32) -> Rect {
        Rect::new(self.x + by, self.y + by, self.w - 2.0 * by, self.h - 2.0 * by)
    }

    pub fn offset(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Ui,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub face: Face,
    pub size: f32,
    pub weight: Weight,
    pub color: Rgba,
    pub tracking: f32,
}

impl TextStyle {
    pub const fn new(face: Face, size: f32, weight: Weight, color: Rgba) -> TextStyle {
        TextStyle {
            face,
            size,
            weight,
            color,
            tracking: 0.0,
        }
    }

    pub const fn tracked(mut self, tracking: f32) -> TextStyle {
        self.tracking = tracking;
        self
    }
}

pub trait Measure {
    fn width(&self, text: &str, style: &TextStyle) -> f32;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathOp {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub color: Rgba,
    pub width: f32,
    pub dashed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Rounded {
        rect: Rect,
        radius: f32,
        fill: Option<Rgba>,
        stroke: Option<Stroke>,
    },
    Gradient {
        rect: Rect,
        radius: f32,
        stops: Vec<(f32, Rgba)>,
    },
    Glow {
        cx: f32,
        cy: f32,
        radius: f32,
        stops: Vec<(f32, Rgba)>,
    },
    Path {
        ops: Vec<PathOp>,
        fill: Option<Rgba>,
        stroke: Option<Stroke>,
    },
    Text {
        x: f32,
        center_y: f32,
        text: String,
        style: TextStyle,
    },
    Clip {
        rect: Rect,
        radius: f32,
    },
    Unclip,
}

pub fn star(cx: f32, cy: f32, half_width: f32, half_height: f32, bend: f32) -> Vec<PathOp> {
    vec![
        PathOp::Move(cx, cy - half_height),
        PathOp::Quad(cx + bend, cy - bend, cx + half_width, cy),
        PathOp::Quad(cx + bend, cy + bend, cx, cy + half_height),
        PathOp::Quad(cx - bend, cy + bend, cx - half_width, cy),
        PathOp::Quad(cx - bend, cy - bend, cx, cy - half_height),
        PathOp::Close,
    ]
}

pub fn polyline(points: &[(f32, f32)]) -> Vec<PathOp> {
    points
        .iter()
        .enumerate()
        .map(|(index, &(x, y))| {
            if index == 0 {
                PathOp::Move(x, y)
            } else {
                PathOp::Line(x, y)
            }
        })
        .collect()
}

pub fn ellipsize_end(text: &str, max: f32, style: &TextStyle, measure: &dyn Measure) -> String {
    if measure.width(text, style) <= max {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len())
        .rev()
        .map(|keep| format!("{}…", chars[..keep].iter().collect::<String>().trim_end()))
        .find(|candidate| measure.width(candidate, style) <= max)
        .unwrap_or_else(|| "…".into())
}

pub fn ellipsize_middle(text: &str, max: f32, style: &TextStyle, measure: &dyn Measure) -> String {
    if measure.width(text, style) <= max {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len())
        .rev()
        .map(|keep| {
            let head = keep.div_ceil(2);
            let tail = keep / 2;
            let start: String = chars[..head].iter().collect();
            let end: String = chars[chars.len() - tail..].iter().collect();
            format!("{}…{}", start.trim_end(), end.trim_start())
        })
        .find(|candidate| measure.width(candidate, style) <= max)
        .unwrap_or_else(|| "…".into())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    pub target: super::model::Target,
    pub focusable: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub shapes: Vec<Shape>,
    pub hits: Vec<Hit>,
    pub scroll_limit: f32,
}

impl Scene {
    pub fn focusable(&self) -> impl Iterator<Item = &Hit> {
        self.hits.iter().filter(|hit| hit.focusable)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub struct Fixed;

    impl Measure for Fixed {
        fn width(&self, text: &str, style: &TextStyle) -> f32 {
            text.chars().count() as f32 * style.size * 0.5
        }
    }

    #[test]
    fn truncates_at_the_end_or_in_the_middle() {
        let style = TextStyle::new(Face::Ui, 10.0, Weight::Regular, super::super::theme::KNOB);
        assert_eq!(ellipsize_end("short", 100.0, &style, &Fixed), "short");
        assert_eq!(
            ellipsize_end("MacBook Pro Speakers", 50.0, &style, &Fixed),
            "MacBook P…"
        );
        let middle = ellipsize_middle("alsa_output.usb-headset", 50.0, &style, &Fixed);
        assert!(middle.starts_with("alsa") && middle.ends_with("dset") && middle.contains('…'));
        assert!(Fixed.width(&middle, &style) <= 50.0);
    }
}
