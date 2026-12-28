use std::collections::HashSet;

use cairo::{Context, Extend, Filter, FontSlant, FontWeight, Format, ImageSurface, SurfacePattern};
use gtk::gdk::prelude::*;

use crate::metric::Scenario;
use crate::sensors::LiveSnapshot;
pub use crate::theme::METER_TRACK;
use crate::theme::{
    BackdropFill, Color, Content, Element, Guides, Item, MAX_SHAPE_LINE_WIDTH, Point, Presentation,
    RadialDecoration, RadialStyle, Rect, Shape, ShapeStyle, Size, TextAlign, Theme, VerticalAlign,
    radial_text_rect, radial_width,
};

pub use crate::theme::DEFAULT_FONT as MONITOR_FONT;
pub const METRIC_LABEL: Color = [178, 193, 214];
const GUIDE_COLOR: Color = [154, 184, 255];
const REFERENCE_COLOR: Color = [255, 202, 123];

#[derive(Clone, Copy)]
pub struct CanvasZoom {
    factor: f64,
    center_x: f64,
    center_y: f64,
}

impl Default for CanvasZoom {
    fn default() -> Self {
        Self {
            factor: 1.0,
            center_x: 0.5,
            center_y: 0.5,
        }
    }
}

impl CanvasZoom {
    const MAX_SCALE: f64 = 12.0;

    pub fn is_zoomed_in(self) -> bool {
        self.factor > 1.0
    }

    pub fn viewport(self, area: Size, screen: Size) -> Viewport {
        let scale = (Viewport::fit_scale(area, screen) * self.factor).min(Self::MAX_SCALE);
        Viewport {
            x: canvas_origin(area.width, f64::from(screen.width) * scale, self.center_x),
            y: canvas_origin(area.height, f64::from(screen.height) * scale, self.center_y),
            scale,
            screen,
        }
    }

    pub fn scrolled(self, area: Size, screen: Size, cursor: (f64, f64), delta: f64) -> Self {
        let before = self.viewport(area, screen);
        let fit_scale = Viewport::fit_scale(area, screen);
        let scale = (before.scale * 1.2_f64.powf(-delta))
            .clamp(fit_scale * 0.5, (fit_scale * 16.0).min(Self::MAX_SCALE));
        if scale == before.scale {
            return self;
        }
        let ratio = scale / before.scale;
        let (x, y) = cursor;
        let origin_x = x - (x - before.x) * ratio;
        let origin_y = y - (y - before.y) * ratio;
        Self {
            factor: scale / fit_scale,
            center_x: canvas_center(area.width, f64::from(screen.width) * scale, origin_x),
            center_y: canvas_center(area.height, f64::from(screen.height) * scale, origin_y),
        }
    }

    pub fn panned(self, area: Size, screen: Size, dx: f64, dy: f64) -> Self {
        if !self.is_zoomed_in() {
            return self;
        }
        let viewport = self.viewport(area, screen);
        Self {
            center_x: canvas_center(
                area.width,
                f64::from(screen.width) * viewport.scale,
                viewport.x + dx,
            ),
            center_y: canvas_center(
                area.height,
                f64::from(screen.height) * viewport.scale,
                viewport.y + dy,
            ),
            ..self
        }
    }

    pub fn centered(self, screen: Size, point: Point) -> Self {
        Self {
            center_x: f64::from(point.x) / f64::from(screen.width),
            center_y: f64::from(point.y) / f64::from(screen.height),
            ..self
        }
    }
}

fn canvas_origin(area: i32, scaled: f64, center: f64) -> f64 {
    let remaining = f64::from(area) - scaled;
    (f64::from(area) / 2.0 - scaled * center).clamp(remaining.min(0.0), remaining.max(0.0))
}

fn canvas_center(area: i32, scaled: f64, origin: f64) -> f64 {
    let remaining = f64::from(area) - scaled;
    (f64::from(area) / 2.0 - origin.clamp(remaining.min(0.0), remaining.max(0.0))) / scaled
}

#[derive(Clone, Copy)]
pub struct Viewport {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub screen: Size,
}

impl Viewport {
    fn fit_scale(area: Size, screen: Size) -> f64 {
        let zoom_x = f64::from((area.width - 32).max(1)) / f64::from(screen.width);
        let zoom_y = f64::from((area.height - 32).max(1)) / f64::from(screen.height);
        let max_zoom = if screen.width.max(screen.height) <= 160 {
            4.0
        } else {
            1.6
        };
        zoom_x.min(zoom_y).min(max_zoom)
    }

    pub fn pointer(self, x: f64, y: f64) -> Point {
        Point::rounded((x - self.x) / self.scale, (y - self.y) / self.scale)
    }

    pub fn contains(self, point: Point) -> bool {
        Rect::new(0, 0, self.screen.width, self.screen.height).contains(point)
    }

    pub fn handle_size(self) -> i32 {
        (11.0 / self.scale).round().max(1.0) as i32
    }

    pub fn group_handle(self, bounds: Rect) -> Rect {
        let size = self.handle_size();
        let x = (bounds.right() - 1).min((self.screen.width - size).max(0));
        let y = (bounds.bottom() - 1).min((self.screen.height - size).max(0));
        Rect::new(x, y, size, size)
    }
}

pub enum CanvasMode<'a> {
    Editing {
        selected: &'a [Element],
        guides: Guides,
        issues: &'a HashSet<Element>,
        outlines: bool,
        grid_step: Option<i32>,
        marquee: Option<Rect>,
    },
    Preview(Scenario),
}

#[cfg(test)]
pub fn draw_editor(
    context: &Context,
    theme: &Theme,
    viewport: Viewport,
    mode: CanvasMode<'_>,
) -> Result<(), cairo::Error> {
    draw_editor_with_live(context, theme, viewport, mode, None)
}

