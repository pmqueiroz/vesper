use super::scene::{Face, Measure, PathOp, Rect, Scene, Shape, Stroke, TextStyle, Weight};
use super::theme::Rgba;
use std::ffi::c_void;
use std::io;

type Com = *mut c_void;
type Hresult = i32;

const D2D1_FACTORY_TYPE_SINGLE_THREADED: u32 = 0;
const DWRITE_FACTORY_TYPE_SHARED: u32 = 0;
const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
const D2D1_ALPHA_MODE_PREMULTIPLIED: u32 = 1;
const D2D1_FIGURE_BEGIN_FILLED: u32 = 0;
const D2D1_FIGURE_BEGIN_HOLLOW: u32 = 1;
const D2D1_FIGURE_END_OPEN: u32 = 0;
const D2D1_FIGURE_END_CLOSED: u32 = 1;
const D2D1_CAP_STYLE_ROUND: u32 = 2;
const D2D1_LINE_JOIN_ROUND: u32 = 2;
const D2D1_DASH_STYLE_CUSTOM: u32 = 5;
const D2D1_ANTIALIAS_MODE_PER_PRIMITIVE: u32 = 0;
const DWRITE_FONT_STYLE_NORMAL: u32 = 0;
const DWRITE_FONT_STRETCH_NORMAL: u32 = 5;
const DWRITE_WORD_WRAPPING_NO_WRAP: u32 = 1;
const NO_LIMIT: f32 = 100_000.0;
const DASHES: [f32; 2] = [2.0, 2.0];

