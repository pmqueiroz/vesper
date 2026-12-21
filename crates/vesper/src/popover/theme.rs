#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Rgba {
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

pub const fn hex(value: u32) -> Rgba {
    rgba((value >> 16) as u8, (value >> 8) as u8, value as u8, 1.0)
}

impl Rgba {
    pub fn faded(self, by: f32) -> Rgba {
        Rgba { a: self.a * by, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub appearance: Appearance,
    pub radius: f32,
    pub panel: Rgba,
    pub border: Rgba,
    pub highlight: Rgba,
    pub card: Rgba,
    pub card_border: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub label: Rgba,
    pub divider: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub switch_off: Rgba,
    pub chip: Rgba,
    pub chip_text: Rgba,
    pub hover: Rgba,
    pub pressed: Rgba,
    pub star: Rgba,
}

pub const TILE: [(f32, Rgba); 4] = [
    (0.0, hex(0x2A1F5C)),
    (0.58, hex(0x6A3A7C)),
    (0.82, hex(0xD2707A)),
    (1.0, hex(0xF4B06A)),
];
pub const STARLIGHT: Rgba = hex(0xFFF8EC);
pub const GLOW: [(f32, Rgba); 3] = [
    (0.0, rgba(255, 214, 160, 0.55)),
    (0.55, rgba(244, 176, 106, 0.18)),
    (0.72, rgba(244, 176, 106, 0.0)),
];
pub const KNOB: Rgba = hex(0xFFFFFF);
pub const UNBLURRED_ALPHA: f32 = 0.92;
pub const RADIUS: f32 = 18.0;

impl Theme {
    pub fn new(appearance: Appearance, translucent: bool) -> Theme {
        match appearance {
            Appearance::Dark => Theme {
                appearance,
                radius: RADIUS,
                panel: if translucent {
                    rgba(24, 20, 48, 0.58)
                } else {
                    hex(0x1E1A3A)
                },
                border: rgba(255, 255, 255, 0.14),
                highlight: rgba(255, 255, 255, 0.16),
                card: rgba(255, 255, 255, 0.06),
                card_border: rgba(255, 255, 255, 0.08),
                text: STARLIGHT,
                text_secondary: rgba(255, 248, 236, 0.70),
                label: rgba(255, 248, 236, 0.58),
                divider: rgba(255, 255, 255, 0.10),
                accent: hex(0xF4B06A),
                on_accent: hex(0x1B1733),
                switch_off: rgba(255, 255, 255, 0.22),
                chip: rgba(244, 176, 106, 0.16),
                chip_text: hex(0xF6C08A),
                hover: rgba(255, 255, 255, 0.06),
                pressed: rgba(255, 255, 255, 0.10),
                star: STARLIGHT,
            },
            Appearance::Light => Theme {
                appearance,
                radius: RADIUS,
                panel: if translucent {
                    rgba(250, 247, 242, 0.62)
                } else {
                    hex(0xF7F4EF)
                },
                border: rgba(255, 255, 255, 0.70),
                highlight: rgba(255, 255, 255, 0.90),
                card: rgba(255, 255, 255, 0.50),
                card_border: rgba(27, 23, 51, 0.08),
                text: hex(0x1B1733),
                text_secondary: rgba(27, 23, 51, 0.70),
                label: rgba(27, 23, 51, 0.62),
                divider: rgba(27, 23, 51, 0.10),
                accent: hex(0x6A3A7C),
                on_accent: hex(0xFFFFFF),
                switch_off: rgba(27, 23, 51, 0.20),
                chip: rgba(106, 58, 124, 0.12),
                chip_text: hex(0x5A2E6B),
                hover: rgba(27, 23, 51, 0.05),
                pressed: rgba(27, 23, 51, 0.08),
                star: hex(0x6A3A7C),
            },
        }
    }

    pub fn with_radius(mut self, radius: f32) -> Theme {
        self.radius = radius;
        self
    }

    pub fn over_material(mut self, alpha: f32) -> Theme {
        self.panel.a = self.panel.a.min(alpha);
        self
    }

    pub fn without_blur(mut self) -> Theme {
        self.panel.a = self.panel.a.max(UNBLURRED_ALPHA);
        self
    }
}
