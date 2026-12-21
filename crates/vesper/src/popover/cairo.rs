use super::scene::{Face, Measure, PathOp, Rect, Scene, Shape, Stroke, TextStyle, Weight};
use super::theme::Rgba;
use audio::linux::dl::Library;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::io;
use std::sync::OnceLock;

type Cr = *mut c_void;
type Surface = *mut c_void;
type Pattern = *mut c_void;
type Layout = *mut c_void;
type FontDesc = *mut c_void;
type AttrList = *mut c_void;

const FORMAT_ARGB32: c_int = 0;
const OPERATOR_SOURCE: c_int = 1;
const OPERATOR_OVER: c_int = 2;
const LINE_CAP_ROUND: c_int = 1;
const LINE_JOIN_ROUND: c_int = 1;
const PANGO_SCALE: f64 = 1024.0;
const DASH: [c_double; 2] = [3.0, 3.0];
const UI_FAMILY: &CStr = c"Inter,Cantarell,Noto Sans,sans-serif";
const MONO_FAMILY: &CStr = c"JetBrains Mono,DejaVu Sans Mono,monospace";

pub struct Api {
    _libs: [Library; 4],
    pub image_surface_create: unsafe extern "C" fn(c_int, c_int, c_int) -> Surface,
    pub surface_destroy: unsafe extern "C" fn(Surface),
    pub surface_flush: unsafe extern "C" fn(Surface),
    pub write_to_png: unsafe extern "C" fn(Surface, *const c_char) -> c_int,
    pub create: unsafe extern "C" fn(Surface) -> Cr,
    pub destroy: unsafe extern "C" fn(Cr),
    scale: unsafe extern "C" fn(Cr, c_double, c_double),
    translate: unsafe extern "C" fn(Cr, c_double, c_double),
    save: unsafe extern "C" fn(Cr),
    restore: unsafe extern "C" fn(Cr),
    set_operator: unsafe extern "C" fn(Cr, c_int),
    paint: unsafe extern "C" fn(Cr),
    set_source_rgba: unsafe extern "C" fn(Cr, c_double, c_double, c_double, c_double),
    set_source: unsafe extern "C" fn(Cr, Pattern),
    set_source_surface: unsafe extern "C" fn(Cr, Surface, c_double, c_double),
    new_path: unsafe extern "C" fn(Cr),
    move_to: unsafe extern "C" fn(Cr, c_double, c_double),
    line_to: unsafe extern "C" fn(Cr, c_double, c_double),
    curve_to: unsafe extern "C" fn(Cr, c_double, c_double, c_double, c_double, c_double, c_double),
    arc: unsafe extern "C" fn(Cr, c_double, c_double, c_double, c_double, c_double),
    close_path: unsafe extern "C" fn(Cr),
    rectangle: unsafe extern "C" fn(Cr, c_double, c_double, c_double, c_double),
    fill_preserve: unsafe extern "C" fn(Cr),
    fill: unsafe extern "C" fn(Cr),
    stroke: unsafe extern "C" fn(Cr),
    clip: unsafe extern "C" fn(Cr),
    set_line_width: unsafe extern "C" fn(Cr, c_double),
    set_line_cap: unsafe extern "C" fn(Cr, c_int),
    set_line_join: unsafe extern "C" fn(Cr, c_int),
    set_dash: unsafe extern "C" fn(Cr, *const c_double, c_int, c_double),
    linear: unsafe extern "C" fn(c_double, c_double, c_double, c_double) -> Pattern,
    radial: unsafe extern "C" fn(c_double, c_double, c_double, c_double, c_double, c_double) -> Pattern,
    add_stop: unsafe extern "C" fn(Pattern, c_double, c_double, c_double, c_double, c_double),
    pattern_destroy: unsafe extern "C" fn(Pattern),
    create_layout: unsafe extern "C" fn(Cr) -> Layout,
    update_layout: unsafe extern "C" fn(Cr, Layout),
    show_layout: unsafe extern "C" fn(Cr, Layout),
    set_text: unsafe extern "C" fn(Layout, *const c_char, c_int),
    set_font: unsafe extern "C" fn(Layout, FontDesc),
    set_attributes: unsafe extern "C" fn(Layout, AttrList),
    pixel_size: unsafe extern "C" fn(Layout, *mut c_int, *mut c_int),
    get_size: unsafe extern "C" fn(Layout, *mut c_int, *mut c_int),
    font_new: unsafe extern "C" fn() -> FontDesc,
    font_free: unsafe extern "C" fn(FontDesc),
    font_family: unsafe extern "C" fn(FontDesc, *const c_char),
    font_size: unsafe extern "C" fn(FontDesc, c_double),
    font_weight: unsafe extern "C" fn(FontDesc, c_int),
    attr_list_new: unsafe extern "C" fn() -> AttrList,
    attr_list_unref: unsafe extern "C" fn(AttrList),
    attr_list_insert: unsafe extern "C" fn(AttrList, *mut c_void),
    letter_spacing: unsafe extern "C" fn(c_int) -> *mut c_void,
    object_unref: unsafe extern "C" fn(*mut c_void),
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

fn load_api() -> io::Result<Api> {
    let cairo = Library::open(c"libcairo.so.2")?;
    let pango = Library::open(c"libpango-1.0.so.0")?;
    let pangocairo = Library::open(c"libpangocairo-1.0.so.0")?;
    let gobject = Library::open(c"libgobject-2.0.so.0")?;
    unsafe {
        Ok(Api {
            image_surface_create: cairo.get(c"cairo_image_surface_create")?,
            surface_destroy: cairo.get(c"cairo_surface_destroy")?,
            surface_flush: cairo.get(c"cairo_surface_flush")?,
            write_to_png: cairo.get(c"cairo_surface_write_to_png")?,
            create: cairo.get(c"cairo_create")?,
            destroy: cairo.get(c"cairo_destroy")?,
            scale: cairo.get(c"cairo_scale")?,
            translate: cairo.get(c"cairo_translate")?,
            save: cairo.get(c"cairo_save")?,
            restore: cairo.get(c"cairo_restore")?,
            set_operator: cairo.get(c"cairo_set_operator")?,
            paint: cairo.get(c"cairo_paint")?,
            set_source_rgba: cairo.get(c"cairo_set_source_rgba")?,
            set_source: cairo.get(c"cairo_set_source")?,
            set_source_surface: cairo.get(c"cairo_set_source_surface")?,
            new_path: cairo.get(c"cairo_new_path")?,
            move_to: cairo.get(c"cairo_move_to")?,
            line_to: cairo.get(c"cairo_line_to")?,
            curve_to: cairo.get(c"cairo_curve_to")?,
            arc: cairo.get(c"cairo_arc")?,
            close_path: cairo.get(c"cairo_close_path")?,
            rectangle: cairo.get(c"cairo_rectangle")?,
            fill_preserve: cairo.get(c"cairo_fill_preserve")?,
            fill: cairo.get(c"cairo_fill")?,
            stroke: cairo.get(c"cairo_stroke")?,
            clip: cairo.get(c"cairo_clip")?,
            set_line_width: cairo.get(c"cairo_set_line_width")?,
            set_line_cap: cairo.get(c"cairo_set_line_cap")?,
            set_line_join: cairo.get(c"cairo_set_line_join")?,
            set_dash: cairo.get(c"cairo_set_dash")?,
            linear: cairo.get(c"cairo_pattern_create_linear")?,
            radial: cairo.get(c"cairo_pattern_create_radial")?,
            add_stop: cairo.get(c"cairo_pattern_add_color_stop_rgba")?,
            pattern_destroy: cairo.get(c"cairo_pattern_destroy")?,
            create_layout: pangocairo.get(c"pango_cairo_create_layout")?,
            update_layout: pangocairo.get(c"pango_cairo_update_layout")?,
            show_layout: pangocairo.get(c"pango_cairo_show_layout")?,
            set_text: pango.get(c"pango_layout_set_text")?,
            set_font: pango.get(c"pango_layout_set_font_description")?,
            set_attributes: pango.get(c"pango_layout_set_attributes")?,
            pixel_size: pango.get(c"pango_layout_get_pixel_size")?,
            get_size: pango.get(c"pango_layout_get_size")?,
            font_new: pango.get(c"pango_font_description_new")?,
            font_free: pango.get(c"pango_font_description_free")?,
            font_family: pango.get(c"pango_font_description_set_family")?,
            font_size: pango.get(c"pango_font_description_set_absolute_size")?,
            font_weight: pango.get(c"pango_font_description_set_weight")?,
            attr_list_new: pango.get(c"pango_attr_list_new")?,
            attr_list_unref: pango.get(c"pango_attr_list_unref")?,
            attr_list_insert: pango.get(c"pango_attr_list_insert")?,
            letter_spacing: pango.get(c"pango_attr_letter_spacing_new")?,
            object_unref: gobject.get(c"g_object_unref")?,
            _libs: [cairo, pango, pangocairo, gobject],
        })
    }
}

pub fn api() -> io::Result<&'static Api> {
    API.get_or_init(|| load_api().map_err(|err| err.to_string()))
        .as_ref()
        .map_err(|err| io::Error::new(io::ErrorKind::NotFound, err.clone()))
}

