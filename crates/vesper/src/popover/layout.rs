use super::model::{
    DEFAULT_INPUT, DEFAULT_MIC_OUTPUT, DEFAULT_OUTPUT, Picker, Popover, Target, Toggle, View, device_name, switch_index,
};
use super::scene::{
    Face, Hit, Measure, PathOp, Rect, Scene, Shape, Stroke, TextStyle, Weight, ellipsize_end, ellipsize_middle,
    polyline, star,
};
pub use super::theme::RADIUS;
use super::theme::{GLOW, KNOB, STARLIGHT, TILE, Theme};
use std::time::Instant;

pub const WIDTH: f32 = 340.0;
pub const HEIGHT: f32 = 565.0;
const PAD: f32 = 8.0;
const INSET: f32 = 18.0;
const RIGHT: f32 = WIDTH - INSET;
const HEADER: f32 = 52.0;
const ROW: f32 = 48.0;
const LABEL: f32 = 28.0;
const CARD: f32 = 88.0;
const FOOTER: f32 = 44.0;
const BACK: f32 = 44.0;
const CONTENT_TOP: f32 = PAD + HEADER;
const CONTENT_BOTTOM: f32 = HEIGHT - PAD;
const ROW_RADIUS: f32 = 10.0;

struct Builder<'a> {
    pop: &'a Popover,
    theme: &'a Theme,
    measure: &'a dyn Measure,
    shapes: Vec<Shape>,
    hits: Vec<Hit>,
    dx: f32,
    dy: f32,
    now: Instant,
}