pub fn draw_editor_with_live(
    context: &Context,
    theme: &Theme,
    viewport: Viewport,
    mode: CanvasMode<'_>,
    live: Option<&LiveSnapshot>,
) -> Result<(), cairo::Error> {
    let circular = theme.profile.is_circular();
    context.save()?;
    draw_bezel(context, viewport, circular)?;
    context.translate(viewport.x, viewport.y);
    context.scale(viewport.scale, viewport.scale);
    context.save()?;
    let screen = Rect::new(0, 0, viewport.screen.width, viewport.screen.height);
    rectangle(context, screen);
    context.clip();
    let visible = theme.profile.visible_size();
    let visible = Rect::new(0, 0, visible.width, visible.height);
    context.save()?;
    screen_outline(context, visible, circular);
    context.clip();
    draw_backdrop_layers(context, theme, matches!(mode, CanvasMode::Editing { .. }))?;
    let scenario = match mode {
        CanvasMode::Editing { .. } => Scenario::Load,
        CanvasMode::Preview(scenario) => scenario,
    };
    draw_items(context, theme, scenario, live)?;
    context.restore()?;

    context.set_line_width(1.0 / viewport.scale);
    screen_outline(context, visible, circular);
    set_color(context, [66, 83, 112]);
    context.stroke()?;

    let CanvasMode::Editing {
        selected,
        guides,
        issues,
        outlines,
        grid_step,
        marquee,
    } = mode
    else {
        context.restore()?;
        return context.restore();
    };
    if let Some(step) = grid_step.filter(|&step| step > 0) {
        context.save()?;
        context.set_line_width(1.0 / viewport.scale);
        context.set_source_rgba(154.0 / 255.0, 184.0 / 255.0, 1.0, 0.22);
        let mut x = step;
        while x < viewport.screen.width {
            context.move_to(f64::from(x), 0.0);
            context.line_to(f64::from(x), f64::from(viewport.screen.height));
            x += step;
        }
        let mut y = step;
        while y < viewport.screen.height {
            context.move_to(0.0, f64::from(y));
            context.line_to(f64::from(viewport.screen.width), f64::from(y));
            y += step;
        }
        context.stroke()?;
        context.restore()?;
    }
    if outlines {
        context.save()?;
        context.set_line_width(1.0 / viewport.scale);
        for item in &theme.items {
            if item.visible && !selected.contains(&item.element()) && !issues.contains(&item.element()) {
                rectangle(context, item.rect);
            }
        }
        context.set_source_rgba(16.0 / 255.0, 23.0 / 255.0, 35.0 / 255.0, 0.55);
        context.stroke_preserve()?;
        context.set_dash(&[3.0 / viewport.scale, 3.0 / viewport.scale], 0.0);
        context.set_source_rgba(154.0 / 255.0, 184.0 / 255.0, 1.0, 0.9);
        context.stroke()?;
        context.restore()?;
    }
    for element in selected {
        let Some(rect) = theme.rect(*element) else {
            continue;
        };
        let reference = selected.len() > 1 && selected.last() == Some(element);
        set_color(
            context,
            if reference {
                REFERENCE_COLOR
            } else {
                GUIDE_COLOR
            },
        );
        rectangle(context, rect);
        context.stroke()?;
        if selected.len() == 1 {
            rectangle(context, rect.handle(viewport.handle_size()));
            context.fill()?;
        }
    }

    context.set_dash(&[4.0 / viewport.scale, 3.0 / viewport.scale], 0.0);
    set_color(context, [255, 139, 143]);
    for item in &theme.items {
        if item.visible && issues.contains(&item.element()) {
            rectangle(context, item.rect);
        }
    }
    context.stroke()?;

    if let Some(marquee) = marquee {
        context.save()?;
        rectangle(context, marquee);
        context.set_source_rgba(154.0 / 255.0, 184.0 / 255.0, 1.0, 0.16);
        context.fill_preserve()?;
        set_color(context, GUIDE_COLOR);
        context.set_dash(&[], 0.0);
        context.set_line_width(1.0 / viewport.scale);
        context.stroke()?;
        context.restore()?;
    }

    set_color(context, GUIDE_COLOR);
    if let Some(x) = guides.x {
        context.move_to(f64::from(x), 0.0);
        context.line_to(f64::from(x), f64::from(viewport.screen.height));
    }
    if let Some(y) = guides.y {
        context.move_to(0.0, f64::from(y));
        context.line_to(f64::from(viewport.screen.width), f64::from(y));
    }
    context.stroke()?;
    context.restore()?;

    if let Some(bounds) = theme.selected_group_bounds(selected) {
        let line = 1.0 / viewport.scale;
        context.set_line_width(line);
        set_color(context, GUIDE_COLOR);
        context.set_dash(&[5.0 * line, 3.0 * line], 0.0);
        rectangle(context, bounds);
        context.stroke()?;

        context.set_dash(&[], 0.0);
        rectangle(context, viewport.group_handle(bounds));
        context.fill_preserve()?;
        set_color(context, [16, 23, 35]);
        context.stroke()?;
    }
    context.restore()
}

fn screen_outline(context: &Context, screen: Rect, circular: bool) {
    if circular {
        let radius = f64::from(screen.size.width) / 2.0;
        context.arc(radius, radius, radius, 0.0, std::f64::consts::TAU);
    } else {
        rectangle(context, screen);
    }
}

fn draw_bezel(context: &Context, viewport: Viewport, circular: bool) -> Result<(), cairo::Error> {
    let rim = 6.0;
    let left = viewport.x - rim;
    let top = viewport.y - rim;
    let right = viewport.x + f64::from(viewport.screen.width) * viewport.scale + rim;
    let bottom = viewport.y + f64::from(viewport.screen.height) * viewport.scale + rim;
    let radius = 12.0;
    let corner = std::f64::consts::FRAC_PI_2;
    context.new_sub_path();
    if circular {
        context.arc(
            (left + right) / 2.0,
            (top + bottom) / 2.0,
            (right - left) / 2.0,
            0.0,
            std::f64::consts::TAU,
        );
    } else {
        context.arc(right - radius, top + radius, radius, -corner, 0.0);
        context.arc(right - radius, bottom - radius, radius, 0.0, corner);
        context.arc(left + radius, bottom - radius, radius, corner, 2.0 * corner);
        context.arc(
            left + radius,
            top + radius,
            radius,
            2.0 * corner,
            3.0 * corner,
        );
    }
    context.close_path();
    set_color(context, [16, 22, 32]);
    context.fill_preserve()?;
    context.set_line_width(1.0);
    set_color(context, [79, 91, 109]);
    context.stroke()
}

fn draw_checkerboard(context: &Context) -> Result<(), cairo::Error> {
    const CELL: i32 = 16;
    const TILE: i32 = CELL * 2;
    let tile = ImageSurface::create(Format::Rgb24, TILE, TILE)?;
    {
        let tile_ctx = Context::new(&tile)?;
        set_color(&tile_ctx, [255, 255, 255]);
        tile_ctx.paint()?;
        set_color(&tile_ctx, [0, 0, 0]);
        tile_ctx.rectangle(f64::from(CELL), 0.0, f64::from(CELL), f64::from(CELL));
        tile_ctx.rectangle(0.0, f64::from(CELL), f64::from(CELL), f64::from(CELL));
        tile_ctx.fill()?;
    }
    let pattern = SurfacePattern::create(&tile);
    pattern.set_extend(Extend::Repeat);
    pattern.set_filter(Filter::Nearest);
    context.set_source(&pattern)?;
    context.paint()
}

pub fn draw_backdrop(context: &Context, theme: &Theme) -> Result<(), cairo::Error> {
    draw_backdrop_layers(context, theme, false)
}

fn draw_backdrop_layers(
    context: &Context,
    theme: &Theme,
    checkerboard: bool,
) -> Result<(), cairo::Error> {
    if checkerboard && theme.backdrop == BackdropFill::default() {
        draw_checkerboard(context)?;
    } else {
        draw_backdrop_fill(context, theme.backdrop, theme.profile.size())?;
    }
    if let Some(background) = &theme.background
        && background.visible
    {
        context.save()?;
        rectangle(context, background.rect);
        context.clip();
        let source = if background.blur_radius > 0 {
            blurred_pixbuf(&background.image, background.blur_radius)
                .unwrap_or_else(|| background.image.clone())
        } else {
            background.image.clone()
        };
        context.translate(
            f64::from(background.rect.position.x),
            f64::from(background.rect.position.y),
        );
        context.scale(
            f64::from(background.rect.size.width) / f64::from(source.width()),
            f64::from(background.rect.size.height) / f64::from(source.height()),
        );
        context.set_source_pixbuf(&source, 0.0, 0.0);
        context.paint()?;
        context.restore()?;
        if background.dim_opacity > 0 {
            context.save()?;
            rectangle(context, background.rect);
            context.set_source_rgba(0.0, 0.0, 0.0, f64::from(background.dim_opacity) / 255.0);
            context.fill()?;
            context.restore()?;
        }
    }
    for item in &theme.items {
        if !item.visible {
            continue;
        }
        if let Some(style) = &item.imported {
            if item.show_background
                && let Some(color) = style.background
            {
                let region = match &item.content {
                    Content::Label(_) | Content::Shape(..) | Content::Image { .. } => item.rect,
                    Content::Metric(_, presentation) => item.metric_value_rect(*presentation),
                    Content::CustomMetric(s) => item.metric_value_rect(s.presentation),
                };
                rectangle(context, region);
                set_color(context, color);
                context.fill()?;
            }
            continue;
        }
        match &item.content {
            Content::Shape(shape, style) => {
                draw_shape(context, item.rect, item.color, *shape, *style)?;
            }
            Content::Image { asset, opacity } => {
                let image = asset.pixbuf();
                context.save()?;
                rectangle(context, item.rect);
                context.clip();
                context.translate(f64::from(item.rect.position.x), f64::from(item.rect.position.y));
                context.scale(
                    f64::from(item.rect.size.width) / f64::from(image.width().max(1)),
                    f64::from(item.rect.size.height) / f64::from(image.height().max(1)),
                );
                context.set_source_pixbuf(image, 0.0, 0.0);
                context.paint_with_alpha(f64::from(*opacity) / 255.0)?;
                context.restore()?;
            }
            Content::Metric(_, presentation) => {
                draw_native_metric_backdrop(context, item, *presentation)?;
            }
            Content::CustomMetric(sensor) => {
                draw_native_metric_backdrop(context, item, sensor.presentation)?;
            }
            Content::Label(_) => {}
        }
    }
    Ok(())
}