fn weight(weight: Weight) -> c_int {
    match weight {
        Weight::Regular => 400,
        Weight::Medium => 500,
        Weight::Semibold => 600,
    }
}

pub struct Painter {
    api: &'static Api,
    cr: Cr,
}

impl Painter {
    pub fn new(api: &'static Api, cr: Cr) -> Painter {
        Painter { api, cr }
    }

    fn layout(&self, text: &str, style: &TextStyle) -> Layout {
        let api = self.api;
        let text = CString::new(text.replace('\0', "")).unwrap();
        unsafe {
            let layout = (api.create_layout)(self.cr);
            let font = (api.font_new)();
            (api.font_family)(
                font,
                match style.face {
                    Face::Ui => UI_FAMILY.as_ptr(),
                    Face::Mono => MONO_FAMILY.as_ptr(),
                },
            );
            (api.font_size)(font, style.size as f64 * PANGO_SCALE);
            (api.font_weight)(font, weight(style.weight));
            (api.set_font)(layout, font);
            (api.font_free)(font);
            if style.tracking != 0.0 {
                let attrs = (api.attr_list_new)();
                let spacing = (style.tracking * style.size) as f64 * PANGO_SCALE;
                (api.attr_list_insert)(attrs, (api.letter_spacing)(spacing as c_int));
                (api.set_attributes)(layout, attrs);
                (api.attr_list_unref)(attrs);
            }
            (api.set_text)(layout, text.as_ptr(), -1);
            layout
        }
    }

