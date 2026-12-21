use super::scene::{Face, Measure, PathOp, Rect, Scene, Shape, Stroke, TextStyle, Weight};
use super::theme::Rgba;
use crate::objc::{Id, class, msg};
use std::ffi::c_void;

type Ref = *const c_void;
type Context = *mut c_void;
type MutablePath = *mut c_void;

const UTF8: u32 = 0x0800_0100;
const FLOAT64: i64 = 6;
const FILL: i32 = 0;
const STROKE: i32 = 2;
const ROUND: i32 = 1;
const DASH: [f64; 2] = [3.0, 3.0];

#[repr(C)]
#[derive(Clone, Copy)]
struct CgRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Transform {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

#[repr(C)]
struct KeyCallbacks([u8; 48]);

#[repr(C)]
struct ValueCallbacks([u8; 40]);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: KeyCallbacks;
    static kCFTypeDictionaryValueCallBacks: ValueCallbacks;
    fn CFRelease(object: Ref);
    fn CFStringCreateWithBytes(alloc: Ref, bytes: *const u8, len: isize, encoding: u32, bom: bool) -> Ref;
    fn CFDictionaryCreate(
        alloc: Ref,
        keys: *const Ref,
        values: *const Ref,
        count: isize,
        key_callbacks: *const KeyCallbacks,
        value_callbacks: *const ValueCallbacks,
    ) -> Ref;
    fn CFNumberCreate(alloc: Ref, kind: i64, value: *const c_void) -> Ref;
    fn CFAttributedStringCreate(alloc: Ref, text: Ref, attributes: Ref) -> Ref;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGContextSaveGState(ctx: Context);
    fn CGContextRestoreGState(ctx: Context);
    fn CGContextSetRGBFillColor(ctx: Context, r: f64, g: f64, b: f64, a: f64);
    fn CGContextSetRGBStrokeColor(ctx: Context, r: f64, g: f64, b: f64, a: f64);
    fn CGContextSetLineWidth(ctx: Context, width: f64);
    fn CGContextSetLineCap(ctx: Context, cap: i32);
    fn CGContextSetLineJoin(ctx: Context, join: i32);
    fn CGContextSetLineDash(ctx: Context, phase: f64, lengths: *const f64, count: usize);
    fn CGContextAddPath(ctx: Context, path: Ref);
    fn CGContextDrawPath(ctx: Context, mode: i32);
    fn CGContextClip(ctx: Context);
    fn CGContextClipToRect(ctx: Context, rect: CgRect);
    fn CGContextSetTextMatrix(ctx: Context, transform: Transform);
    fn CGContextSetTextPosition(ctx: Context, x: f64, y: f64);
    fn CGContextDrawLinearGradient(ctx: Context, gradient: Ref, start: Point, end: Point, options: u32);
    fn CGContextDrawRadialGradient(
        ctx: Context,
        gradient: Ref,
        start: Point,
        start_radius: f64,
        end: Point,
        end_radius: f64,
        options: u32,
    );
    fn CGPathCreateMutable() -> MutablePath;
    fn CGPathMoveToPoint(path: MutablePath, transform: *const Transform, x: f64, y: f64);
    fn CGPathAddLineToPoint(path: MutablePath, transform: *const Transform, x: f64, y: f64);
    fn CGPathAddQuadCurveToPoint(path: MutablePath, transform: *const Transform, cx: f64, cy: f64, x: f64, y: f64);
    fn CGPathCloseSubpath(path: MutablePath);
    fn CGPathAddRoundedRect(path: MutablePath, transform: *const Transform, rect: CgRect, rx: f64, ry: f64);
    fn CGPathAddRect(path: MutablePath, transform: *const Transform, rect: CgRect);
    fn CGColorSpaceCreateDeviceRGB() -> Ref;
    fn CGGradientCreateWithColorComponents(
        space: Ref,
        components: *const f64,
        locations: *const f64,
        count: usize,
    ) -> Ref;
    fn CGColorCreateGenericRGB(r: f64, g: f64, b: f64, a: f64) -> Ref;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontAttributeName: Ref;
    static kCTForegroundColorAttributeName: Ref;
    static kCTKernAttributeName: Ref;
    fn CTLineCreateWithAttributedString(text: Ref) -> Ref;
    fn CTLineGetTypographicBounds(line: Ref, ascent: *mut f64, descent: *mut f64, leading: *mut f64) -> f64;
    fn CTLineDraw(line: Ref, ctx: Context);
}