const IID_D2D1_FACTORY: Guid = Guid(
    0x06152247,
    0x6f50,
    0x465a,
    [0x92, 0x45, 0x11, 0x8b, 0xfd, 0x3b, 0x60, 0x07],
);
const IID_DWRITE_FACTORY: Guid = Guid(
    0xb859ee5a,
    0xd838,
    0x4b5b,
    [0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48],
);

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[repr(C)]
#[derive(Clone, Copy)]
struct Color {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RectF {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RoundedRect {
    rect: RectF,
    rx: f32,
    ry: f32,
}

#[repr(C)]
struct GradientStop {
    position: f32,
    color: Color,
}

#[repr(C)]
struct LinearProps {
    start: Point,
    end: Point,
}

#[repr(C)]
struct RadialProps {
    center: Point,
    offset: Point,
    rx: f32,
    ry: f32,
}

#[repr(C)]
struct StrokeProps {
    start_cap: u32,
    end_cap: u32,
    dash_cap: u32,
    line_join: u32,
    miter_limit: f32,
    dash_style: u32,
    dash_offset: f32,
}

#[repr(C)]
struct PixelFormat {
    format: u32,
    alpha: u32,
}

#[repr(C)]
struct TargetProps {
    kind: u32,
    pixel_format: PixelFormat,
    dpi_x: f32,
    dpi_y: f32,
    usage: u32,
    min_level: u32,
}

#[repr(C)]
struct HwndTargetProps {
    hwnd: *mut c_void,
    width: u32,
    height: u32,
    present: u32,
}

#[repr(C)]
#[derive(Default)]
struct TextMetrics {
    left: f32,
    top: f32,
    width: f32,
    width_with_trailing: f32,
    height: f32,
    layout_width: f32,
    layout_height: f32,
    max_depth: u32,
    line_count: u32,
}

#[link(name = "d2d1")]
unsafe extern "system" {
    fn D2D1CreateFactory(kind: u32, iid: *const Guid, options: *const c_void, factory: *mut Com) -> Hresult;
}

#[link(name = "dwrite")]
unsafe extern "system" {
    fn DWriteCreateFactory(kind: u32, iid: *const Guid, factory: *mut Com) -> Hresult;
}

macro_rules! com {
    ($object:expr, $index:expr, fn($($ty:ty),*) -> $ret:ty $(, $arg:expr)*) => {{
        let object = $object;
        let table = unsafe { *(object as *const *const usize) };
        let method: unsafe extern "system" fn(Com $(, $ty)*) -> $ret =
            unsafe { std::mem::transmute(*table.add($index)) };
        unsafe { method(object $(, $arg)*) }
    }};
}

fn release(object: Com) {
    if !object.is_null() {
        com!(object, 2, fn() -> u32);
    }
}

fn check(result: Hresult, what: &str) -> io::Result<()> {
    if result >= 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!("{what} failed (0x{:08x})", result as u32)))
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn color(c: Rgba) -> Color {
    Color {
        r: c.r,
        g: c.g,
        b: c.b,
        a: c.a,
    }
}

fn rect_f(rect: Rect) -> RectF {
    RectF {
        left: rect.x,
        top: rect.y,
        right: rect.right(),
        bottom: rect.bottom(),
    }
}

pub struct Fonts {
    write: Com,
    ui: Vec<u16>,
    mono: Vec<u16>,
}

impl Fonts {
    pub fn new() -> io::Result<Fonts> {
        let mut write: Com = std::ptr::null_mut();
        check(
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, &IID_DWRITE_FACTORY, &mut write) },
            "DWriteCreateFactory",
        )?;
        let mut fonts = Fonts {
            write,
            ui: wide("Segoe UI"),
            mono: wide("Consolas"),
        };
        if fonts.has("Segoe UI Variable Text") {
            fonts.ui = wide("Segoe UI Variable Text");
        }
        if fonts.has("Cascadia Mono") {
            fonts.mono = wide("Cascadia Mono");
        }
        Ok(fonts)
    }

    fn has(&self, family: &str) -> bool {
        let mut collection: Com = std::ptr::null_mut();
        if com!(self.write, 3, fn(*mut Com, i32) -> Hresult, &mut collection, 0) < 0 || collection.is_null() {
            return false;
        }
        let name = wide(family);
        let (mut index, mut exists) = (0u32, 0i32);
        let found = com!(
            collection,
            5,
            fn(*const u16, *mut u32, *mut i32) -> Hresult,
            name.as_ptr(),
            &mut index,
            &mut exists
        );
        release(collection);
        found >= 0 && exists != 0
    }

    fn layout(&self, text: &str, style: &TextStyle) -> Option<Com> {
        let family = match style.face {
            Face::Ui => &self.ui,
            Face::Mono => &self.mono,
        };
        let weight = match style.weight {
            Weight::Regular => 400u32,
            Weight::Medium => 500,
            Weight::Semibold => 600,
        };
        let locale = wide("en-us");
        let mut format: Com = std::ptr::null_mut();
        let made = com!(
            self.write,
            15,
            fn(*const u16, Com, u32, u32, u32, f32, *const u16, *mut Com) -> Hresult,
            family.as_ptr(),
            std::ptr::null_mut(),
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            style.size,
            locale.as_ptr(),
            &mut format
        );
        if made < 0 {
            return None;
        }
        com!(format, 5, fn(u32) -> Hresult, DWRITE_WORD_WRAPPING_NO_WRAP);
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut layout: Com = std::ptr::null_mut();
        let made = com!(
            self.write,
            18,
            fn(*const u16, u32, Com, f32, f32, *mut Com) -> Hresult,
            text.as_ptr(),
            text.len() as u32,
            format,
            NO_LIMIT,
            NO_LIMIT,
            &mut layout
        );
        release(format);
        (made >= 0).then_some(layout)
    }

    fn metrics(layout: Com) -> TextMetrics {
        let mut metrics = TextMetrics::default();
        com!(layout, 60, fn(*mut TextMetrics) -> Hresult, &mut metrics);
        metrics
    }
}

impl Measure for Fonts {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        let Some(layout) = self.layout(text, style) else {
            return 0.0;
        };
        let width = Self::metrics(layout).width_with_trailing;
        release(layout);
        width
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        release(self.write);
    }
}

pub struct Target {
    factory: Com,
    target: Com,
    dashed: Com,
}