    fn color(&self, color: Rgba) {
        unsafe { (self.api.set_source_rgba)(self.cr, color.r as f64, color.g as f64, color.b as f64, color.a as f64) };
    }

    fn rounded_path(&self, rect: Rect, radius: f32) {
        let api = self.api;
        let (x, y, w, h) = (rect.x as f64, rect.y as f64, rect.w as f64, rect.h as f64);
        let r = (radius as f64).min(w / 2.0).min(h / 2.0);
        let quarter = std::f64::consts::FRAC_PI_2;
        unsafe {
            (api.new_path)(self.cr);
            (api.arc)(self.cr, x + w - r, y + r, r, -quarter, 0.0);
            (api.arc)(self.cr, x + w - r, y + h - r, r, 0.0, quarter);
            (api.arc)(self.cr, x + r, y + h - r, r, quarter, 2.0 * quarter);
            (api.arc)(self.cr, x + r, y + r, r, 2.0 * quarter, 3.0 * quarter);
            (api.close_path)(self.cr);
        }
    }

    fn ops_path(&self, ops: &[PathOp]) {
        let api = self.api;
        let mut current = (0.0f64, 0.0f64);
        unsafe {
            (api.new_path)(self.cr);
            for op in ops {
                match *op {
                    PathOp::Move(x, y) => {
                        current = (x as f64, y as f64);
                        (api.move_to)(self.cr, current.0, current.1);
                    }
                    PathOp::Line(x, y) => {
                        current = (x as f64, y as f64);
                        (api.line_to)(self.cr, current.0, current.1);
                    }
                    PathOp::Quad(cx, cy, x, y) => {
                        let (cx, cy, x, y) = (cx as f64, cy as f64, x as f64, y as f64);
                        let c1 = (
                            current.0 + 2.0 / 3.0 * (cx - current.0),
                            current.1 + 2.0 / 3.0 * (cy - current.1),
                        );
                        let c2 = (x + 2.0 / 3.0 * (cx - x), y + 2.0 / 3.0 * (cy - y));
                        (api.curve_to)(self.cr, c1.0, c1.1, c2.0, c2.1, x, y);
                        current = (x, y);
                    }
                    PathOp::Close => (api.close_path)(self.cr),
                }
            }
        }
    }