fn font(style: &TextStyle) -> Id {
    let weight = match style.weight {
        Weight::Regular => 0.0,
        Weight::Medium => 0.23,
        Weight::Semibold => 0.3,
    };
    let selector = match style.face {
        Face::Ui => c"systemFontOfSize:weight:",
        Face::Mono => c"monospacedSystemFontOfSize:weight:",
    };
    msg!(Id; class(c"NSFont"), selector, style.size as f64 => f64, weight => f64)
}

struct Line {
    line: Ref,
    width: f64,
    ascent: f64,
    descent: f64,
}

impl Line {
    fn new(text: &str, style: &TextStyle) -> Line {
        unsafe {
            let string = CFStringCreateWithBytes(std::ptr::null(), text.as_ptr(), text.len() as isize, UTF8, false);
            let c = style.color;
            let color = CGColorCreateGenericRGB(c.r as f64, c.g as f64, c.b as f64, c.a as f64);
            let kern = (style.tracking * style.size) as f64;
            let kern = CFNumberCreate(std::ptr::null(), FLOAT64, (&raw const kern).cast());
            let keys = [
                kCTFontAttributeName,
                kCTForegroundColorAttributeName,
                kCTKernAttributeName,
            ];
            let values = [font(style) as Ref, color, kern];
            let attributes = CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                keys.len() as isize,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            let attributed = CFAttributedStringCreate(std::ptr::null(), string, attributes);
            let line = CTLineCreateWithAttributedString(attributed);
            let (mut ascent, mut descent, mut leading) = (0.0, 0.0, 0.0);
            let width = CTLineGetTypographicBounds(line, &mut ascent, &mut descent, &mut leading);
            for object in [attributed, attributes, kern, color, string] {
                CFRelease(object);
            }
            Line {
                line,
                width,
                ascent,
                descent,
            }
        }
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        unsafe { CFRelease(self.line) };
    }
}

pub struct Text;

impl Measure for Text {
    fn width(&self, text: &str, style: &TextStyle) -> f32 {
        Line::new(text, style).width as f32
    }
}

fn cg(rect: Rect) -> CgRect {
    CgRect {
        x: rect.x as f64,
        y: rect.y as f64,
        w: rect.w as f64,
        h: rect.h as f64,
    }
}

pub struct Quartz(Context);

impl Quartz {
    pub fn new(ctx: *mut c_void) -> Quartz {
        Quartz(ctx)
    }

    fn rounded(&self, rect: Rect, radius: f32) -> MutablePath {
        let radius = (radius as f64)
            .min(rect.w as f64 / 2.0)
            .min(rect.h as f64 / 2.0)
            .max(0.0);
        unsafe {
            let path = CGPathCreateMutable();
            if radius > 0.0 {
                CGPathAddRoundedRect(path, std::ptr::null(), cg(rect), radius, radius);
            } else {
                CGPathAddRect(path, std::ptr::null(), cg(rect));
            }
            path
        }
    }

    fn ops(&self, ops: &[PathOp]) -> MutablePath {
        unsafe {
            let path = CGPathCreateMutable();
            let none = std::ptr::null();
            for op in ops {
                match *op {
                    PathOp::Move(x, y) => CGPathMoveToPoint(path, none, x as f64, y as f64),
                    PathOp::Line(x, y) => CGPathAddLineToPoint(path, none, x as f64, y as f64),
                    PathOp::Quad(cx, cy, x, y) => {
                        CGPathAddQuadCurveToPoint(path, none, cx as f64, cy as f64, x as f64, y as f64)
                    }
                    PathOp::Close => CGPathCloseSubpath(path),
                }
            }
            path
        }
    }