fn draw_native_metric_backdrop(
    context: &Context,
    item: &Item,
    presentation: Presentation,
) -> Result<(), cairo::Error> {
    if item.show_background {
        rectangle(context, item.rect);
        set_color(context, item.block_background_color().unwrap_or([22, 33, 50]));
        context.fill()?;
        context.rectangle(
            f64::from(item.rect.position.x) + 0.5,
            f64::from(item.rect.position.y) + 0.5,
            f64::from(item.rect.size.width) - 1.0,
            f64::from(item.rect.size.height) - 1.0,
        );
        context.set_line_width(1.0);
        set_color(context, [78, 105, 154]);
        context.stroke()?;
    }
    if presentation == Presentation::Bar {
        let bar_rect = item.metric_value_rect(presentation);
        rectangle(context, bar_rect);
        set_color(context, item.bar_track_color());
        context.fill()?;
        if item.bar_outline() {
            context.rectangle(
                f64::from(bar_rect.position.x) + 0.5,
                f64::from(bar_rect.position.y) + 0.5,
                (f64::from(bar_rect.size.width) - 1.0).max(0.0),
                (f64::from(bar_rect.size.height) - 1.0).max(0.0),
            );
            context.set_line_width(1.0);
            set_color(context, item.color);
            context.stroke()?;
        }
    }
    Ok(())
}

fn draw_backdrop_fill(context: &Context, fill: BackdropFill, size: Size) -> Result<(), cairo::Error> {
    let w = f64::from(size.width);
    let h = f64::from(size.height);
    match fill {
        BackdropFill::Solid(color) => {
            set_color(context, color);
            context.paint()
        }
        BackdropFill::LinearGradient { start, end, angle } => {
            let rad = f64::from(angle).to_radians();
            let dx = rad.cos() * w * 0.5;
            let dy = rad.sin() * h * 0.5;
            let cx = w * 0.5;
            let cy = h * 0.5;
            let gradient = cairo::LinearGradient::new(cx - dx, cy - dy, cx + dx, cy + dy);
            let [sr, sg, sb] = start.map(|c| f64::from(c) / 255.0);
            let [er, eg, eb] = end.map(|c| f64::from(c) / 255.0);
            gradient.add_color_stop_rgb(0.0, sr, sg, sb);
            gradient.add_color_stop_rgb(1.0, er, eg, eb);
            context.set_source(&gradient)?;
            context.paint()
        }
        BackdropFill::RadialGradient { inner, outer } => {
            let cx = w * 0.5;
            let cy = h * 0.5;
            let radius = (w * w + h * h).sqrt() * 0.5;
            let gradient = cairo::RadialGradient::new(cx, cy, 0.0, cx, cy, radius.max(1.0));
            let [ir, ig, ib] = inner.map(|c| f64::from(c) / 255.0);
            let [or, og, ob] = outer.map(|c| f64::from(c) / 255.0);
            gradient.add_color_stop_rgb(0.0, ir, ig, ib);
            gradient.add_color_stop_rgb(1.0, or, og, ob);
            context.set_source(&gradient)?;
            context.paint()
        }
    }
}

fn blurred_pixbuf(src: &gtk::gdk_pixbuf::Pixbuf, radius: u8) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    let r = radius.clamp(1, 20) as usize;
    let w = src.width() as usize;
    let h = src.height() as usize;
    let ch = src.n_channels() as usize;
    let stride = src.rowstride() as usize;
    if w == 0 || h == 0 || ch < 3 {
        return None;
    }
    let bytes = src.read_pixel_bytes();
    let mut buf = vec![0u8; w * h * ch];
    for y in 0..h {
        let row = &bytes.as_ref()[y * stride..y * stride + w * ch];
        buf[y * w * ch..(y + 1) * w * ch].copy_from_slice(row);
    }
    let mut tmp = vec![0u8; w * h * ch];
    // Horizontal box blur pass
    for y in 0..h {
        for x in 0..w {
            let x0 = x.saturating_sub(r);
            let x1 = (x + r).min(w - 1);
            let count = (x1 - x0 + 1) as u32;
            for c in 0..ch {
                let mut sum = 0u32;
                for xx in x0..=x1 {
                    sum += u32::from(buf[(y * w + xx) * ch + c]);
                }
                tmp[(y * w + x) * ch + c] = (sum / count) as u8;
            }
        }
    }
    // Vertical box blur pass
    for y in 0..h {
        let y0 = y.saturating_sub(r);
        let y1 = (y + r).min(h - 1);
        let count = (y1 - y0 + 1) as u32;
        for x in 0..w {
            for c in 0..ch {
                let mut sum = 0u32;
                for yy in y0..=y1 {
                    sum += u32::from(tmp[(yy * w + x) * ch + c]);
                }
                buf[(y * w + x) * ch + c] = (sum / count) as u8;
            }
        }
    }
    let gbytes = gtk::glib::Bytes::from_owned(buf);
    Some(gtk::gdk_pixbuf::Pixbuf::from_bytes(
        &gbytes,
        gtk::gdk_pixbuf::Colorspace::Rgb,
        src.has_alpha(),
        8,
        w as i32,
        h as i32,
        (w * ch) as i32,
    ))
}

fn rounded_rectangle_path(context: &Context, x: f64, y: f64, w: f64, h: f64, radius: f64) {
    let r = radius.clamp(0.0, (w / 2.0).min(h / 2.0));
    if r <= 0.0 {
        context.rectangle(x, y, w, h);
        return;
    }
    let q = std::f64::consts::FRAC_PI_2;
    context.new_sub_path();
    context.arc(x + w - r, y + r, r, -q, 0.0);
    context.arc(x + w - r, y + h - r, r, 0.0, q);
    context.arc(x + r, y + h - r, r, q, 2.0 * q);
    context.arc(x + r, y + r, r, 2.0 * q, 3.0 * q);
    context.close_path();
}