    fn finish(&self, fill: Option<Rgba>, stroke: Option<Stroke>) {
        let api = self.api;
        unsafe {
            if let Some(fill) = fill {
                self.color(fill);
                (api.fill_preserve)(self.cr);
            }
            if let Some(stroke) = stroke {
                self.color(stroke.color);
                (api.set_line_width)(self.cr, stroke.width as f64);
                (api.set_line_cap)(self.cr, LINE_CAP_ROUND);
                (api.set_line_join)(self.cr, LINE_JOIN_ROUND);
                if stroke.dashed {
                    (api.set_dash)(self.cr, DASH.as_ptr(), DASH.len() as c_int, 0.0);
                }
                (api.stroke)(self.cr);
                (api.set_dash)(self.cr, std::ptr::null(), 0, 0.0);
            }
            (api.new_path)(self.cr);
        }
    }

    fn with_stops(&self, pattern: Pattern, stops: &[(f32, Rgba)]) {
        let api = self.api;
        unsafe {
            for (offset, color) in stops {
                (api.add_stop)(
                    pattern,
                    *offset as f64,
                    color.r as f64,
                    color.g as f64,
                    color.b as f64,
                    color.a as f64,
                );
            }
            (api.set_source)(self.cr, pattern);
            (api.fill)(self.cr);
            (api.pattern_destroy)(pattern);
        }
    }

    pub fn clear(&self) {
        unsafe {
            (self.api.set_operator)(self.cr, OPERATOR_SOURCE);
            (self.api.set_source_rgba)(self.cr, 0.0, 0.0, 0.0, 0.0);
            (self.api.paint)(self.cr);
            (self.api.set_operator)(self.cr, OPERATOR_OVER);
        }
    }

    pub fn blit(&self, image: &Image) {
        let api = self.api;
        unsafe {
            (api.surface_flush)(image.surface);
            (api.set_operator)(self.cr, OPERATOR_SOURCE);
            (api.set_source_surface)(self.cr, image.surface, 0.0, 0.0);
            (api.paint)(self.cr);
            (api.set_operator)(self.cr, OPERATOR_OVER);
        }
    }

    pub fn scale(&self, by: f32) {
        unsafe { (self.api.scale)(self.cr, by as f64, by as f64) };
    }

    pub fn translate(&self, x: f32, y: f32) {
        unsafe { (self.api.translate)(self.cr, x as f64, y as f64) };
    }