impl Builder<'_> {
    fn ui(&self, size: f32, weight: Weight) -> TextStyle {
        TextStyle::new(Face::Ui, size, weight, self.theme.text)
    }

    fn mono(&self, size: f32, weight: Weight) -> TextStyle {
        TextStyle::new(Face::Mono, size, weight, self.theme.text_secondary)
    }

    fn rounded(&mut self, rect: Rect, radius: f32, fill: Option<super::theme::Rgba>, stroke: Option<Stroke>) {
        self.shapes.push(Shape::Rounded {
            rect: rect.offset(self.dx, self.dy),
            radius,
            fill,
            stroke,
        });
    }

    fn path(&mut self, ops: Vec<PathOp>, fill: Option<super::theme::Rgba>, stroke: Option<Stroke>) {
        let (dx, dy) = (self.dx, self.dy);
        let ops = ops
            .into_iter()
            .map(|op| match op {
                PathOp::Move(x, y) => PathOp::Move(x + dx, y + dy),
                PathOp::Line(x, y) => PathOp::Line(x + dx, y + dy),
                PathOp::Quad(cx, cy, x, y) => PathOp::Quad(cx + dx, cy + dy, x + dx, y + dy),
                PathOp::Close => PathOp::Close,
            })
            .collect();
        self.shapes.push(Shape::Path { ops, fill, stroke });
    }

    fn line(&mut self, points: &[(f32, f32)], color: super::theme::Rgba, width: f32) {
        self.path(
            polyline(points),
            None,
            Some(Stroke {
                color,
                width,
                dashed: false,
            }),
        );
    }

    fn text(&mut self, x: f32, center_y: f32, text: impl Into<String>, style: TextStyle) {
        self.shapes.push(Shape::Text {
            x: x + self.dx,
            center_y: center_y + self.dy,
            text: text.into(),
            style,
        });
    }

    fn text_right(&mut self, right: f32, center_y: f32, text: &str, style: TextStyle) -> f32 {
        let width = self.measure.width(text, &style);
        self.text(right - width, center_y, text, style);
        right - width
    }

    fn hit(&mut self, rect: Rect, target: Target, focusable: bool) {
        let rect = rect.offset(self.dx, self.dy);
        let visible = rect.bottom() > CONTENT_TOP && rect.y < CONTENT_BOTTOM;
        if visible {
            self.hits.push(Hit {
                rect,
                target,
                focusable,
            });
        }
    }

    fn state_fill(&mut self, rect: Rect, target: Target, selected: bool) {
        let fill = if selected || self.pop.pressed == Some(target) {
            Some(self.theme.pressed)
        } else if self.pop.hover == Some(target) {
            Some(self.theme.hover)
        } else {
            None
        };
        if fill.is_some() {
            self.rounded(rect, ROW_RADIUS, fill, None);
        }
    }

    fn chevron(&mut self, x: f32, center_y: f32, back: bool, color: super::theme::Rgba) {
        let points = if back {
            [
                (x + 10.0, center_y - 4.0),
                (x + 6.0, center_y),
                (x + 10.0, center_y + 4.0),
            ]
        } else {
            [
                (x + 6.0, center_y - 4.0),
                (x + 10.0, center_y),
                (x + 6.0, center_y + 4.0),
            ]
        };
        self.line(&points, color, 1.6);
    }

    fn tick(&mut self, x: f32, center_y: f32, size: f32, color: super::theme::Rgba, width: f32) {
        let s = size / 16.0;
        let points = [
            (x + 3.5 * s, center_y + 0.4 * s),
            (x + 6.5 * s, center_y + 3.4 * s),
            (x + 12.5 * s, center_y - 3.2 * s),
        ];
        self.line(&points, color, width);
    }

    fn header(&mut self) {
        let center = PAD + HEADER / 2.0;
        let tile = Rect::new(INSET, center - 14.0, 28.0, 28.0);
        self.shapes.push(Shape::Gradient {
            rect: tile,
            radius: 7.0,
            stops: TILE.to_vec(),
        });
        self.rounded(
            tile,
            7.0,
            None,
            Some(Stroke {
                color: self.theme.border,
                width: 1.0,
                dashed: false,
            }),
        );
        self.path(star(tile.x + 14.0, tile.y + 12.0, 4.5, 5.0, 0.5), Some(STARLIGHT), None);
        self.rounded(
            Rect::new(tile.x + 8.0, tile.y + 19.0, 12.0, 1.6),
            0.8,
            Some(STARLIGHT.faded(0.85)),
            None,
        );
        self.text(
            tile.right() + 10.0,
            center,
            "Vesper",
            self.ui(15.0, Weight::Semibold).tracked(-0.01),
        );
        let word = if self.pop.snapshot.online {
            "Connected"
        } else {
            "Waiting"
        };
        let style = TextStyle {
            color: self.theme.text_secondary,
            ..self.ui(12.0, Weight::Regular)
        };
        self.text_right(RIGHT, center, word, style);
    }

    fn card(&mut self, top: f32) {
        let rect = Rect::new(PAD, top, WIDTH - 2.0 * PAD, CARD);
        self.rounded(
            rect,
            12.0,
            Some(self.theme.card),
            Some(Stroke {
                color: self.theme.card_border,
                width: 1.0,
                dashed: false,
            }),
        );
        let icon = Rect::new(rect.x + 14.0, rect.y + 14.0, 36.0, 36.0);
        let column = icon.right() + 12.0;
        let width = rect.right() - 14.0 - column;
        if self.pop.snapshot.online {
            self.connected_card(icon, column, width, rect.y + 14.0);
        } else {
            self.waiting_card(icon, column, width, rect.y + 14.0);
        }
    }

    fn waiting_card(&mut self, icon: Rect, column: f32, width: f32, top: f32) {
        self.rounded(
            icon.inset(0.75),
            17.25,
            None,
            Some(Stroke {
                color: self.theme.label,
                width: 1.5,
                dashed: true,
            }),
        );
        self.path(
            star(icon.x + 18.0, icon.y + 18.0, 6.125, 6.125, 0.525),
            None,
            Some(Stroke {
                color: self.theme.text_secondary,
                width: 1.4,
                dashed: false,
            }),
        );
        let snapshot = &self.pop.snapshot;
        let title = match (&snapshot.peer_name, snapshot.paired) {
            (Some(name), true) => format!("Waiting for {name}"),
            _ => "Waiting for a peer".into(),
        };
        let style = self.ui(14.0, Weight::Semibold);
        let title = ellipsize_end(&title, width, &style, self.measure);
        self.text(column, top + 10.0, title, style);
        let code = TextStyle {
            color: self.theme.chip_text,
            ..self.mono(13.0, Weight::Medium).tracked(0.06)
        };
        let code_text = crate::code::spaced(&self.pop.snapshot.own_code);
        let chip_width = self.measure.width(&code_text, &code) + 18.0;
        let chip = Rect::new(column, top + 28.0 + 1.0, chip_width, 28.0);
        self.rounded(chip, 7.0, Some(self.theme.chip), None);
        self.text(chip.x + 9.0, chip.center_y(), code_text, code);
        let copy = Rect::new(chip.right() + 8.0, top + 28.0, 30.0, 30.0);
        self.state_fill(copy, Target::CopyCode, false);
        let (x, y) = (copy.x + 7.0, copy.y + 7.0);
        let copied = self
            .pop
            .copied
            .is_some_and(|at| self.now.saturating_duration_since(at) < super::model::COPIED_TIME);
        if copied {
            self.tick(x, y + 8.0, 16.0, self.theme.accent, 1.6);
        } else {
            let stroke = Some(Stroke {
                color: self.theme.text_secondary,
                width: 1.4,
                dashed: false,
            });
            self.rounded(Rect::new(x + 5.0, y + 5.0, 8.5, 8.5), 2.0, None, stroke);
            self.line(
                &[
                    (x + 3.0, y + 10.5),
                    (x + 3.0, y + 4.0),
                    (x + 4.5, y + 2.5),
                    (x + 10.0, y + 2.5),
                ],
                self.theme.text_secondary,
                1.4,
            );
        }
        self.hit(copy, Target::CopyCode, true);
    }

    fn connected_card(&mut self, icon: Rect, column: f32, width: f32, top: f32) {
        self.shapes.push(Shape::Glow {
            cx: icon.x + 18.0 + self.dx,
            cy: icon.y + 18.0 + self.dy,
            radius: 18.0,
            stops: GLOW.to_vec(),
        });
        self.path(
            star(icon.x + 18.0, icon.y + 18.0, 7.875, 7.875, 0.675),
            Some(self.theme.star),
            None,
        );
        let snapshot = self.pop.snapshot.clone();
        let name_style = self.ui(14.0, Weight::Semibold);
        let pill_style = TextStyle {
            color: self.theme.chip_text,
            ..self.ui(11.0, Weight::Medium)
        };
        let pill_width = self.measure.width("Connected", &pill_style) + 14.0;
        let name = snapshot
            .peer_name
            .clone()
            .or(snapshot.peer_addr.clone())
            .unwrap_or_default();
        let name = ellipsize_end(&name, width - pill_width - 8.0, &name_style, self.measure);
        let name_width = self.measure.width(&name, &name_style);
        self.text(column, top + 10.0, name, name_style);
        let pill = Rect::new(column + name_width + 8.0, top + 2.0, pill_width, 16.0);
        self.rounded(pill, 8.0, Some(self.theme.chip), None);
        self.text(pill.x + 7.0, pill.center_y(), "Connected", pill_style);
        let latency = snapshot.latency.map_or_else(
            || "–".into(),
            |latency| format!("{:.1} ms", latency.as_secs_f64() * 1000.0),
        );
        let stats = format!("{} · {latency} · 48 kHz", snapshot.peer_addr.as_deref().unwrap_or(""));
        let stats_style = self.mono(12.0, Weight::Regular);
        let stats = ellipsize_end(&stats, width, &stats_style, self.measure);
        self.text(column, top + 34.0, stats, stats_style);
        let meter_y = top + 54.0;
        let label = self.mono(10.0, Weight::Regular);
        let out_width = self.measure.width("OUT", &label);
        let in_width = self.measure.width("IN", &label);
        let bar = (width - out_width - in_width - 36.0) / 2.0;
        let (out_level, in_level) = self.pop.meters;
        self.text(column, meter_y, "OUT", label);
        let out_bar = Rect::new(column + out_width + 6.0, meter_y - 2.0, bar, 4.0);
        let in_x = out_bar.right() + 12.0;
        self.text(in_x, meter_y, "IN", label);
        let in_bar = Rect::new(in_x + in_width + 6.0, meter_y - 2.0, bar, 4.0);
        for (track, level) in [(out_bar, out_level), (in_bar, in_level)] {
            self.rounded(track, 2.0, Some(self.theme.switch_off), None);
            let filled = (level.sqrt().clamp(0.0, 1.0) * track.w).max(0.0);
            if filled >= 1.0 {
                self.rounded(Rect { w: filled, ..track }, 2.0, Some(self.theme.accent), None);
            }
        }
    }

    fn nav_row(&mut self, top: f32, indent: f32, label: &str, value: &str, target: Target, opacity: f32) {
        let rect = Rect::new(PAD, top, WIDTH - 2.0 * PAD, ROW);
        self.state_fill(rect, target, false);
        let center = rect.center_y();
        let small = indent > 0.0;
        let label_style = if small {
            TextStyle {
                color: self.theme.text_secondary.faded(opacity),
                ..self.ui(13.0, Weight::Regular)
            }
        } else {
            TextStyle {
                color: self.theme.text.faded(opacity),
                ..self.ui(14.0, Weight::Regular)
            }
        };
        let x = PAD + 10.0 + indent;
        self.text(x, center, label, label_style);
        let label_width = self.measure.width(label, &label_style);
        let value_style = TextStyle {
            color: self.theme.text_secondary.faded(opacity),
            ..self.ui(13.0, Weight::Regular)
        };
        let value_right = RIGHT - 16.0 - 10.0;
        let room = value_right - (x + label_width + 10.0);
        let value = ellipsize_middle(value, room.max(0.0), &value_style, self.measure);
        self.text_right(value_right, center, &value, value_style);
        self.chevron(RIGHT - 16.0, center, false, self.theme.text_secondary.faded(opacity));
        self.hit(rect, target, true);
    }

    fn switch_row(&mut self, top: f32, label: &str, toggle: Toggle) {
        let rect = Rect::new(PAD, top, WIDTH - 2.0 * PAD, ROW);
        let target = Target::Switch(toggle);
        self.state_fill(rect, target, false);
        self.text(PAD + 10.0, rect.center_y(), label, self.ui(14.0, Weight::Regular));
        let t = self.pop.switches[switch_index(toggle)].value(self.now);
        let track = Rect::new(RIGHT - 36.0, rect.center_y() - 11.0, 36.0, 22.0);
        let color = mix(self.theme.switch_off, self.theme.accent, t);
        self.rounded(track, 11.0, Some(color), None);
        let knob = Rect::new(track.x + 3.0 + 14.0 * t, track.y + 3.0, 16.0, 16.0);
        self.rounded(
            knob.offset(0.0, 1.0),
            8.0,
            Some(super::theme::rgba(0, 0, 0, 0.18)),
            None,
        );
        self.rounded(knob, 8.0, Some(KNOB), None);
        self.hit(rect, target, true);
    }

    fn section(&mut self, top: f32, label: &str) {
        let style = TextStyle {
            color: self.theme.label,
            ..self.ui(11.0, Weight::Semibold).tracked(0.08)
        };
        self.text(PAD + 10.0, top + LABEL - 6.0 - 6.5, label, style);
    }

    fn footer(&mut self, top: f32) {
        self.line(&[(INSET, top + 4.5), (RIGHT, top + 4.5)], self.theme.divider, 1.0);
        let row = Rect::new(PAD, top + 9.0, WIDTH - 2.0 * PAD, FOOTER);
        let center = row.center_y();
        let quit_style = TextStyle {
            color: self.theme.text_secondary,
            ..self.ui(13.0, Weight::Regular)
        };
        let key_style = TextStyle {
            color: self.theme.label,
            ..self.mono(11.0, Weight::Regular)
        };
        let shortcut = self.pop.platform.quit_shortcut();
        let quit_width =
            self.measure.width("Quit Vesper", &quit_style) + 8.0 + self.measure.width(shortcut, &key_style) + 24.0;
        let quit = Rect::new(row.right() - quit_width, row.y, quit_width, FOOTER);
        let login = Rect::new(row.x, row.y, quit.x - row.x - 4.0, FOOTER);
        self.state_fill(login, Target::Switch(Toggle::Login), false);
        let t = self.pop.switches[switch_index(Toggle::Login)].value(self.now);
        let box_rect = Rect::new(login.x + 10.0, center - 8.0, 16.0, 16.0);
        let border = mix(self.theme.label, self.theme.accent, t);
        let fill = self.theme.accent.faded(t);
        self.rounded(
            box_rect.inset(0.75),
            4.25,
            Some(fill),
            Some(Stroke {
                color: border,
                width: 1.5,
                dashed: false,
            }),
        );
        if t > 0.01 {
            self.tick(box_rect.x + 1.6, center, 12.8, self.theme.on_accent.faded(t), 1.6);
        }
        self.text(box_rect.right() + 8.0, center, "Start at login", quit_style);
        self.hit(login, Target::Switch(Toggle::Login), true);
        self.state_fill(quit, Target::Quit, false);
        let key_x = self.text_right(quit.right() - 12.0, center, shortcut, key_style);
        self.text_right(key_x - 8.0, center, "Quit Vesper", quit_style);
        self.hit(quit, Target::Quit, true);
    }

    fn main_view(&mut self) {
        let snapshot = self.pop.snapshot.clone();
        let devices = self.pop.devices.clone();
        let mut y = CONTENT_TOP + 6.0;
        self.card(y);
        y += CARD + 6.0;
        let peer = snapshot
            .peer_name
            .clone()
            .or(snapshot.peer_addr.clone())
            .unwrap_or_else(|| "Choose…".into());
        self.nav_row(y, 0.0, "Peer", &peer, Target::Nav(Picker::Peer), 1.0);
        y += ROW;
        self.section(y, "SEND");
        y += LABEL;
        self.switch_row(y, "System audio", Toggle::System);
        y += ROW;
        self.switch_row(y, "Microphone", Toggle::Mic);
        y += ROW;
        let mic_source = device_name(&devices.inputs, &snapshot.input, DEFAULT_INPUT);
        let opacity = if snapshot.send_mic { 1.0 } else { 0.45 };
        self.nav_row(y, 18.0, "from", &mic_source, Target::Nav(Picker::Input), opacity);
        y += ROW;
        self.section(y, "RECEIVE");
        y += LABEL;
        let output = device_name(&devices.outputs, &snapshot.output, DEFAULT_OUTPUT);
        self.nav_row(y, 0.0, "Peer audio plays on", &output, Target::Nav(Picker::Output), 1.0);
        y += ROW;
        let mic_output = device_name(&devices.outputs, &snapshot.mic_output, DEFAULT_MIC_OUTPUT);
        self.nav_row(
            y,
            0.0,
            "Peer mic plays on",
            &mic_output,
            Target::Nav(Picker::MicOutput),
            1.0,
        );
        y += ROW;
        self.footer(y);
    }

    fn back_row(&mut self, title: &str) -> f32 {
        self.line(
            &[(PAD, CONTENT_TOP + 0.5), (WIDTH - PAD, CONTENT_TOP + 0.5)],
            self.theme.divider,
            1.0,
        );
        let rect = Rect::new(PAD, CONTENT_TOP + 6.0, WIDTH - 2.0 * PAD, BACK);
        self.state_fill(rect, Target::Back, false);
        self.chevron(rect.x + 8.0, rect.center_y(), true, self.theme.text);
        self.text(rect.x + 30.0, rect.center_y(), title, self.ui(14.0, Weight::Semibold));
        self.hit(rect, Target::Back, true);
        rect.bottom()
    }

    fn hint(&mut self, top: f32, hint: &str) -> f32 {
        let style = TextStyle {
            color: self.theme.text_secondary,
            ..self.ui(12.0, Weight::Regular)
        };
        let hint = ellipsize_end(hint, WIDTH - 2.0 * INSET, &style, self.measure);
        self.text(INSET, top + 4.0 + 8.0, hint, style);
        top + 28.0
    }

    fn picker_view(&mut self, picker: Picker) -> f32 {
        let (title, hint) = match picker {
            Picker::Peer => ("Peer", "Vesper peers found on this network. Searching…"),
            Picker::Output => ("Play peer audio on", "Where the other machine’s sound comes out."),
            Picker::Input => ("Send microphone from", "The input the peer hears as your mic."),
            Picker::MicOutput => (
                "Play peer microphone on",
                "Route the peer’s mic to a device or a virtual cable.",
            ),
        };
        let top = self.back_row(title);
        let list_top = self.hint(top, hint);
        self.shapes.push(Shape::Clip {
            rect: Rect::new(PAD, list_top + self.dy, WIDTH - 2.0 * PAD, CONTENT_BOTTOM - list_top),
            radius: 0.0,
        });
        let saved = self.dy;
        self.dy -= self.pop.scroll;
        let mut y = list_top;
        if picker == Picker::Peer {
            self.nav_row(y, 0.0, "Enter code…", "", Target::EnterCode, 1.0);
            y += ROW;
        }
        let choices = self.pop.choices(picker);
        if picker == Picker::Peer && self.pop.snapshot.peers.is_empty() {
            let style = TextStyle {
                color: self.theme.text_secondary,
                ..self.ui(13.0, Weight::Regular)
            };
            self.text(PAD + 10.0, y + ROW / 2.0, "No vesper found yet", style);
            y += ROW;
        }
        for (index, choice) in choices.iter().enumerate() {
            let height = if choice.sub.is_some() { ROW + 4.0 } else { ROW };
            let rect = Rect::new(PAD, y, WIDTH - 2.0 * PAD, height);
            let target = Target::Item(index);
            self.state_fill(rect, target, choice.selected);
            let label_style = self.ui(14.0, Weight::Regular);
            let label = ellipsize_middle(&choice.label, RIGHT - 26.0 - INSET, &label_style, self.measure);
            match &choice.sub {
                Some(sub) => {
                    self.text(INSET, rect.y + 6.0 + 10.0, label, label_style);
                    let sub_style = self.mono(11.0, Weight::Regular);
                    let sub = ellipsize_middle(sub, RIGHT - 26.0 - INSET, &sub_style, self.measure);
                    self.text(INSET, rect.y + 6.0 + 20.0 + 2.0 + 7.5, sub, sub_style);
                }
                None => self.text(INSET, rect.center_y(), label, label_style),
            }
            if choice.selected {
                self.tick(RIGHT - 16.0, rect.center_y(), 16.0, self.theme.accent, 1.8);
            }
            self.hit(rect, target, true);
            y += height;
        }
        self.dy = saved;
        self.shapes.push(Shape::Unclip);
        (y - CONTENT_BOTTOM).max(0.0)
    }

    fn code_view(&mut self) {
        let top = self.back_row("Enter code");
        let top = self.hint(top, "Type the code shown on the other machine.");
        let field = Rect::new(INSET, top + 8.0, RIGHT - INSET, 44.0);
        self.rounded(
            field,
            ROW_RADIUS,
            Some(self.theme.card),
            Some(Stroke {
                color: self.theme.accent,
                width: 1.5,
                dashed: false,
            }),
        );
        let style = TextStyle {
            color: self.theme.text,
            ..self.mono(15.0, Weight::Medium).tracked(0.06)
        };
        let typed = self.pop.entry.clone();
        let shown: String = (0..crate::code::LEN)
            .map(|index| typed.chars().nth(index).unwrap_or('_'))
            .collect();
        let shown = crate::code::spaced(&shown);
        self.text(field.x + 14.0, field.center_y(), shown, style);
        let button = Rect::new(INSET, field.bottom() + 12.0, RIGHT - INSET, 40.0);
        let ready = crate::code::normalize(&typed).is_some();
        let fill = if ready {
            self.theme.accent
        } else {
            self.theme.accent.faded(0.45)
        };
        self.rounded(button, ROW_RADIUS, Some(fill), None);
        let label_style = TextStyle {
            color: self.theme.on_accent,
            ..self.ui(14.0, Weight::Semibold)
        };
        let label_width = self.measure.width("Pair", &label_style);
        self.text(
            button.x + (button.w - label_width) / 2.0,
            button.center_y(),
            "Pair",
            label_style,
        );
        self.hit(button, Target::Submit, true);
        if let Some(error) = self.pop.error.clone() {
            let style = TextStyle {
                color: self.theme.text_secondary,
                ..self.ui(12.0, Weight::Regular)
            };
            let error = ellipsize_end(&error, RIGHT - INSET, &style, self.measure);
            self.text(INSET, button.bottom() + 18.0, error, style);
        }
    }
}