fn draw_shape(
    context: &Context,
    rect: Rect,
    color: Color,
    shape: Shape,
    style: ShapeStyle,
) -> Result<(), cairo::Error> {
    let x = f64::from(rect.position.x);
    let y = f64::from(rect.position.y);
    let w = f64::from(rect.size.width);
    let h = f64::from(rect.size.height);
    let lw = f64::from(style.line_width.clamp(1, MAX_SHAPE_LINE_WIDTH));
    let alpha = f64::from(style.alpha) / 255.0;
    let [r, g, b] = color.map(|c| f64::from(c) / 255.0);

    context.save()?;
    rectangle(context, rect);
    context.clip();
    context.set_source_rgba(r, g, b, alpha);
    match shape {
        Shape::Square => {
            let radius = f64::from(style.corner_radius.max(0));
            if style.filled || lw * 2.0 >= w.min(h) {
                rounded_rectangle_path(context, x, y, w, h, radius);
                context.fill()?;
            } else {
                rounded_rectangle_path(
                    context,
                    x + lw / 2.0,
                    y + lw / 2.0,
                    w - lw,
                    h - lw,
                    (radius - lw / 2.0).max(0.0),
                );
                context.set_line_width(lw);
                context.stroke()?;
            }
        }
        Shape::Circle => {
            let cx = x + w / 2.0;
            let cy = y + h / 2.0;
            if style.filled || lw * 2.0 >= w.min(h) {
                context.save()?;
                context.translate(cx, cy);
                context.scale((w / 2.0).max(0.5), (h / 2.0).max(0.5));
                context.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                context.restore()?;
                context.fill()?;
            } else {
                context.save()?;
                context.translate(cx, cy);
                context.scale(((w - lw) / 2.0).max(0.5), ((h - lw) / 2.0).max(0.5));
                context.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                context.restore()?;
                context.set_line_width(lw);
                context.stroke()?;
            }
        }
        Shape::Line => {
            context.set_line_cap(cairo::LineCap::Butt);
            if rect.size.width >= rect.size.height {
                let mid_y = y + h / 2.0;
                context.move_to(x, mid_y);
                context.line_to(x + w, mid_y);
                context.set_line_width(lw.min(h));
            } else {
                let mid_x = x + w / 2.0;
                context.move_to(mid_x, y);
                context.line_to(mid_x, y + h);
                context.set_line_width(lw.min(w));
            }
            context.stroke()?;
        }
    }
    context.restore()
}

fn font_size(text: &str, rect: Rect, max: i32) -> i32 {
    let glyphs = text.chars().count().max(1) as f64;
    let width_limit = (f64::from(rect.size.width - 6) / (glyphs * 0.68)).floor() as i32;
    max.min(rect.size.height - 4).min(width_limit).max(1)
}

pub fn item_font_size(item: &Item, text: &str, rect: Rect, fallback: i32) -> i32 {
    if let Some(size) = item.font_size {
        return size.clamp(1, 128);
    }
    if item.imported.is_some() {
        let preferred = item.preferred_font(fallback);
        let width_limit =
            (f64::from(rect.size.width) / (text.chars().count().max(1) as f64 * 0.6)) as i32;
        return preferred
            .min(width_limit)
            .min(rect.size.height * 5 / 4)
            .max(1);
    }
    font_size(text, rect, fallback)
}

fn font_preview_spec(font: Option<&str>) -> (&'static str, FontSlant, FontWeight) {
    let normalized = font.unwrap_or(MONITOR_FONT).to_ascii_lowercase();
    let slant = if normalized.contains("italic") || normalized.contains("oblique") {
        FontSlant::Italic
    } else {
        FontSlant::Normal
    };
    let weight = if normalized.contains("bold")
        || normalized.contains("black")
        || normalized.contains("heavy")
    {
        FontWeight::Bold
    } else {
        FontWeight::Normal
    };
    let family = if normalized.contains("serif") || normalized.contains("mincho") {
        "serif"
    } else if normalized.starts_with("roboto/")
        || normalized.starts_with("geforce/")
        || normalized.starts_with("racespace/")
        || normalized.starts_with("glowsanssc")
        || normalized.starts_with("sourcehansans")
    {
        "sans-serif"
    } else {
        "monospace"
    };
    (family, slant, weight)
}

fn select_item_font(context: &Context, font: Option<&str>) {
    let (family, slant, weight) = font_preview_spec(font);
    context.select_font_face(family, slant, weight);
}

pub fn draw_font_sample(
    context: &Context,
    width: i32,
    height: i32,
    text: &str,
    font: Option<&str>,
    size: i32,
    color: Color,
) -> Result<(), cairo::Error> {
    set_color(context, [16, 23, 35]);
    context.paint()?;
    select_item_font(context, font);
    draw_text(
        context,
        text,
        Rect::new(8, 4, (width - 16).max(1), (height - 8).max(1)),
        color,
        size.clamp(1, 128),
        TextAlign::Center,
        VerticalAlign::Middle,
    )
}

pub fn draw_preview_surface(theme: &Theme, scenario: Scenario) -> Result<ImageSurface, cairo::Error> {
    let screen = theme.profile.size();
    let surface = ImageSurface::create(Format::ARgb32, screen.width, screen.height)?;
    {
        let context = Context::new(&surface)?;
        let visible = theme.profile.visible_size();
        let visible_rect = Rect::new(0, 0, visible.width, visible.height);
        screen_outline(&context, visible_rect, theme.profile.is_circular());
        context.clip();
        draw_backdrop(&context, theme)?;
        draw_items(&context, theme, scenario, None)?;
    }
    Ok(surface)
}