    fn paint(&self, path: MutablePath, fill: Option<Rgba>, stroke: Option<Stroke>) {
        let ctx = self.0;
        unsafe {
            if let Some(c) = fill {
                CGContextSetRGBFillColor(ctx, c.r as f64, c.g as f64, c.b as f64, c.a as f64);
                CGContextAddPath(ctx, path);
                CGContextDrawPath(ctx, FILL);
            }
            if let Some(stroke) = stroke {
                let c = stroke.color;
                CGContextSetRGBStrokeColor(ctx, c.r as f64, c.g as f64, c.b as f64, c.a as f64);
                CGContextSetLineWidth(ctx, stroke.width as f64);
                CGContextSetLineCap(ctx, ROUND);
                CGContextSetLineJoin(ctx, ROUND);
                if stroke.dashed {
                    CGContextSetLineDash(ctx, 0.0, DASH.as_ptr(), DASH.len());
                }
                CGContextAddPath(ctx, path);
                CGContextDrawPath(ctx, STROKE);
                CGContextSetLineDash(ctx, 0.0, std::ptr::null(), 0);
            }
            CFRelease(path);
        }
    }

    fn gradient(stops: &[(f32, Rgba)]) -> Ref {
        let components: Vec<f64> = stops
            .iter()
            .flat_map(|(_, c)| [c.r as f64, c.g as f64, c.b as f64, c.a as f64])
            .collect();
        let locations: Vec<f64> = stops.iter().map(|(offset, _)| *offset as f64).collect();
        unsafe {
            let space = CGColorSpaceCreateDeviceRGB();
            let gradient =
                CGGradientCreateWithColorComponents(space, components.as_ptr(), locations.as_ptr(), stops.len());
            CFRelease(space);
            gradient
        }
    }

    pub fn draw(&self, scene: &Scene) {
        let ctx = self.0;
        for shape in &scene.shapes {
            match shape {
                Shape::Rounded {
                    rect,
                    radius,
                    fill,
                    stroke,
                } => self.paint(self.rounded(*rect, *radius), *fill, *stroke),
                Shape::Gradient { rect, radius, stops } => unsafe {
                    CGContextSaveGState(ctx);
                    let path = self.rounded(*rect, *radius);
                    CGContextAddPath(ctx, path);
                    CGContextClip(ctx);
                    CFRelease(path);
                    let gradient = Self::gradient(stops);
                    let start = Point {
                        x: 0.0,
                        y: rect.y as f64,
                    };
                    let end = Point {
                        x: 0.0,
                        y: rect.bottom() as f64,
                    };
                    CGContextDrawLinearGradient(ctx, gradient, start, end, 0);
                    CFRelease(gradient);
                    CGContextRestoreGState(ctx);
                },
                Shape::Glow { cx, cy, radius, stops } => unsafe {
                    let gradient = Self::gradient(stops);
                    let center = Point {
                        x: *cx as f64,
                        y: *cy as f64,
                    };
                    CGContextDrawRadialGradient(ctx, gradient, center, 0.0, center, *radius as f64, 0);
                    CFRelease(gradient);
                },
                Shape::Path { ops, fill, stroke } => self.paint(self.ops(ops), *fill, *stroke),
                Shape::Text {
                    x,
                    center_y,
                    text,
                    style,
                } => unsafe {
                    let line = Line::new(text, style);
                    let flip = Transform {
                        a: 1.0,
                        b: 0.0,
                        c: 0.0,
                        d: -1.0,
                        tx: 0.0,
                        ty: 0.0,
                    };
                    CGContextSetTextMatrix(ctx, flip);
                    let baseline = *center_y as f64 + (line.ascent - line.descent) / 2.0;
                    CGContextSetTextPosition(ctx, *x as f64, baseline);
                    CTLineDraw(line.line, ctx);
                },
                Shape::Clip { rect, radius } => unsafe {
                    CGContextSaveGState(ctx);
                    if *radius > 0.0 {
                        let path = self.rounded(*rect, *radius);
                        CGContextAddPath(ctx, path);
                        CGContextClip(ctx);
                        CFRelease(path);
                    } else {
                        CGContextClipToRect(ctx, cg(*rect));
                    }
                },
                Shape::Unclip => unsafe { CGContextRestoreGState(ctx) },
            }
        }
    }
}