fn mix(a: super::theme::Rgba, b: super::theme::Rgba, t: f32) -> super::theme::Rgba {
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    super::theme::Rgba {
        r: lerp(a.r, b.r),
        g: lerp(a.g, b.g),
        b: lerp(a.b, b.b),
        a: lerp(a.a, b.a),
    }
}

pub fn build(pop: &Popover, theme: &Theme, measure: &dyn Measure, now: Instant) -> Scene {
    let mut builder = Builder {
        pop,
        theme,
        measure,
        shapes: Vec::new(),
        hits: Vec::new(),
        dx: 0.0,
        dy: 0.0,
        now,
    };
    let panel = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
    builder.rounded(
        panel.inset(0.5),
        theme.radius - 0.5,
        Some(theme.panel),
        Some(Stroke {
            color: theme.border,
            width: 1.0,
            dashed: false,
        }),
    );
    builder.line(
        &[(theme.radius, 1.5), (WIDTH - theme.radius, 1.5)],
        theme.highlight,
        1.0,
    );
    builder.header();
    builder.shapes.push(Shape::Clip {
        rect: Rect::new(0.0, CONTENT_TOP, WIDTH, CONTENT_BOTTOM - CONTENT_TOP),
        radius: 0.0,
    });
    builder.dx = pop.slide.value(now) * WIDTH * -0.25;
    let mut scroll_limit = 0.0;
    match pop.view {
        View::Main => builder.main_view(),
        View::Pick(picker) => scroll_limit = builder.picker_view(picker),
        View::Code => builder.code_view(),
    }
    builder.dx = 0.0;
    builder.shapes.push(Shape::Unclip);
    let mut scene = Scene {
        shapes: builder.shapes,
        hits: builder.hits,
        scroll_limit,
    };
    if pop.keyboard
        && let Some(hit) = pop.focus.and_then(|index| scene.focusable().nth(index)).copied()
    {
        scene.shapes.push(Shape::Rounded {
            rect: hit.rect.inset(-2.0),
            radius: ROW_RADIUS + 2.0,
            fill: None,
            stroke: Some(Stroke {
                color: theme.accent,
                width: 2.0,
                dashed: false,
            }),
        });
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::super::model::{Devices, Effect, Input, Key, PeerEntry, Platform, Popover, Snapshot};
    use super::super::scene::tests::Fixed;
    use super::super::theme::{Appearance, Theme};
    use super::*;
    use crate::tray::Action;

    fn snapshot(online: bool) -> Snapshot {
        Snapshot {
            own_code: "482913".into(),
            online,
            paired: online,
            paired_id: online.then_some(7),
            peer_name: online.then(|| "studio-desktop".into()),
            peer_addr: online.then(|| "192.168.1.24:47000".into()),
            send_system: true,
            peers: vec![PeerEntry {
                id: 7,
                name: "studio-desktop".into(),
                addr: "192.168.1.24".into(),
                code: "000007".into(),
            }],
            ..Snapshot::default()
        }
    }

    fn popover(online: bool) -> (Popover, Instant) {
        let now = Instant::now();
        let mut pop = Popover::new(snapshot(online), Devices::default(), Platform::Linux, true, now);
        render(&mut pop, now);
        (pop, now)
    }

    fn render(pop: &mut Popover, now: Instant) {
        pop.scene = build(pop, &Theme::new(Appearance::Dark, true), &Fixed, now);
    }

    fn click(pop: &mut Popover, target: Target, now: Instant) -> Vec<Effect> {
        let hit = pop
            .scene
            .hits
            .iter()
            .find(|hit| hit.target == target)
            .copied()
            .expect("target on screen");
        let (x, y) = (hit.rect.x + 2.0, hit.rect.center_y());
        pop.input(Input::Press(x, y), now);
        let effects = pop.input(Input::Release(x, y), now);
        render(pop, now);
        effects
    }

    #[test]
    fn every_main_row_fits_the_fixed_panel() {
        for online in [false, true] {
            let (pop, _) = popover(online);
            assert!(
                pop.scene
                    .hits
                    .iter()
                    .all(|hit| hit.rect.y >= CONTENT_TOP && hit.rect.bottom() <= CONTENT_BOTTOM + 0.01)
            );
            let quit = pop.scene.hits.iter().find(|hit| hit.target == Target::Quit).unwrap();
            assert_eq!(quit.rect.bottom(), CONTENT_BOTTOM);
            assert_eq!(
                pop.scene
                    .hits
                    .iter()
                    .filter(|hit| matches!(hit.target, Target::Nav(_)))
                    .count(),
                4
            );
        }
    }

    #[test]
    fn switches_and_pickers_produce_actions() {
        let (mut pop, now) = popover(true);
        assert_eq!(
            click(&mut pop, Target::Switch(Toggle::System), now),
            vec![Effect::Apply(Action::SendSystem(false))]
        );
        assert!(click(&mut pop, Target::Nav(Picker::Peer), now).is_empty());
        assert_eq!(pop.view, View::Pick(Picker::Peer));
        assert_eq!(
            click(&mut pop, Target::Item(0), now),
            vec![Effect::Apply(Action::Pair(7))]
        );
        assert_eq!(pop.view, View::Main);
        assert_eq!(
            click(&mut pop, Target::Nav(Picker::Output), now),
            vec![Effect::LoadDevices]
        );
        assert_eq!(
            click(&mut pop, Target::Item(0), now),
            vec![Effect::Apply(Action::Output(None))]
        );
    }

    #[test]
    fn keyboard_moves_focus_and_activates() {
        let (mut pop, now) = popover(false);
        pop.input(Input::Key(Key::Down), now);
        render(&mut pop, now);
        assert_eq!(
            pop.input(Input::Key(Key::Enter), now),
            vec![Effect::Copy("482913".into())]
        );
        pop.input(Input::Key(Key::Down), now);
        assert!(pop.input(Input::Key(Key::Right), now).is_empty());
        assert_eq!(pop.view, View::Pick(Picker::Peer));
        render(&mut pop, now);
        pop.input(Input::Key(Key::Left), now);
        assert_eq!(pop.view, View::Main);
        assert_eq!(pop.input(Input::Key(Key::Escape), now), vec![Effect::Close]);
    }

    #[test]
    fn code_entry_takes_digits_and_submits() {
        let (mut pop, now) = popover(false);
        click(&mut pop, Target::Nav(Picker::Peer), now);
        click(&mut pop, Target::EnterCode, now);
        assert_eq!(pop.view, View::Code);
        pop.input(Input::Paste("48a2 91".into()), now);
        pop.input(Input::Key(Key::Char('3')), now);
        pop.input(Input::Key(Key::Char('9')), now);
        assert_eq!(pop.entry, "482913");
        pop.input(Input::Key(Key::Backspace), now);
        pop.input(Input::Key(Key::Char('3')), now);
        render(&mut pop, now);
        assert_eq!(
            pop.input(Input::Key(Key::Enter), now),
            vec![Effect::PairCode("482913".into())]
        );
        pop.code_failed("no vesper with code 482913 on this network".into());
        render(&mut pop, now);
        assert!(pop.scene.shapes.iter().any(
            |shape| matches!(shape, super::super::scene::Shape::Text { text, .. } if text.starts_with("no vesper"))
        ));
    }

    #[test]
    fn long_device_lists_scroll() {
        let (mut pop, now) = popover(true);
        pop.devices.outputs = (0..20)
            .map(|index| audio::Device {
                id: format!("out-{index}"),
                name: format!("Output {index}"),
            })
            .collect();
        click(&mut pop, Target::Nav(Picker::Output), now);
        assert!(pop.scene.scroll_limit > 0.0);
        pop.input(Input::Scroll(10_000.0), now);
        render(&mut pop, now);
        assert!(pop.scene.hits.iter().any(|hit| hit.target == Target::Item(20)));
    }
}