impl Target {
    pub fn new(hwnd: *mut c_void, width: u32, height: u32, dpi: f32) -> io::Result<Target> {
        let mut factory: Com = std::ptr::null_mut();
        check(
            unsafe {
                D2D1CreateFactory(
                    D2D1_FACTORY_TYPE_SINGLE_THREADED,
                    &IID_D2D1_FACTORY,
                    std::ptr::null(),
                    &mut factory,
                )
            },
            "D2D1CreateFactory",
        )?;
        let props = TargetProps {
            kind: 0,
            pixel_format: PixelFormat {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alpha: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpi_x: dpi,
            dpi_y: dpi,
            usage: 0,
            min_level: 0,
        };
        let hwnd_props = HwndTargetProps {
            hwnd,
            width,
            height,
            present: 0,
        };
        let mut target: Com = std::ptr::null_mut();
        let made = com!(
            factory,
            14,
            fn(*const TargetProps, *const HwndTargetProps, *mut Com) -> Hresult,
            &props,
            &hwnd_props,
            &mut target
        );
        if let Err(err) = check(made, "CreateHwndRenderTarget") {
            release(factory);
            return Err(err);
        }
        let stroke = StrokeProps {
            start_cap: D2D1_CAP_STYLE_ROUND,
            end_cap: D2D1_CAP_STYLE_ROUND,
            dash_cap: D2D1_CAP_STYLE_ROUND,
            line_join: D2D1_LINE_JOIN_ROUND,
            miter_limit: 10.0,
            dash_style: D2D1_DASH_STYLE_CUSTOM,
            dash_offset: 0.0,
        };
        let mut dashed: Com = std::ptr::null_mut();
        com!(
            factory,
            11,
            fn(*const StrokeProps, *const f32, u32, *mut Com) -> Hresult,
            &stroke,
            DASHES.as_ptr(),
            DASHES.len() as u32,
            &mut dashed
        );
        com!(target, 32, fn(u32) -> (), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        Ok(Target {
            factory,
            target,
            dashed,
        })
    }

    fn brush(&self, c: Rgba) -> Com {
        let mut brush: Com = std::ptr::null_mut();
        let c = color(c);
        com!(
            self.target,
            8,
            fn(*const Color, *const c_void, *mut Com) -> Hresult,
            &c,
            std::ptr::null(),
            &mut brush
        );
        brush
    }

    fn gradient_stops(&self, stops: &[(f32, Rgba)]) -> Com {
        let stops: Vec<GradientStop> = stops
            .iter()
            .map(|(position, c)| GradientStop {
                position: *position,
                color: color(*c),
            })
            .collect();
        let mut collection: Com = std::ptr::null_mut();
        com!(
            self.target,
            9,
            fn(*const GradientStop, u32, u32, u32, *mut Com) -> Hresult,
            stops.as_ptr(),
            stops.len() as u32,
            0,
            0,
            &mut collection
        );
        collection
    }

    fn rounded(rect: Rect, radius: f32) -> RoundedRect {
        let radius = radius.min(rect.w / 2.0).min(rect.h / 2.0).max(0.0);
        RoundedRect {
            rect: rect_f(rect),
            rx: radius,
            ry: radius,
        }
    }

    fn path(&self, ops: &[PathOp], filled: bool) -> Com {
        let mut geometry: Com = std::ptr::null_mut();
        com!(self.factory, 10, fn(*mut Com) -> Hresult, &mut geometry);
        let mut sink: Com = std::ptr::null_mut();
        com!(geometry, 17, fn(*mut Com) -> Hresult, &mut sink);
        let begin = if filled {
            D2D1_FIGURE_BEGIN_FILLED
        } else {
            D2D1_FIGURE_BEGIN_HOLLOW
        };
        let mut open = false;
        for op in ops {
            match *op {
                PathOp::Move(x, y) => {
                    if open {
                        com!(sink, 8, fn(u32) -> (), D2D1_FIGURE_END_OPEN);
                    }
                    com!(sink, 5, fn(Point, u32) -> (), Point { x, y }, begin);
                    open = true;
                }
                PathOp::Line(x, y) => com!(sink, 10, fn(Point) -> (), Point { x, y }),
                PathOp::Quad(cx, cy, x, y) => {
                    let segment = [Point { x: cx, y: cy }, Point { x, y }];
                    com!(sink, 12, fn(*const Point) -> (), segment.as_ptr());
                }
                PathOp::Close => {
                    com!(sink, 8, fn(u32) -> (), D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
            }
        }
        if open {
            com!(sink, 8, fn(u32) -> (), D2D1_FIGURE_END_OPEN);
        }
        com!(sink, 9, fn() -> Hresult);
        release(sink);
        geometry
    }

    fn stroke_style(&self, stroke: &Stroke) -> Com {
        if stroke.dashed {
            self.dashed
        } else {
            std::ptr::null_mut()
        }
    }

    pub fn draw(&self, scene: &Scene, fonts: &Fonts) -> io::Result<()> {
        let target = self.target;
        com!(target, 48, fn() -> ());
        let clear = Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
        com!(target, 47, fn(*const Color) -> (), &clear);
        for shape in &scene.shapes {
            match shape {
                Shape::Rounded {
                    rect,
                    radius,
                    fill,
                    stroke,
                } => {
                    let rounded = Self::rounded(*rect, *radius);
                    if let Some(fill) = fill {
                        let brush = self.brush(*fill);
                        com!(target, 19, fn(*const RoundedRect, Com) -> (), &rounded, brush);
                        release(brush);
                    }
                    if let Some(stroke) = stroke {
                        let brush = self.brush(stroke.color);
                        com!(
                            target,
                            18,
                            fn(*const RoundedRect, Com, f32, Com) -> (),
                            &rounded,
                            brush,
                            stroke.width,
                            self.stroke_style(stroke)
                        );
                        release(brush);
                    }
                }
                Shape::Gradient { rect, radius, stops } => {
                    let collection = self.gradient_stops(stops);
                    let props = LinearProps {
                        start: Point { x: 0.0, y: rect.y },
                        end: Point {
                            x: 0.0,
                            y: rect.bottom(),
                        },
                    };
                    let mut brush: Com = std::ptr::null_mut();
                    com!(
                        target,
                        10,
                        fn(*const LinearProps, *const c_void, Com, *mut Com) -> Hresult,
                        &props,
                        std::ptr::null(),
                        collection,
                        &mut brush
                    );
                    com!(
                        target,
                        19,
                        fn(*const RoundedRect, Com) -> (),
                        &Self::rounded(*rect, *radius),
                        brush
                    );
                    release(brush);
                    release(collection);
                }
                Shape::Glow { cx, cy, radius, stops } => {
                    let collection = self.gradient_stops(stops);
                    let props = RadialProps {
                        center: Point { x: *cx, y: *cy },
                        offset: Point { x: 0.0, y: 0.0 },
                        rx: *radius,
                        ry: *radius,
                    };
                    let mut brush: Com = std::ptr::null_mut();
                    com!(
                        target,
                        11,
                        fn(*const RadialProps, *const c_void, Com, *mut Com) -> Hresult,
                        &props,
                        std::ptr::null(),
                        collection,
                        &mut brush
                    );
                    let disc = Self::rounded(Rect::new(cx - radius, cy - radius, 2.0 * radius, 2.0 * radius), *radius);
                    com!(target, 19, fn(*const RoundedRect, Com) -> (), &disc, brush);
                    release(brush);
                    release(collection);
                }
                Shape::Path { ops, fill, stroke } => {
                    let geometry = self.path(ops, fill.is_some());
                    if let Some(fill) = fill {
                        let brush = self.brush(*fill);
                        com!(
                            target,
                            23,
                            fn(Com, Com, Com) -> (),
                            geometry,
                            brush,
                            std::ptr::null_mut()
                        );
                        release(brush);
                    }
                    if let Some(stroke) = stroke {
                        let brush = self.brush(stroke.color);
                        com!(
                            target,
                            22,
                            fn(Com, Com, f32, Com) -> (),
                            geometry,
                            brush,
                            stroke.width,
                            self.stroke_style(stroke)
                        );
                        release(brush);
                    }
                    release(geometry);
                }
                Shape::Text {
                    x,
                    center_y,
                    text,
                    style,
                } => {
                    let Some(layout) = fonts.layout(text, style) else {
                        continue;
                    };
                    let metrics = Fonts::metrics(layout);
                    let brush = self.brush(style.color);
                    let origin = Point {
                        x: *x,
                        y: center_y - metrics.height / 2.0,
                    };
                    com!(target, 28, fn(Point, Com, Com, u32) -> (), origin, layout, brush, 0);
                    release(brush);
                    release(layout);
                }
                Shape::Clip { rect, .. } => {
                    com!(
                        target,
                        45,
                        fn(*const RectF, u32) -> (),
                        &rect_f(*rect),
                        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE
                    )
                }
                Shape::Unclip => com!(target, 46, fn() -> ()),
            }
        }
        let (mut tag1, mut tag2) = (0u64, 0u64);
        check(
            com!(target, 49, fn(*mut u64, *mut u64) -> Hresult, &mut tag1, &mut tag2),
            "EndDraw",
        )
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        release(self.dashed);
        release(self.target);
        release(self.factory);
    }
}