    pub fn draw(&self, scene: &Scene) {
        let api = self.api;
        for shape in &scene.shapes {
            match shape {
                Shape::Rounded {
                    rect,
                    radius,
                    fill,
                    stroke,
                } => {
                    self.rounded_path(*rect, *radius);
                    self.finish(*fill, *stroke);
                }
                Shape::Gradient { rect, radius, stops } => {
                    self.rounded_path(*rect, *radius);
                    let pattern = unsafe { (api.linear)(0.0, rect.y as f64, 0.0, rect.bottom() as f64) };
                    self.with_stops(pattern, stops);
                }
                Shape::Glow { cx, cy, radius, stops } => {
                    let (cx, cy, r) = (*cx as f64, *cy as f64, *radius as f64);
                    unsafe {
                        (api.new_path)(self.cr);
                        (api.arc)(self.cr, cx, cy, r, 0.0, std::f64::consts::TAU);
                    }
                    let pattern = unsafe { (api.radial)(cx, cy, 0.0, cx, cy, r) };
                    self.with_stops(pattern, stops);
                }
                Shape::Path { ops, fill, stroke } => {
                    self.ops_path(ops);
                    self.finish(*fill, *stroke);
                }
                Shape::Text {
                    x,
                    center_y,
                    text,
                    style,
                } => {
                    let layout = self.layout(text, style);
                    let (mut width, mut height) = (0, 0);
                    unsafe {
                        (api.pixel_size)(layout, &mut width, &mut height);
                        self.color(style.color);
                        (api.move_to)(self.cr, *x as f64, *center_y as f64 - height as f64 / 2.0);
                        (api.update_layout)(self.cr, layout);
                        (api.show_layout)(self.cr, layout);
                        (api.new_path)(self.cr);
                        (api.object_unref)(layout);
                    }
                }
                Shape::Clip { rect, radius } => unsafe {
                    (api.save)(self.cr);
                    if *radius > 0.0 {
                        self.rounded_path(*rect, *radius);
                    } else {
                        (api.new_path)(self.cr);
                        (api.rectangle)(self.cr, rect.x as f64, rect.y as f64, rect.w as f64, rect.h as f64);
                    }
                    (api.clip)(self.cr);
                },
                Shape::Unclip => unsafe { (api.restore)(self.cr) },
            }
        }
    }
}

impl Measure for Painter {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        let layout = self.layout(text, style);
        let (mut width, mut height) = (0, 0);
        unsafe {
            (self.api.get_size)(layout, &mut width, &mut height);
            (self.api.object_unref)(layout);
        }
        width as f32 / PANGO_SCALE as f32
    }
}

pub struct Image {
    api: &'static Api,
    surface: Surface,
    cr: Cr,
}

impl Image {
    pub fn new(width: i32, height: i32) -> io::Result<Image> {
        let api = api()?;
        let surface = unsafe { (api.image_surface_create)(FORMAT_ARGB32, width, height) };
        let cr = unsafe { (api.create)(surface) };
        Ok(Image { api, surface, cr })
    }

    pub fn painter(&self) -> Painter {
        Painter::new(self.api, self.cr)
    }