fn draw_items(
    context: &Context,
    theme: &Theme,
    scenario: Scenario,
    live: Option<&LiveSnapshot>,
) -> Result<(), cairo::Error> {
    use Presentation::{Bar, History, Radial, Value};
    for item in &theme.items {
        if !item.visible {
            continue;
        }
        select_item_font(context, item.font());
        match &item.content {
            Content::Label(text) => {
                draw_text(
                    context,
                    text,
                    item.rect,
                    item.color,
                    item_font_size(item, text, item.rect, 28),
                    item.alignment(),
                    item.vertical_alignment(),
                )?;
            }
            Content::Shape(..) | Content::Image { .. } => {}
            Content::CustomMetric(sensor) => {
                let label = item.metric_label_text().unwrap_or(sensor.name.as_str());
                let rect = item.metric_label_rect();
                if item.has_metric_label() && item.show_metric_label {
                    draw_text(
                        context,
                        label,
                        rect,
                        item.metric_label_color().unwrap_or(METRIC_LABEL),
                        font_size(label, rect, 14),
                        item.alignment(),
                        item.vertical_alignment(),
                    )?;
                }
                let value = item.metric_value_rect(sensor.presentation);
                let (min, max) = item.options.range.unwrap_or((0.0, 100.0));
                let fill = match scenario {
                    Scenario::Idle => 0.15,
                    Scenario::Maximum => 1.0,
                    Scenario::Load | Scenario::Live => {
                        let parsed = sensor
                            .sample
                            .split_whitespace()
                            .next()
                            .and_then(|s| s.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.').parse::<f64>().ok())
                            .unwrap_or((min + max) * 0.5);
                        let span = max - min;
                        if span > 0.0 {
                            ((parsed - min) / span).clamp(0.0, 1.0)
                        } else {
                            0.5
                        }
                    }
                };
                match sensor.presentation {
                    Value => draw_text(
                        context,
                        &sensor.sample,
                        value,
                        item.color,
                        item_font_size(item, &sensor.sample, value, 30),
                        item.alignment(),
                        item.vertical_alignment(),
                    )?,
                    Bar => {
                        let filled = bar_fill_rect(value, fill, item.reverse_direction());
                        rectangle(context, filled);
                        set_color(context, item.color);
                        context.fill()?;
                    }
                    History => draw_history(context, item, value, fill, None)?,
                    Radial => {
                        let radial = item.radial_style();
                        draw_radial(context, value, fill, item.color, radial)?;
                        if radial.show_text {
                            let text_rect = offset_rect(radial_text_rect(value), radial.text_offset);
                            draw_text(
                                context,
                                &sensor.sample,
                                text_rect,
                                radial.font_color.unwrap_or(item.color),
                                item_font_size(item, &sensor.sample, text_rect, 23),
                                TextAlign::Center,
                                VerticalAlign::Middle,
                            )?;
                        }
                    }
                }
            }
            Content::Metric(metric, presentation) => {
                let live_reading = if scenario == Scenario::Live {
                    live.and_then(|snap| snap.get(*metric))
                } else {
                    None
                };
                let label = item.metric_label_text().unwrap_or(metric.label());
                let rect = item.metric_label_rect();
                if item.has_metric_label() && item.show_metric_label {
                    draw_text(
                        context,
                        label,
                        rect,
                        item.metric_label_color().unwrap_or(METRIC_LABEL),
                        font_size(label, rect, 14),
                        item.alignment(),
                        item.vertical_alignment(),
                    )?;
                }
                let value = item.metric_value_rect(*presentation);
                let fill = || {
                    if let Some(reading) = live_reading {
                        return item.fill_fraction(*metric, reading.value);
                    }
                    match scenario {
                        Scenario::Maximum => 1.0,
                        _ => item.fill_fraction(
                            *metric,
                            metric.simulated_value(scenario, *presentation),
                        ),
                    }
                };
                let display_text = if let Some(reading) = live_reading {
                    if item.show_unit() {
                        reading.text.clone()
                    } else {
                        strip_unit(&reading.text)
                    }
                } else {
                    metric_display_text(*metric, item, scenario)
                };
                match presentation {
                    Value => draw_text(
                        context,
                        &display_text,
                        value,
                        item.color,
                        item_font_size(item, metric.fitting_text(), value, 30),
                        item.alignment(),
                        item.vertical_alignment(),
                    )?,
                    Bar => {
                        let filled = bar_fill_rect(value, fill(), item.reverse_direction());
                        rectangle(context, filled);
                        set_color(context, item.color);
                        context.fill()?;
                    }
                    History => {
                        let series = live_reading.map(|r| {
                            let (min, max) = item.range(*metric);
                            let span = (max - min).max(1e-6);
                            r.history
                                .iter()
                                .map(|v| ((v - min) / span).clamp(0.0, 1.0))
                                .collect::<Vec<_>>()
                        });
                        draw_history(context, item, value, fill(), series.as_deref())?;
                    }
                    Radial => {
                        let radial = item.radial_style();
                        draw_radial(context, value, fill(), item.color, radial)?;
                        if radial.show_text {
                            let text_rect = offset_rect(radial_text_rect(value), radial.text_offset);
                            draw_text(
                                context,
                                &display_text,
                                text_rect,
                                radial.font_color.unwrap_or(item.color),
                                item_font_size(item, metric.fitting_text(), text_rect, 23),
                                TextAlign::Center,
                                VerticalAlign::Middle,
                            )?;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn sample_theme_pixel(theme: &Theme, point: Point) -> Option<Color> {
    let screen = theme.profile.size();
    if !Rect::new(0, 0, screen.width, screen.height).contains(point) {
        return None;
    }
    let mut surface = ImageSurface::create(Format::Rgb24, screen.width, screen.height).ok()?;
    {
        let context = Context::new(&surface).ok()?;
        draw_backdrop(&context, theme).ok()?;
        draw_items(&context, theme, Scenario::Load, None).ok()?;
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().ok()?;
    let idx = point.y as usize * stride + point.x as usize * 4;
    if idx + 4 > data.len() {
        return None;
    }
    let pixel = u32::from_ne_bytes(data[idx..idx + 4].try_into().ok()?);
    Some([
        ((pixel >> 16) & 0xff) as u8,
        ((pixel >> 8) & 0xff) as u8,
        (pixel & 0xff) as u8,
    ])
}

fn metric_display_text(metric: crate::metric::Metric, item: &Item, scenario: Scenario) -> String {
    use crate::metric::Metric;
    if let Some(format) = item.format() {
        match metric {
            Metric::Time => return format_clock_preview(format),
            Metric::Date => return format_date_preview(format),
            _ => {}
        }
    }
    let raw = metric.simulated_text(scenario);
    if item.show_unit() {
        raw.to_owned()
    } else {
        strip_unit(raw)
    }
}

pub(crate) fn strip_unit(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some((num, _)) = trimmed.split_once(' ') {
        return num.to_owned();
    }
    let stripped = trimmed.trim_end_matches(|ch: char| !ch.is_ascii_digit() && ch != '.');
    if stripped.is_empty() {
        trimmed.to_owned()
    } else {
        stripped.to_owned()
    }
}

fn format_clock_preview(format: &str) -> String {
    format
        .replace("HH", "16")
        .replace("hh", "04")
        .replace("mm", "42")
        .replace("ss", "18")
        .replace("a", "PM")
}

fn format_date_preview(format: &str) -> String {
    match format {
        "short" => "25/12/26".to_owned(),
        "medium" => "25 déc. 2026".to_owned(),
        "long" => "25 décembre 2026".to_owned(),
        other => other
            .replace("yyyy", "2026")
            .replace("yy", "26")
            .replace("MMMM", "décembre")
            .replace("MMM", "déc.")
            .replace("MM", "12")
            .replace("dd", "25"),
    }
}

fn draw_history(
    context: &Context,
    item: &Item,
    rect: Rect,
    value: f64,
    series: Option<&[f64]>,
) -> Result<(), cairo::Error> {
    context.save()?;
    rectangle(context, rect);
    context.clip();
    let x = f64::from(rect.position.x);
    let y = f64::from(rect.position.y);
    let width = f64::from(rect.size.width - 1);
    let height = f64::from(rect.size.height - 1);
    let style = item.history_style();
    if let Some(color) = style.axis_color {
        set_color(context, color);
        context.set_line_width(1.0);
        context.move_to(x + 0.5, y);
        context.line_to(x + 0.5, y + height + 0.5);
        context.line_to(x + width, y + height + 0.5);
        context.stroke()?;
    }
    set_color(context, item.color);
    context.set_line_width(f64::from(style.line_width));
    context.new_sub_path();
    if let Some(samples) = series.filter(|s| s.len() >= 2) {
        for (idx, &fraction) in samples.iter().enumerate() {
            let phase = idx as f64 / (samples.len() - 1) as f64;
            context.line_to(x + phase * width, y + (1.0 - fraction.clamp(0.0, 1.0)) * height);
        }
    } else {
        let samples = style.length.clamp(2, 80);
        for step in 0..samples {
            let phase = f64::from(step) / f64::from(samples - 1);
            let drift = (phase * 41.0).sin() * 0.09 + (phase * 15.0).sin() * 0.15;
            let fraction = (value + drift * (1.0 - phase)).clamp(0.0, 1.0);
            context.line_to(x + phase * width, y + (1.0 - fraction) * height);
        }
    }
    context.stroke()?;
    context.restore()
}

fn offset_rect(rect: Rect, [dx, dy]: [i32; 2]) -> Rect {
    Rect::new(
        rect.position.x + dx,
        rect.position.y + dy,
        rect.size.width,
        rect.size.height,
    )
}

fn bar_fill_rect(rect: Rect, fraction: f64, reverse: bool) -> Rect {
    let f = fraction.clamp(0.0, 1.0);
    if rect.size.width > rect.size.height {
        let filled_w = (f64::from(rect.size.width) * f).floor() as i32;
        let x = if reverse {
            rect.position.x + rect.size.width - filled_w
        } else {
            rect.position.x
        };
        Rect::new(x, rect.position.y, filled_w, rect.size.height)
    } else {
        let filled_h = (f64::from(rect.size.height) * f).floor() as i32;
        let y = if reverse {
            rect.position.y
        } else {
            rect.position.y + rect.size.height - filled_h
        };
        Rect::new(rect.position.x, y, rect.size.width, filled_h)
    }
}

fn draw_radial(
    context: &Context,
    rect: Rect,
    fraction: f64,
    color: Color,
    radial: RadialStyle,
) -> Result<(), cairo::Error> {
    context.save()?;
    if let Some([x1, y1, x2, y2]) = radial.custom_bbox {
        let clip_rect = Rect::new(
            rect.position.x + x1,
            rect.position.y + y1,
            (x2 - x1).max(0),
            (y2 - y1).max(0),
        );
        rectangle(context, clip_rect);
        context.clip();
    }
    let start = f64::from(radial.angle_start).to_radians();
    let delta = if radial.clockwise {
        (radial.angle_end - radial.angle_start).rem_euclid(360)
    } else {
        (radial.angle_start - radial.angle_end).rem_euclid(360)
    };
    let span = if delta == 0 && radial.angle_start != radial.angle_end {
        std::f64::consts::TAU
    } else {
        f64::from(delta).to_radians()
    };
    let center = rect.center();
    let max_width = (rect.size.width / 2).max(1);
    let width = f64::from(
        radial
            .width
            .map_or_else(|| radial_width(rect), |w| w.clamp(1, max_width)),
    );
    let radius = (f64::from(rect.size.width) - width) / 2.0;
    let (x, y) = (f64::from(center.x), f64::from(center.y));
    context.set_line_width(width);
    let stroke_arc = |context: &Context, a: f64, b: f64| {
        context.new_sub_path();
        if radial.clockwise {
            context.arc(x, y, radius, a, b);
        } else {
            context.arc_negative(x, y, radius, a, b);
        }
        context.stroke()
    };
    let draw_cap = |context: &Context, angle: f64, cap_color: Color| -> Result<(), cairo::Error> {
        set_color(context, cap_color);
        context.new_sub_path();
        context.arc(
            x + angle.cos() * radius,
            y + angle.sin() * radius,
            width / 2.0,
            0.0,
            std::f64::consts::TAU,
        );
        context.fill()
    };
    let full_end = if radial.clockwise {
        start + span
    } else {
        start - span
    };
    if let Some(track) = radial.bar_background {
        set_color(context, track);
        stroke_arc(context, start, full_end)?;
        if radial.bar_decoration == RadialDecoration::Ellipse {
            draw_cap(context, full_end, track)?;
        }
    }
    let dir = if radial.clockwise { 1.0 } else { -1.0 };
    let value_span = span * fraction.clamp(0.0, 1.0);
    let value_end = start + dir * value_span;
    if radial.bar_decoration == RadialDecoration::Ellipse {
        draw_cap(context, start, color)?;
        draw_cap(context, value_end, color)?;
    }
    set_color(context, color);
    if radial.angle_sep > 0 && radial.angle_steps > 1 {
        let step = span / f64::from(radial.angle_steps);
        let gap = f64::from(radial.angle_sep).to_radians().min(step * 0.9);
        let seg_count = (value_span / step).floor() as i32;
        for i in 0..seg_count {
            let a = start + dir * f64::from(i) * step;
            let b = start + dir * (f64::from(i + 1) * step - gap);
            stroke_arc(context, a, b)?;
        }
        let rem_start = start + dir * f64::from(seg_count) * step;
        if (value_end - rem_start).abs() > 1e-4 {
            stroke_arc(context, rem_start, value_end)?;
        }
    } else {
        stroke_arc(context, start, value_end)?;
    }
    context.restore()
}

fn draw_text(
    context: &Context,
    text: &str,
    rect: Rect,
    color: Color,
    size: i32,
    alignment: TextAlign,
    vertical: VerticalAlign,
) -> Result<(), cairo::Error> {
    context.save()?;
    rectangle(context, rect);
    context.clip();
    context.set_font_size(f64::from(size));
    let extents = context.text_extents(text)?;
    let left = f64::from(rect.position.x);
    let width = f64::from(rect.size.width);
    let x = match alignment {
        TextAlign::Left => left,
        TextAlign::Center => left + (width - extents.width()) / 2.0,
        TextAlign::Right => left + width - extents.width(),
    };
    let top = f64::from(rect.position.y);
    let height = f64::from(rect.size.height);
    let y = match vertical {
        VerticalAlign::Top => top - extents.y_bearing(),
        VerticalAlign::Middle => top + (height - extents.height()) / 2.0 - extents.y_bearing(),
        VerticalAlign::Bottom => top + height - extents.height() - extents.y_bearing(),
    };
    context.move_to(x - extents.x_bearing(), y);
    set_color(context, color);
    context.show_text(text)?;
    context.restore()
}

fn rectangle(context: &Context, rect: Rect) {
    context.rectangle(
        f64::from(rect.position.x),
        f64::from(rect.position.y),
        f64::from(rect.size.width),
        f64::from(rect.size.height),
    );
}

fn set_color(context: &Context, [red, green, blue]: Color) {
    context.set_source_rgb(
        f64::from(red) / 255.0,
        f64::from(green) / 255.0,
        f64::from(blue) / 255.0,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metric::Metric;

    #[test]
    fn preview_scenarios_fill_meters_without_editing_overlays() {
        let mut theme = Theme::default();
        let element = theme.place_metric(Metric::Cpu, Point { x: 100, y: 100 });
        theme
            .apply_presentation(element, Presentation::Bar)
            .unwrap();
        let item = theme.item(element).unwrap();
        let value = item.metric_value_rect(Presentation::Bar);
        let screen = theme.profile.size();
        let viewport = Viewport {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            screen,
        };
        let render = |mode| {
            let mut surface =
                cairo::ImageSurface::create(cairo::Format::Rgb24, screen.width, screen.height)
                    .unwrap();
            {
                let context = Context::new(&surface).unwrap();
                draw_editor(&context, &theme, viewport, mode).unwrap();
            }
            let stride = surface.stride();
            let data = surface.data().unwrap();
            let pixel = |x, y| {
                let index = (y * stride + x * 4) as usize;
                u32::from_ne_bytes(data[index..index + 4].try_into().unwrap()) & 0x00ff_ffff
            };
            let y = value.center().y;
            (
                pixel(value.position.x + value.size.width / 4, y),
                pixel(value.right() - value.size.width / 4, y),
                pixel(item.rect.right() - 3, item.rect.bottom() - 3),
            )
        };
        let idle = render(CanvasMode::Preview(Scenario::Idle));
        let load = render(CanvasMode::Preview(Scenario::Load));
        let max = render(CanvasMode::Preview(Scenario::Maximum));
        let selected = [element];
        let issues = HashSet::from([element]);
        let edit = render(CanvasMode::Editing {
            selected: &selected,
            guides: Guides::default(),
            issues: &issues,
            outlines: false,
            grid_step: None,
            marquee: None,
        });
        assert_eq!(idle.0, idle.1);
        assert_ne!(load.0, idle.0);
        assert_eq!(load.1, idle.1);
        assert_eq!(max.0, max.1);
        assert_eq!(max.1, load.0);
        assert_ne!(edit.2, load.2);
    }

    #[test]
    fn panning_preserves_scale_and_stays_within_the_zoomed_screen() {
        let area = Size::new(800, 600);
        let screen = Size::new(800, 600);
        let fit = CanvasZoom::default();
        let fit_viewport = fit.viewport(area, screen);
        let panned_at_fit = fit.panned(area, screen, 70.0, -35.0).viewport(area, screen);
        assert_eq!(fit_viewport.x, panned_at_fit.x);
        assert_eq!(fit_viewport.y, panned_at_fit.y);

        let zoom = fit.scrolled(area, screen, (400.0, 300.0), -3.0);
        let initial = zoom.viewport(area, screen);
        let panned = zoom
            .panned(area, screen, 70.0, -35.0)
            .viewport(area, screen);
        assert_eq!(initial.scale, panned.scale);
        assert_eq!(initial.pointer(400.0, 300.0), panned.pointer(470.0, 265.0));

        let at_edge = zoom
            .panned(area, screen, 1_000.0, -1_000.0)
            .viewport(area, screen);
        assert!(at_edge.x.abs() < 1e-8);
        assert!(
            (at_edge.y + f64::from(screen.height) * at_edge.scale - f64::from(area.height)).abs()
                < 1e-8
        );
    }

    #[test]
    fn group_handle_stays_inside_screen_at_bottom_right_edge() {
        let screen = Size::new(320, 480);
        let viewport = Viewport {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            screen,
        };
        let bounds = Rect::new(120, 280, 200, 200);
        let handle = viewport.group_handle(bounds);
        assert!(handle.right() <= screen.width);
        assert!(handle.bottom() <= screen.height);
        assert!(handle.position.x >= 0 && handle.position.y >= 0);
    }

    #[test]
    fn draw_radial_supports_counterclockwise_and_hidden_track_and_text() {
        let rect = Rect::new(0, 0, 80, 80);
        let render = |radial| {
            let mut surface = cairo::ImageSurface::create(cairo::Format::Rgb24, 80, 80).unwrap();
            {
                let context = Context::new(&surface).unwrap();
                set_color(&context, [0, 0, 0]);
                context.paint().unwrap();
                draw_radial(&context, rect, 0.5, [255, 0, 0], radial).unwrap();
            }
            let stride = surface.stride();
            let data = surface.data().unwrap();
            let pixel = |x: i32, y: i32| {
                let idx = (y * stride + x * 4) as usize;
                u32::from_ne_bytes(data[idx..idx + 4].try_into().unwrap()) & 0x00ff_ffff
            };
            // Top-left (30, 6) vs bottom-left (30, 74) on an arc starting at 180°.
            (pixel(30, 6), pixel(30, 74))
        };

        let ccw_no_track = RadialStyle {
            width: Some(8),
            angle_start: 180,
            angle_end: 0,
            angle_sep: 0,
            angle_steps: 10,
            clockwise: false,
            bar_background: None,
            show_text: false,
            font_color: None,
            ..RadialStyle::default()
        };
        // Counterclockwise from 180° (left) to 0° (right) goes through 90° (bottom).
        let (top, bottom) = render(ccw_no_track);
        assert_eq!(top, 0);
        assert_eq!(bottom, 0x00ff_0000);

        let cw_with_track = RadialStyle {
            clockwise: true,
            bar_background: Some([0, 0, 255]),
            ..ccw_no_track
        };
        // Clockwise from 180° to 0° goes through 270° (top), bottom stays empty.
        let (top, bottom) = render(cw_with_track);
        assert_ne!(top, 0);
        assert_eq!(bottom, 0);
    }

    #[test]
    fn editing_outlines_flag_draws_and_hides_unselected_object_borders() {
        let mut theme = Theme::default();
        let label = theme.place_label("Test".into(), Point { x: 80, y: 60 });
        let rect = theme.rect(label).unwrap();
        let screen = theme.profile.size();
        let viewport = Viewport {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            screen,
        };
        let render = |mode| {
            let mut surface =
                cairo::ImageSurface::create(cairo::Format::Rgb24, screen.width, screen.height)
                    .unwrap();
            {
                let context = Context::new(&surface).unwrap();
                draw_editor(&context, &theme, viewport, mode).unwrap();
            }
            let stride = surface.stride();
            let data = surface.data().unwrap();
            let index = (rect.position.y * stride + (rect.position.x + 1) * 4) as usize;
            u32::from_ne_bytes(data[index..index + 4].try_into().unwrap()) & 0x00ff_ffff
        };
        let empty = HashSet::new();
        let hidden = render(CanvasMode::Editing {
            selected: &[],
            guides: Guides::default(),
            issues: &empty,
            outlines: false,
            grid_step: None,
            marquee: None,
        });
        let preview = render(CanvasMode::Preview(Scenario::Load));
        let shown = render(CanvasMode::Editing {
            selected: &[],
            guides: Guides::default(),
            issues: &empty,
            outlines: true,
            grid_step: None,
            marquee: None,
        });
        assert!(hidden == 0x00ff_ffff || hidden == 0x0000_0000);
        assert_eq!(preview, 0x0010_1723);
        assert_ne!(shown, hidden);
    }

    #[test]
    fn editing_mode_draws_bw_checkerboard_on_uncovered_areas_only() {
        let mut theme = Theme::default();
        let screen = theme.profile.size();
        let viewport = Viewport {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            screen,
        };
        let render_pixel = |theme: &Theme, mode: CanvasMode<'_>, x: i32, y: i32| {
            let mut surface =
                cairo::ImageSurface::create(cairo::Format::Rgb24, screen.width, screen.height)
                    .unwrap();
            {
                let context = Context::new(&surface).unwrap();
                draw_editor(&context, theme, viewport, mode).unwrap();
            }
            let stride = surface.stride();
            let data = surface.data().unwrap();
            let index = (y * stride + x * 4) as usize;
            u32::from_ne_bytes(data[index..index + 4].try_into().unwrap()) & 0x00ff_ffff
        };
        let empty = HashSet::new();
        let edit_mode = || CanvasMode::Editing {
            selected: &[],
            guides: Guides::default(),
            issues: &empty,
            outlines: false,
            grid_step: None,
            marquee: None,
        };
        assert_eq!(render_pixel(&theme, edit_mode(), 2, 2), 0x00ff_ffff);
        assert_eq!(render_pixel(&theme, edit_mode(), 18, 2), 0x0000_0000);
        assert_eq!(render_pixel(&theme, edit_mode(), 2, 18), 0x0000_0000);
        assert_eq!(render_pixel(&theme, edit_mode(), 18, 18), 0x00ff_ffff);

        let image =
            gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 32, 32)
                .unwrap();
        image.fill(0x11aa_33ff);
        theme.background = Some(crate::theme::Background::new(image, Rect::new(0, 0, 32, 32)));
        assert_eq!(render_pixel(&theme, edit_mode(), 2, 2), 0x0011_aa33);
        assert_eq!(render_pixel(&theme, edit_mode(), 40, 2), 0x00ff_ffff);
        assert_eq!(render_pixel(&theme, edit_mode(), 56, 2), 0x0000_0000);

        let mut export_surface =
            cairo::ImageSurface::create(cairo::Format::Rgb24, screen.width, screen.height)
                .unwrap();
        {
            let context = Context::new(&export_surface).unwrap();
            draw_backdrop(&context, &theme).unwrap();
        }
        let stride = export_surface.stride();
        let data = export_surface.data().unwrap();
        let idx = (2 * stride + 40 * 4) as usize;
        let uncovered_export =
            u32::from_ne_bytes(data[idx..idx + 4].try_into().unwrap()) & 0x00ff_ffff;
        assert_eq!(uncovered_export, 0x0010_1723);
    }

    #[test]
    fn font_preview_spec_and_explicit_size_override_auto_fit() {
        assert_eq!(
            font_preview_spec(None),
            ("monospace", FontSlant::Normal, FontWeight::Normal)
        );
        assert_eq!(
            font_preview_spec(Some("roboto/Roboto-BoldItalic.ttf")),
            ("sans-serif", FontSlant::Italic, FontWeight::Bold)
        );
        assert_eq!(
            font_preview_spec(Some("geforce/GeForce-Bold.ttf")),
            ("sans-serif", FontSlant::Normal, FontWeight::Bold)
        );
        assert_eq!(
            font_preview_spec(Some("jetbrains-mono/JetBrainsMono-Italic.ttf")),
            ("monospace", FontSlant::Italic, FontWeight::Normal)
        );
        assert_eq!(
            font_preview_spec(Some("misaki/misaki_mincho.ttf")),
            ("serif", FontSlant::Normal, FontWeight::Normal)
        );

        let mut theme = Theme::default();
        let label = theme.place_label("Hello".into(), Point { x: 100, y: 100 });
        let auto = item_font_size(theme.item(label).unwrap(), "Hello", theme.rect(label).unwrap(), 28);
        assert_ne!(auto, 42);
        theme.set_font_size(label, Some(42)).unwrap();
        assert_eq!(
            item_font_size(theme.item(label).unwrap(), "Hello", theme.rect(label).unwrap(), 28),
            42
        );
    }

    #[test]
    fn draw_font_sample_paints_dark_backdrop_and_requested_text_color() {
        let count_pixels = |color: Color| {
            let (width, height) = (260, 72);
            let mut surface =
                cairo::ImageSurface::create(cairo::Format::Rgb24, width, height).unwrap();
            {
                let context = Context::new(&surface).unwrap();
                draw_font_sample(
                    &context,
                    width,
                    height,
                    "CPU 68%",
                    Some("roboto/Roboto-Bold.ttf"),
                    24,
                    color,
                )
                .unwrap();
            }
            let data = surface.data().unwrap();
            let target = ((u32::from(color[0])) << 16)
                | ((u32::from(color[1])) << 8)
                | u32::from(color[2]);
            let (mut backdrop, mut text_hits) = (0usize, 0usize);
            for chunk in data.as_chunks::<4>().0 {
                let px = u32::from_ne_bytes(*chunk) & 0x00ff_ffff;
                if px == 0x0010_1723 {
                    backdrop += 1;
                } else if px == target {
                    text_hits += 1;
                }
            }
            (backdrop, text_hits)
        };

        let (bg_green, hits_green) = count_pixels([0, 255, 0]);
        let (bg_red, hits_red) = count_pixels([255, 0, 0]);
        assert!(bg_green > 10_000);
        assert!(hits_green > 20);
        assert_eq!(bg_green, bg_red);
        assert_eq!(hits_green, hits_red);
    }

    #[test]
    fn draw_backdrop_renders_filled_outlined_shapes_and_lines() {
        let mut theme = Theme::default();
        // Filled square
        theme.place_shape(
            Shape::Square,
            Point { x: 40, y: 40 },
            [255, 0, 0],
            ShapeStyle {
                filled: true,
                line_width: 2,
                ..ShapeStyle::default()
            },
        );
        // Outlined square
        theme.place_shape(
            Shape::Square,
            Point { x: 140, y: 40 },
            [0, 255, 0],
            ShapeStyle {
                filled: false,
                line_width: 4,
                ..ShapeStyle::default()
            },
        );
        // Filled circle
        theme.place_shape(
            Shape::Circle,
            Point { x: 40, y: 140 },
            [0, 0, 255],
            ShapeStyle {
                filled: true,
                line_width: 2,
                ..ShapeStyle::default()
            },
        );
        // Outlined circle
        theme.place_shape(
            Shape::Circle,
            Point { x: 140, y: 140 },
            [255, 255, 0],
            ShapeStyle {
                filled: false,
                line_width: 4,
                ..ShapeStyle::default()
            },
        );
        // Horizontal line
        theme.place_shape(
            Shape::Line,
            Point { x: 80, y: 240 },
            [0, 255, 255],
            ShapeStyle {
                filled: false,
                line_width: 4,
                ..ShapeStyle::default()
            },
        );
        // Vertical line
        let vline = theme.place_shape(
            Shape::Line,
            Point { x: 240, y: 100 },
            [255, 0, 255],
            ShapeStyle {
                filled: false,
                line_width: 4,
                ..ShapeStyle::default()
            },
        );
        theme.item_mut(vline).unwrap().rect = Rect::new(236, 40, 8, 120);

        let size = theme.profile.size();
        let mut surface =
            cairo::ImageSurface::create(cairo::Format::Rgb24, size.width, size.height).unwrap();
        {
            let context = Context::new(&surface).unwrap();
            draw_backdrop(&context, &theme).unwrap();
        }
        surface.flush();
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        let pixel = |x: i32, y: i32| {
            let offset = y as usize * stride + x as usize * 4;
            u32::from_ne_bytes(data[offset..offset + 4].try_into().unwrap()) & 0x00ff_ffff
        };
        let bg = 0x0010_1723;
        // Filled square center is red
        assert_eq!(pixel(40, 40), 0x00ff_0000);
        // Outlined square border is green, center is background
        assert_eq!(pixel(101, 40), 0x0000_ff00);
        assert_eq!(pixel(140, 40), bg);
        // Filled circle center is blue, corner outside circle is background
        assert_eq!(pixel(40, 140), 0x0000_00ff);
        assert_eq!(pixel(1, 101), bg);
        // Outlined circle center is background, left rim is yellow
        assert_eq!(pixel(140, 140), bg);
        assert_eq!(pixel(102, 140), 0x00ff_ffff & 0x00ff_ff00);
        // Horizontal line midpoint is cyan
        assert_eq!(pixel(80, 240), 0x0000_ffff);
        // Vertical line midpoint is magenta
        assert_eq!(pixel(240, 100), 0x00ff_00ff);
    }

    #[test]
    fn draw_backdrop_renders_rounded_alpha_shapes_gradient_and_image_layer() {
        use crate::theme::ImageAsset;

        let mut theme = Theme::default();
        theme.set_backdrop_fill(BackdropFill::LinearGradient {
            start: [0, 0, 200],
            end: [200, 0, 0],
            angle: 0,
        });
        theme.place_shape(
            Shape::Square,
            Point { x: 160, y: 120 },
            [255, 255, 255],
            ShapeStyle {
                filled: true,
                line_width: 2,
                alpha: 128,
                corner_radius: 16,
            },
        );
        let icon = gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, true, 8, 24, 24).unwrap();
        icon.fill(0x00ff_00ff);
        theme.place_image(ImageAsset::from_pixbuf(icon), Point { x: 160, y: 240 }, Some("Icon".into()));
        let size = theme.profile.size();
        let mut surface =
            cairo::ImageSurface::create(cairo::Format::Rgb24, size.width, size.height).unwrap();
        {
            let context = Context::new(&surface).unwrap();
            draw_backdrop(&context, &theme).unwrap();
        }
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        let pixel = |x: usize, y: usize| {
            let idx = y * stride + x * 4;
            u32::from_ne_bytes(data[idx..idx + 4].try_into().unwrap()) & 0x00ff_ffff
        };
        assert_ne!(pixel(10, 10), pixel(300, 10));
        assert_eq!(pixel(160, 240), 0x0000_ff00);
        assert!(pixel(160, 120) != 0x00ff_ffff);
    }

    #[test]
    fn bar_fill_respects_reverse_direction_and_radial_supports_ellipse_and_offset() {
        let h_rect = Rect::new(10, 20, 100, 10);
        assert_eq!(bar_fill_rect(h_rect, 0.25, false), Rect::new(10, 20, 25, 10));
        assert_eq!(bar_fill_rect(h_rect, 0.25, true), Rect::new(85, 20, 25, 10));

        let v_rect = Rect::new(10, 20, 10, 100);
        assert_eq!(bar_fill_rect(v_rect, 0.25, false), Rect::new(10, 95, 10, 25));
        assert_eq!(bar_fill_rect(v_rect, 0.25, true), Rect::new(10, 20, 10, 25));

        assert_eq!(offset_rect(Rect::new(10, 20, 40, 40), [5, -3]), Rect::new(15, 17, 40, 40));

        let mut surface = cairo::ImageSurface::create(cairo::Format::Rgb24, 100, 100).unwrap();
        let context = Context::new(&surface).unwrap();
        set_color(&context, [0, 0, 0]);
        context.paint().unwrap();
        let radial = RadialStyle {
            width: Some(10),
            angle_start: 135,
            angle_end: 45,
            angle_sep: 5,
            angle_steps: 10,
            bar_decoration: RadialDecoration::Ellipse,
            custom_bbox: Some([5, 5, 95, 95]),
            ..RadialStyle::default()
        };
        draw_radial(&context, Rect::new(0, 0, 100, 100), 0.6, [0, 255, 0], radial).unwrap();
        drop(context);
        let data = surface.data().unwrap();
        assert!(data.iter().any(|&b| b > 0));
    }
}