    pub fn save_png(&self, path: &std::path::Path) -> io::Result<()> {
        let path = CString::new(path.to_string_lossy().into_owned()).map_err(io::Error::other)?;
        unsafe { (self.api.surface_flush)(self.surface) };
        match unsafe { (self.api.write_to_png)(self.surface, path.as_ptr()) } {
            0 => Ok(()),
            status => Err(io::Error::other(format!(
                "cairo could not write the png (status {status})"
            ))),
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            (self.api.destroy)(self.cr);
            (self.api.surface_destroy)(self.surface);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::{HEIGHT, WIDTH, build};
    use super::super::model::{Devices, Input, Key, PeerEntry, Picker, Platform, Popover, Snapshot, Target, View};
    use super::super::scene::{Rect, Scene, Shape};
    use super::super::theme::{Appearance, Theme, hex};
    use super::*;
    use crate::bridge::Levels;
    use std::time::{Duration, Instant};

    const SCALE: f32 = 2.0;
    const MARGIN: f32 = 40.0;

    fn snapshot(online: bool) -> Snapshot {
        Snapshot {
            own_code: "482913".into(),
            online,
            paired: online,
            paired_id: online.then_some(7),
            peer_name: online.then(|| "studio-desktop".into()),
            peer_addr: online.then(|| "192.168.1.24".into()),
            latency: Some(Duration::from_micros(3800)),
            levels: Levels { out: 0.4, input: 0.18 },
            send_system: true,
            send_mic: online,
            autostart: true,
            mic_output: Some("blackhole".into()),
            peers: vec![
                PeerEntry {
                    id: 7,
                    name: "studio-desktop".into(),
                    addr: "192.168.1.24".into(),
                    code: "731045".into(),
                },
                PeerEntry {
                    id: 8,
                    name: "thinkpad-x1".into(),
                    addr: "192.168.1.31".into(),
                    code: "220981".into(),
                },
            ],
            ..Snapshot::default()
        }
    }

    fn devices() -> Devices {
        let device = |id: &str, name: &str| audio::Device {
            id: id.into(),
            name: name.into(),
        };
        Devices {
            outputs: vec![
                device("speakers", "Built-in Audio Analog Stereo"),
                device("blackhole", "BlackHole 2ch"),
                device("hdmi", "LG UltraFine Display HDMI / DisplayPort 2 Output"),
            ],
            inputs: vec![
                device("mic", "Built-in Audio Analog Stereo"),
                device("mv7", "Shure MV7"),
            ],
        }
    }

    fn backdrop(appearance: Appearance) -> Scene {
        let rect = Rect::new(0.0, 0.0, WIDTH + 2.0 * MARGIN, HEIGHT + 2.0 * MARGIN);
        let stops = match appearance {
            Appearance::Dark => vec![
                (0.0, hex(0x120F2B)),
                (0.4, hex(0x2A1F5C)),
                (0.7, hex(0x6A3A7C)),
                (0.9, hex(0xD2707A)),
                (1.0, hex(0xF4B06A)),
            ],
            Appearance::Light => vec![(0.0, hex(0xF5F1EA)), (1.0, hex(0xE9DFD3))],
        };
        Scene {
            shapes: vec![Shape::Gradient {
                rect,
                radius: 0.0,
                stops,
            }],
            ..Scene::default()
        }
    }

    fn render(name: &str, appearance: Appearance, online: bool, steps: &[Target], keys: &[Key]) {
        let dir = std::env::var_os("VESPER_SNAPSHOTS").expect("set VESPER_SNAPSHOTS to an output folder");
        let size = |n: f32| ((n + 2.0 * MARGIN) * SCALE) as i32;
        let image = Image::new(size(WIDTH), size(HEIGHT)).unwrap();
        let painter = image.painter();
        painter.scale(SCALE);
        painter.draw(&backdrop(appearance));
        painter.translate(MARGIN, MARGIN);
        let theme = Theme::new(appearance, false);
        let now = Instant::now();
        let mut pop = Popover::new(snapshot(online), devices(), Platform::Linux, true, now);
        pop.scene = build(&pop, &theme, &painter, now);
        for target in steps {
            let hit = pop
                .scene
                .hits
                .iter()
                .find(|hit| hit.target == *target)
                .copied()
                .unwrap();
            pop.input(Input::Press(hit.rect.x + 2.0, hit.rect.center_y()), now);
            pop.input(Input::Release(hit.rect.x + 2.0, hit.rect.center_y()), now);
            pop.scene = build(&pop, &theme, &painter, now);
        }
        for key in keys {
            pop.input(Input::Key(*key), now);
            pop.scene = build(&pop, &theme, &painter, now);
        }
        if pop.view == View::Main && !steps.is_empty() {
            pop.hover = None;
        }
        painter.draw(&build(&pop, &theme, &painter, now));
        image
            .save_png(&std::path::Path::new(&dir).join(format!("{name}.png")))
            .unwrap();
    }

    #[test]
    #[ignore]
    fn renders_snapshots() {
        for (appearance, tag) in [(Appearance::Dark, "dark"), (Appearance::Light, "light")] {
            render(&format!("{tag}-connected"), appearance, true, &[], &[]);
            render(&format!("{tag}-waiting"), appearance, false, &[], &[]);
            render(
                &format!("{tag}-peer"),
                appearance,
                true,
                &[Target::Nav(Picker::Peer)],
                &[],
            );
            render(
                &format!("{tag}-output"),
                appearance,
                true,
                &[Target::Nav(Picker::Output)],
                &[],
            );
            render(
                &format!("{tag}-mic-output"),
                appearance,
                true,
                &[Target::Nav(Picker::MicOutput)],
                &[],
            );
            render(
                &format!("{tag}-code"),
                appearance,
                false,
                &[Target::Nav(Picker::Peer), Target::EnterCode],
                &[Key::Char('4'), Key::Char('8'), Key::Char('2'), Key::Char('9')],
            );
            render(&format!("{tag}-focus"), appearance, true, &[], &[Key::Down, Key::Down]);
        }
    }
}
