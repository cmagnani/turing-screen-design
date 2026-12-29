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
    /// Returns the default unzoomed canvas centered on the screen.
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

    /// Returns whether `self` is zoomed in past the fit scale.
    pub fn is_zoomed_in(self) -> bool {
        self.factor > 1.0
    }

    /// Computes the canvas `Viewport` for `self` within the given display area.
    /// - `area`: available widget dimensions in logical pixels.
    /// - `screen`: logical screen dimensions of the theme.
    pub fn viewport(self, area: Size, screen: Size) -> Viewport {
        // Choice: clamp the effective scale to `Self::MAX_SCALE` to prevent excessive magnification.
        let scale = (Viewport::fit_scale(area, screen) * self.factor).min(Self::MAX_SCALE);
        Viewport {
            x: canvas_origin(area.width, f64::from(screen.width) * scale, self.center_x),
            y: canvas_origin(area.height, f64::from(screen.height) * scale, self.center_y),
            scale,
            screen,
        }
    }

    /// Returns an updated zoom state from `self` after scrolling around a cursor position.
    /// - `area`: available widget dimensions in logical pixels.
    /// - `screen`: logical screen dimensions of the theme.
    /// - `cursor`: pointer `(x, y)` coordinates in widget space to keep anchored.
    /// - `delta`: vertical scroll delta where negative values zoom in.
    pub fn scrolled(self, area: Size, screen: Size, cursor: (f64, f64), delta: f64) -> Self {
        let before = self.viewport(area, screen);
        let fit_scale = Viewport::fit_scale(area, screen);
        // Choice: scale exponentially by `1.2` per scroll step and clamp relative to `fit_scale` and `Self::MAX_SCALE`.
        let scale = (before.scale * 1.2_f64.powf(-delta))
            .clamp(fit_scale * 0.5, (fit_scale * 16.0).min(Self::MAX_SCALE));
        // Leave the zoom state unchanged when clamping prevents any scale change.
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

    /// Returns a panned copy of `self` shifted by the given pointer delta when zoomed in.
    /// - `area`: available widget dimensions in logical pixels.
    /// - `screen`: logical screen dimensions of the theme.
    /// - `dx`: horizontal drag offset in widget pixels.
    /// - `dy`: vertical drag offset in widget pixels.
    pub fn panned(self, area: Size, screen: Size, dx: f64, dy: f64) -> Self {
        // Ignore panning while the canvas is not zoomed in.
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

    /// Returns a copy of `self` centered on the given screen coordinate.
    /// - `screen`: logical screen dimensions of the theme.
    /// - `point`: target screen coordinate to center on.
    pub fn centered(self, screen: Size, point: Point) -> Self {
        Self {
            center_x: f64::from(point.x) / f64::from(screen.width),
            center_y: f64::from(point.y) / f64::from(screen.height),
            ..self
        }
    }
}

/// Computes the clamped top-left canvas origin for a given center fraction.
/// - `area`: available widget size along one axis.
/// - `scaled`: scaled screen size along the same axis.
/// - `center`: normalized center coordinate relative to the screen.
fn canvas_origin(area: i32, scaled: f64, center: f64) -> f64 {
    let remaining = f64::from(area) - scaled;
    // Choice: clamp so the canvas stays centered when smaller than `area` and cannot pan past its edges when larger.
    (f64::from(area) / 2.0 - scaled * center).clamp(remaining.min(0.0), remaining.max(0.0))
}

/// Converts a canvas origin back into a clamped normalized center coordinate.
/// - `area`: available widget size along one axis.
/// - `scaled`: scaled screen size along the same axis.
/// - `origin`: canvas top-left coordinate in widget space.
fn canvas_center(area: i32, scaled: f64, origin: f64) -> f64 {
    let remaining = f64::from(area) - scaled;
    // Choice: clamp `origin` to valid pan bounds before converting back to a normalized center fraction.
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
    /// Computes the default scale factor that fits a screen inside the available area with padding.
    /// - `area`: available widget dimensions in logical pixels.
    /// - `screen`: logical screen dimensions of the theme.
    fn fit_scale(area: Size, screen: Size) -> f64 {
        // Choice: reserve 32 pixels of margin around the canvas and clamp the numerator to at least 1 pixel.
        let zoom_x = f64::from((area.width - 32).max(1)) / f64::from(screen.width);
        let zoom_y = f64::from((area.height - 32).max(1)) / f64::from(screen.height);
        // Choice: allow up to 4.0x fit scale for tiny screens (`<= 160` px) and 1.6x for larger screens.
        let max_zoom = if screen.width.max(screen.height) <= 160 {
            4.0
        // Cap larger displays at a moderate zoom level so they remain comfortable to view.
        } else {
            1.6
        };
        zoom_x.min(zoom_y).min(max_zoom)
    }

    /// Converts widget coordinates into rounded screen coordinates using `self`.
    /// - `x`: horizontal pointer coordinate in widget space.
    /// - `y`: vertical pointer coordinate in widget space.
    pub fn pointer(self, x: f64, y: f64) -> Point {
        Point::rounded((x - self.x) / self.scale, (y - self.y) / self.scale)
    }

    /// Returns whether a screen-space point falls within the screen bounds of `self`.
    /// - `point`: screen coordinate to test.
    pub fn contains(self, point: Point) -> bool {
        Rect::new(0, 0, self.screen.width, self.screen.height).contains(point)
    }

    /// Returns the resize handle size in screen pixels for the current scale of `self`.
    pub fn handle_size(self) -> i32 {
        // Choice: target an 11-pixel handle on screen and clamp to at least 1 pixel in theme space.
        (11.0 / self.scale).round().max(1.0) as i32
    }

    /// Returns the bottom-right resize handle rectangle for a group selection within `self`.
    /// - `bounds`: bounding rectangle of the selected group in screen coordinates.
    pub fn group_handle(self, bounds: Rect) -> Rect {
        let size = self.handle_size();
        // Choice: clamp the handle position so it stays inside the visible screen bounds.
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

/// Draws the editor canvas with bezel, theme layers, overlays, and optional live sensor data.
/// - `context`: Cairo drawing context for the editor widget.
/// - `theme`: theme being edited or previewed.
/// - `viewport`: transform mapping theme coordinates into widget space.
/// - `mode`: editing overlay configuration or preview scenario.
/// - `live`: optional live sensor snapshot used instead of simulated values.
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
        // Show simulated load metrics while editing so meters remain visible.
        CanvasMode::Editing { .. } => Scenario::Load,
        // Render the selected preview scenario.
        CanvasMode::Preview(scenario) => scenario,
    };
    draw_items(context, theme, scenario, live)?;
    context.restore()?;

    context.set_line_width(1.0 / viewport.scale);
    screen_outline(context, visible, circular);
    set_color(context, [66, 83, 112]);
    context.stroke()?;

    // Skip editing overlays when rendering in preview mode.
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
    // Draw the alignment grid when a positive grid step is enabled.
    if let Some(step) = grid_step.filter(|&step| step > 0) {
        context.save()?;
        context.set_line_width(1.0 / viewport.scale);
        context.set_source_rgba(154.0 / 255.0, 184.0 / 255.0, 1.0, 0.22);
        let mut x = step;
        // Draw vertical grid lines spaced by `step` across the screen.
        while x < viewport.screen.width {
            context.move_to(f64::from(x), 0.0);
            context.line_to(f64::from(x), f64::from(viewport.screen.height));
            x += step;
        }
        let mut y = step;
        // Draw horizontal grid lines spaced by `step` across the screen.
        while y < viewport.screen.height {
            context.move_to(0.0, f64::from(y));
            context.line_to(f64::from(viewport.screen.width), f64::from(y));
            y += step;
        }
        context.stroke()?;
        context.restore()?;
    }
    // Draw dashed outlines around visible unselected items without issues.
    if outlines {
        context.save()?;
        context.set_line_width(1.0 / viewport.scale);
        for item in &theme.items {
            // Skip hidden items and items that already receive selection or issue outlines.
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
        // Skip selected elements that no longer resolve to a bounding rectangle.
        let Some(rect) = theme.rect(*element) else {
            continue;
        };
        // Choice: highlight the last element in a multi-selection as the alignment reference.
        let reference = selected.len() > 1 && selected.last() == Some(element);
        set_color(
            context,
            // Use the reference color for the anchor element and the guide color otherwise.
            if reference {
                REFERENCE_COLOR
            // Fall back to the standard selection outline color.
            } else {
                GUIDE_COLOR
            },
        );
        rectangle(context, rect);
        context.stroke()?;
        // Show the resize handle only when a single element is selected.
        if selected.len() == 1 {
            rectangle(context, rect.handle(viewport.handle_size()));
            context.fill()?;
        }
    }

    context.set_dash(&[4.0 / viewport.scale, 3.0 / viewport.scale], 0.0);
    set_color(context, [255, 139, 143]);
    for item in &theme.items {
        // Outline visible items that currently have validation issues.
        if item.visible && issues.contains(&item.element()) {
            rectangle(context, item.rect);
        }
    }
    context.stroke()?;

    // Draw the drag-selection marquee rectangle when active.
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
    // Draw the vertical snapping guide line when active.
    if let Some(x) = guides.x {
        context.move_to(f64::from(x), 0.0);
        context.line_to(f64::from(x), f64::from(viewport.screen.height));
    }
    // Draw the horizontal snapping guide line when active.
    if let Some(y) = guides.y {
        context.move_to(0.0, f64::from(y));
        context.line_to(f64::from(viewport.screen.width), f64::from(y));
    }
    context.stroke()?;
    context.restore()?;

    // Draw the group bounding box and resize handle for multi-element selections.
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

/// Appends the visible screen boundary path to the Cairo context.
/// - `context`: Cairo drawing context receiving the path.
/// - `screen`: bounding rectangle of the visible screen area.
/// - `circular`: whether to trace a circular display instead of a rectangle.
fn screen_outline(context: &Context, screen: Rect, circular: bool) {
    // Trace a full circle inscribed in `screen` for round displays.
    if circular {
        let radius = f64::from(screen.size.width) / 2.0;
        context.arc(radius, radius, radius, 0.0, std::f64::consts::TAU);
    // Trace a standard rectangular outline otherwise.
    } else {
        rectangle(context, screen);
    }
}

/// Draws the dark outer bezel frame around the canvas viewport.
/// - `context`: Cairo drawing context receiving the bezel.
/// - `viewport`: viewport defining the screen placement and scale.
/// - `circular`: whether to render a circular bezel instead of a rounded rectangle.
fn draw_bezel(context: &Context, viewport: Viewport, circular: bool) -> Result<(), cairo::Error> {
    // Choice: surround the screen with a fixed 6-pixel rim and 12-pixel corner radius.
    let rim = 6.0;
    let left = viewport.x - rim;
    let top = viewport.y - rim;
    let right = viewport.x + f64::from(viewport.screen.width) * viewport.scale + rim;
    let bottom = viewport.y + f64::from(viewport.screen.height) * viewport.scale + rim;
    let radius = 12.0;
    let corner = std::f64::consts::FRAC_PI_2;
    context.new_sub_path();
    // Draw a circular bezel centered on the viewport bounds.
    if circular {
        context.arc(
            (left + right) / 2.0,
            (top + bottom) / 2.0,
            (right - left) / 2.0,
            0.0,
            std::f64::consts::TAU,
        );
    // Draw a rounded-rectangle bezel using four quarter-circle corner arcs.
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

/// Fills the context with a repeating black-and-white transparency checkerboard.
/// - `context`: Cairo drawing context to paint.
fn draw_checkerboard(context: &Context) -> Result<(), cairo::Error> {
    // Choice: use 16-pixel squares in a 32x32 repeating tile for crisp nearest-neighbor scaling.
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

/// Draws the theme backdrop fill, background image, and item backdrops without the editor checkerboard.
/// - `context`: Cairo drawing context receiving the backdrop.
/// - `theme`: theme providing backdrop settings and visible items.
pub fn draw_backdrop(context: &Context, theme: &Theme) -> Result<(), cairo::Error> {
    draw_backdrop_layers(context, theme, false)
}

/// Draws the backdrop fill or checkerboard, optional background image, and per-item backdrop layers.
/// - `context`: Cairo drawing context receiving the layers.
/// - `theme`: theme providing backdrop settings, background image, and items.
/// - `checkerboard`: whether to show a checkerboard when the backdrop uses its default fill.
fn draw_backdrop_layers(
    context: &Context,
    theme: &Theme,
    checkerboard: bool,
) -> Result<(), cairo::Error> {
    // Show the transparency checkerboard in the editor when the backdrop is still the default fill.
    if checkerboard && theme.backdrop == BackdropFill::default() {
        draw_checkerboard(context)?;
    // Otherwise paint the configured solid or gradient backdrop fill.
    } else {
        draw_backdrop_fill(context, theme.backdrop, theme.profile.size())?;
    }
    // Render the background image when one is configured and visible.
    if let Some(background) = &theme.background
        && background.visible
    {
        context.save()?;
        rectangle(context, background.rect);
        context.clip();
        // Choice: apply the box blur only when `blur_radius` is positive and fall back to the original image on failure.
        let source = if background.blur_radius > 0 {
            blurred_pixbuf(&background.image, background.blur_radius)
                .unwrap_or_else(|| background.image.clone())
        // Reuse the unblurred image directly when no blur is configured.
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
        // Darken the background image with a translucent black overlay when dimming is configured.
        if background.dim_opacity > 0 {
            context.save()?;
            rectangle(context, background.rect);
            context.set_source_rgba(0.0, 0.0, 0.0, f64::from(background.dim_opacity) / 255.0);
            context.fill()?;
            context.restore()?;
        }
    }
    for item in &theme.items {
        // Skip hidden items.
        if !item.visible {
            continue;
        }
        // Handle imported items using their explicit background color instead of native backdrops.
        if let Some(style) = &item.imported {
            // Paint the imported item background when enabled and a color is specified.
            if item.show_background
                && let Some(color) = style.background
            {
                let region = match &item.content {
                    // Use the full item rectangle for labels, shapes, and images.
                    Content::Label(_) | Content::Shape(..) | Content::Image { .. } => item.rect,
                    // Restrict metric backgrounds to the value region.
                    Content::Metric(_, presentation) => item.metric_value_rect(*presentation),
                    // Restrict custom metric backgrounds to the value region.
                    Content::CustomMetric(s) => item.metric_value_rect(s.presentation),
                };
                rectangle(context, region);
                set_color(context, color);
                context.fill()?;
            }
            continue;
        }
        match &item.content {
            // Render vector shapes directly on the backdrop layer.
            Content::Shape(shape, style) => {
                draw_shape(context, item.rect, item.color, *shape, *style)?;
            }
            // Render embedded image assets clipped to the item bounds with their opacity.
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
            // Draw native panel and bar-track backdrops for built-in metrics.
            Content::Metric(_, presentation) => {
                draw_native_metric_backdrop(context, item, *presentation)?;
            }
            // Draw native panel and bar-track backdrops for custom metrics.
            Content::CustomMetric(sensor) => {
                draw_native_metric_backdrop(context, item, sensor.presentation)?;
            }
            // Labels do not draw a native backdrop layer.
            Content::Label(_) => {}
        }
    }
    Ok(())
}

/// Draws the optional panel background and bar track for a native metric item.
/// - `context`: Cairo drawing context receiving the backdrop.
/// - `item`: metric item describing bounds, colors, and flags.
/// - `presentation`: presentation mode controlling whether a bar track is drawn.
fn draw_native_metric_backdrop(
    context: &Context,
    item: &Item,
    presentation: Presentation,
) -> Result<(), cairo::Error> {
    // Draw the filled panel and 1-pixel border when the item background is enabled.
    if item.show_background {
        rectangle(context, item.rect);
        // Choice: fall back to a dark slate panel color when no explicit block color is set.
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
    // Draw the empty progress bar track for bar-style metrics.
    if presentation == Presentation::Bar {
        let bar_rect = item.metric_value_rect(presentation);
        rectangle(context, bar_rect);
        set_color(context, item.bar_track_color());
        context.fill()?;
        // Draw a 1-pixel border around the bar track when bar outlining is enabled.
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

/// Paints a solid color or gradient fill across the full screen area.
/// - `context`: Cairo drawing context to paint.
/// - `fill`: backdrop fill definition (solid, linear gradient, or radial gradient).
/// - `size`: screen dimensions used to size gradients.
fn draw_backdrop_fill(context: &Context, fill: BackdropFill, size: Size) -> Result<(), cairo::Error> {
    let w = f64::from(size.width);
    let h = f64::from(size.height);
    match fill {
        // Fill the entire canvas with a single solid color.
        BackdropFill::Solid(color) => {
            set_color(context, color);
            context.paint()
        }
        // Build an angled linear gradient spanning the screen from its center.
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
        // Build a centered radial gradient reaching the corners of the screen.
        BackdropFill::RadialGradient { inner, outer } => {
            let cx = w * 0.5;
            let cy = h * 0.5;
            let radius = (w * w + h * h).sqrt() * 0.5;
            // Choice: clamp the outer radius to at least 1 pixel so Cairo accepts degenerate sizes.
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

/// Applies a separable two-pass box blur to a pixbuf and returns the blurred copy.
/// - `src`: source `Pixbuf` image to blur.
/// - `radius`: requested blur radius in pixels, clamped to `1..=20`.
fn blurred_pixbuf(src: &gtk::gdk_pixbuf::Pixbuf, radius: u8) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    // Choice: clamp the blur radius to `1..=20` pixels to bound blur cost.
    let r = radius.clamp(1, 20) as usize;
    let w = src.width() as usize;
    let h = src.height() as usize;
    let ch = src.n_channels() as usize;
    let stride = src.rowstride() as usize;
    // Bail out on empty images or formats without RGB channels.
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

/// Appends a rectangle path with optional rounded corners to the Cairo context.
/// - `context`: Cairo drawing context receiving the path.
/// - `x`: left edge of the rectangle.
/// - `y`: top edge of the rectangle.
/// - `w`: rectangle width.
/// - `h`: rectangle height.
/// - `radius`: requested corner radius, clamped to half the shorter side.
fn rounded_rectangle_path(context: &Context, x: f64, y: f64, w: f64, h: f64, radius: f64) {
    // Choice: clamp the corner radius to half the smaller dimension so arcs never overlap.
    let r = radius.clamp(0.0, (w / 2.0).min(h / 2.0));
    // Emit a plain sharp-cornered rectangle when the radius is zero or negative.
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

/// Draws a clipped square, ellipse, or line shape with the requested color and style.
/// - `context`: Cairo drawing context receiving the shape.
/// - `rect`: bounding rectangle clipping and sizing the shape.
/// - `color`: RGB color applied to the fill or stroke.
/// - `shape`: shape geometry variant to render.
/// - `style`: stroke width, alpha, fill mode, and corner radius settings.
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
    // Choice: clamp the stroke width to `1..=MAX_SHAPE_LINE_WIDTH`.
    let lw = f64::from(style.line_width.clamp(1, MAX_SHAPE_LINE_WIDTH));
    let alpha = f64::from(style.alpha) / 255.0;
    let [r, g, b] = color.map(|c| f64::from(c) / 255.0);

    context.save()?;
    rectangle(context, rect);
    context.clip();
    context.set_source_rgba(r, g, b, alpha);
    match shape {
        // Draw a filled or stroked rounded rectangle.
        Shape::Square => {
            let radius = f64::from(style.corner_radius.max(0));
            // Choice: fill the shape when explicitly filled or when a double stroke would cover the interior.
            if style.filled || lw * 2.0 >= w.min(h) {
                rounded_rectangle_path(context, x, y, w, h, radius);
                context.fill()?;
            // Otherwise inset the path by half the line width so the stroke stays inside `rect`.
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
        // Draw a filled or stroked ellipse scaled to fit `rect`.
        Shape::Circle => {
            let cx = x + w / 2.0;
            let cy = y + h / 2.0;
            // Choice: fill the ellipse when explicitly filled or when a double stroke would cover the interior.
            if style.filled || lw * 2.0 >= w.min(h) {
                context.save()?;
                context.translate(cx, cy);
                context.scale((w / 2.0).max(0.5), (h / 2.0).max(0.5));
                context.arc(0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                context.restore()?;
                context.fill()?;
            // Otherwise shrink the radii by half the line width so the stroke stays inside `rect`.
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
        // Draw a straight line centered along the longer axis of `rect`.
        Shape::Line => {
            context.set_line_cap(cairo::LineCap::Butt);
            // Draw horizontally when the bounding box is at least as wide as it is tall.
            if rect.size.width >= rect.size.height {
                let mid_y = y + h / 2.0;
                context.move_to(x, mid_y);
                context.line_to(x + w, mid_y);
                context.set_line_width(lw.min(h));
            // Draw vertically when the bounding box is taller than it is wide.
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

/// Estimates the largest font size that fits text inside a rectangle up to a maximum.
/// - `text`: string whose character count limits the width.
/// - `rect`: target bounding rectangle for the text.
/// - `max`: upper bound on the returned font size in pixels.
fn font_size(text: &str, rect: Rect, max: i32) -> i32 {
    let glyphs = text.chars().count().max(1) as f64;
    // Choice: assume an average glyph width of `0.68` em with 6 px horizontal and 4 px vertical padding.
    let width_limit = (f64::from(rect.size.width - 6) / (glyphs * 0.68)).floor() as i32;
    max.min(rect.size.height - 4).min(width_limit).max(1)
}

/// Computes the effective font size for an item within a target rectangle.
/// - `item`: theme item providing optional explicit or imported font preferences.
/// - `text`: string to be rendered inside `rect`.
/// - `rect`: bounding rectangle available for the text.
/// - `fallback`: default font size used when the item specifies none.
pub fn item_font_size(item: &Item, text: &str, rect: Rect, fallback: i32) -> i32 {
    // Honor an explicit font size clamped to `1..=128` pixels.
    if let Some(size) = item.font_size {
        return size.clamp(1, 128);
    }
    // Scale imported item fonts using a slightly tighter glyph ratio and taller height allowance.
    if item.imported.is_some() {
        let preferred = item.preferred_font(fallback);
        // Choice: assume `0.6` em average width and allow up to `5/4` of `rect.size.height` for imported fonts.
        let width_limit =
            (f64::from(rect.size.width) / (text.chars().count().max(1) as f64 * 0.6)) as i32;
        return preferred
            .min(width_limit)
            .min(rect.size.height * 5 / 4)
            .max(1);
    }
    font_size(text, rect, fallback)
}

/// Maps an optional font name to a Cairo fallback family, slant, and weight tuple.
/// - `font`: optional font identifier or path; defaults to `MONITOR_FONT`.
fn font_preview_spec(font: Option<&str>) -> (&'static str, FontSlant, FontWeight) {
    let normalized = font.unwrap_or(MONITOR_FONT).to_ascii_lowercase();
    // Select italic slant when the font name indicates italic or oblique styling.
    let slant = if normalized.contains("italic") || normalized.contains("oblique") {
        FontSlant::Italic
    // Default to upright text otherwise.
    } else {
        FontSlant::Normal
    };
    // Select bold weight for bold, black, or heavy font variants.
    let weight = if normalized.contains("bold")
        || normalized.contains("black")
        || normalized.contains("heavy")
    {
        FontWeight::Bold
    // Default to normal weight otherwise.
    } else {
        FontWeight::Normal
    };
    // Choice: classify known serif and sans-serif font names explicitly and fall back to `monospace`.
    let family = if normalized.contains("serif") || normalized.contains("mincho") {
        "serif"
    // Match known sans-serif font prefixes shipped with imported themes.
    } else if normalized.starts_with("roboto/")
        || normalized.starts_with("geforce/")
        || normalized.starts_with("racespace/")
        || normalized.starts_with("glowsanssc")
        || normalized.starts_with("sourcehansans")
    {
        "sans-serif"
    // Fall back to a monospace face for all other fonts.
    } else {
        "monospace"
    };
    (family, slant, weight)
}

/// Selects the approximate Cairo font face matching an optional item font name.
/// - `context`: Cairo drawing context whose font face is updated.
/// - `font`: optional font identifier passed to `font_preview_spec`.
fn select_item_font(context: &Context, font: Option<&str>) {
    let (family, slant, weight) = font_preview_spec(font);
    context.select_font_face(family, slant, weight);
}

/// Renders a centered font preview sample onto a dark background surface.
/// - `context`: Cairo drawing context receiving the sample.
/// - `width`: target surface width in pixels.
/// - `height`: target surface height in pixels.
/// - `text`: sample string to draw.
/// - `font`: optional font identifier used to select the preview face.
/// - `size`: requested font size in pixels, clamped to `1..=128`.
/// - `color`: RGB color of the sample text.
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
    // Choice: inset the sample rectangle by 8 px horizontally and 4 px vertically, clamping dimensions to at least 1 px.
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

/// Renders a theme preview surface clipped to the visible screen outline.
/// - `theme`: theme defining the screen profile, backdrop, and items.
/// - `scenario`: preview scenario controlling simulated metric values.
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

/// Draws all visible text and metric items onto a Cairo context.
/// - `context`: Cairo drawing context to render into.
/// - `theme`: theme containing the ordered list of items.
/// - `scenario`: preview scenario selecting simulated or live values.
/// - `live`: optional snapshot supplying real-time sensor readings.
fn draw_items(
    context: &Context,
    theme: &Theme,
    scenario: Scenario,
    live: Option<&LiveSnapshot>,
) -> Result<(), cairo::Error> {
    use Presentation::{Bar, History, Radial, Value};
    for item in &theme.items {
        // Skip hidden items without drawing them.
        if !item.visible {
            continue;
        }
        select_item_font(context, item.font());
        match &item.content {
            // Draw plain text labels using the item font and alignment.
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
            // Skip shapes and images because this pass renders only text and metric widgets.
            Content::Shape(..) | Content::Image { .. } => {}
            // Render custom sensors with their optional label and sample value.
            Content::CustomMetric(sensor) => {
                // Choice: fall back to the sensor name when no custom label is configured.
                let label = item.metric_label_text().unwrap_or(sensor.name.as_str());
                let rect = item.metric_label_rect();
                // Draw the metric label only when present and enabled.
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
                // Choice: default the value range to `0.0..=100.0` when unspecified.
                let (min, max) = item.options.range.unwrap_or((0.0, 100.0));
                let fill = match scenario {
                    // Choice: show a low baseline fill for idle previews.
                    Scenario::Idle => 0.15,
                    // Fill completely in the maximum preview scenario.
                    Scenario::Maximum => 1.0,
                    // Derive fill from the leading number in the sample text for load or live views.
                    Scenario::Load | Scenario::Live => {
                        let parsed = sensor
                            .sample
                            .split_whitespace()
                            .next()
                            .and_then(|s| s.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.').parse::<f64>().ok())
                            .unwrap_or((min + max) * 0.5);
                        let span = max - min;
                        // Normalize and clamp the parsed reading when the range has positive width.
                        if span > 0.0 {
                            ((parsed - min) / span).clamp(0.0, 1.0)
                        // Choice: fall back to the midpoint for degenerate ranges.
                        } else {
                            0.5
                        }
                    }
                };
                match sensor.presentation {
                    // Render the raw sample text.
                    Value => draw_text(
                        context,
                        &sensor.sample,
                        value,
                        item.color,
                        item_font_size(item, &sensor.sample, value, 30),
                        item.alignment(),
                        item.vertical_alignment(),
                    )?,
                    // Render a proportional filled bar.
                    Bar => {
                        let filled = bar_fill_rect(value, fill, item.reverse_direction());
                        rectangle(context, filled);
                        set_color(context, item.color);
                        context.fill()?;
                    }
                    // Render a synthetic history sparkline without live series data.
                    History => draw_history(context, item, value, fill, None)?,
                    // Render a radial gauge and its optional centered text.
                    Radial => {
                        let radial = item.radial_style();
                        draw_radial(context, value, fill, item.color, radial)?;
                        // Draw the sample text only when radial labels are enabled.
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
            // Render built-in metrics using live readings when available or simulated values.
            Content::Metric(metric, presentation) => {
                // Look up a live snapshot reading only in live scenario mode.
                let live_reading = if scenario == Scenario::Live {
                    live.and_then(|snap| snap.get(*metric))
                } else {
                    None
                };
                // Choice: fall back to the metric's default label when no custom label is configured.
                let label = item.metric_label_text().unwrap_or(metric.label());
                let rect = item.metric_label_rect();
                // Draw the metric label only when present and enabled.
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
                    // Prefer the live reading fraction when available.
                    if let Some(reading) = live_reading {
                        return item.fill_fraction(*metric, reading.value);
                    }
                    match scenario {
                        // Fill completely in the maximum preview scenario.
                        Scenario::Maximum => 1.0,
                        // Use the simulated metric value for all other scenarios.
                        _ => item.fill_fraction(
                            *metric,
                            metric.simulated_value(scenario, *presentation),
                        ),
                    }
                };
                // Format live reading text according to the unit visibility setting.
                let display_text = if let Some(reading) = live_reading {
                    // Keep the full live text when units are shown.
                    if item.show_unit() {
                        reading.text.clone()
                    // Strip the trailing unit suffix when units are hidden.
                    } else {
                        strip_unit(&reading.text)
                    }
                // Fall back to formatted simulated text without a live reading.
                } else {
                    metric_display_text(*metric, item, scenario)
                };
                match presentation {
                    // Render the formatted value sized against the metric's fitting template.
                    Value => draw_text(
                        context,
                        &display_text,
                        value,
                        item.color,
                        item_font_size(item, metric.fitting_text(), value, 30),
                        item.alignment(),
                        item.vertical_alignment(),
                    )?,
                    // Render a proportional filled bar.
                    Bar => {
                        let filled = bar_fill_rect(value, fill(), item.reverse_direction());
                        rectangle(context, filled);
                        set_color(context, item.color);
                        context.fill()?;
                    }
                    // Render the live history series when available, or a synthetic curve otherwise.
                    History => {
                        let series = live_reading.map(|r| {
                            let (min, max) = item.range(*metric);
                            // Choice: clamp span to at least `1e-6` to avoid division by zero.
                            let span = (max - min).max(1e-6);
                            r.history
                                .iter()
                                .map(|v| ((v - min) / span).clamp(0.0, 1.0))
                                .collect::<Vec<_>>()
                        });
                        draw_history(context, item, value, fill(), series.as_deref())?;
                    }
                    // Render a radial gauge and its optional centered text.
                    Radial => {
                        let radial = item.radial_style();
                        draw_radial(context, value, fill(), item.color, radial)?;
                        // Draw the value text only when radial labels are enabled.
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

/// Renders a theme under the load scenario and returns the RGB color at `point`.
/// - `theme`: theme to render.
/// - `point`: pixel coordinate to sample inside the theme bounds.
pub fn sample_theme_pixel(theme: &Theme, point: Point) -> Option<Color> {
    let screen = theme.profile.size();
    // Return `None` immediately when the point lies outside the screen bounds.
    if !Rect::new(0, 0, screen.width, screen.height).contains(point) {
        return None;
    }
    // Choice: render using `Rgb24` under `Scenario::Load` to read opaque pixel channels.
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
    // Guard against out-of-bounds reads into the backing buffer.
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

/// Formats the simulated display text for a built-in metric.
/// - `metric`: built-in metric to format.
/// - `item`: theme item supplying optional format and unit visibility settings.
/// - `scenario`: preview scenario driving the simulated reading.
fn metric_display_text(metric: crate::metric::Metric, item: &Item, scenario: Scenario) -> String {
    use crate::metric::Metric;
    // Apply custom formatting templates for clock and date metrics when configured.
    if let Some(format) = item.format() {
        match metric {
            // Render a fixed sample time for clock previews.
            Metric::Time => return format_clock_preview(format),
            // Render a fixed sample date for date previews.
            Metric::Date => return format_date_preview(format),
            // Ignore format overrides for other metric types.
            _ => {}
        }
    }
    let raw = metric.simulated_text(scenario);
    // Keep the raw simulated text when units are enabled.
    if item.show_unit() {
        raw.to_owned()
    // Strip the unit suffix when units are hidden.
    } else {
        strip_unit(raw)
    }
}

/// Removes a trailing unit suffix from a formatted reading string.
/// - `raw`: raw formatted reading that may include a unit.
pub(crate) fn strip_unit(raw: &str) -> String {
    let trimmed = raw.trim();
    // Choice: prefer splitting at the first space when value and unit are space-separated.
    if let Some((num, _)) = trimmed.split_once(' ') {
        return num.to_owned();
    }
    let stripped = trimmed.trim_end_matches(|ch: char| !ch.is_ascii_digit() && ch != '.');
    // Keep the original trimmed text when stripping would leave an empty string.
    if stripped.is_empty() {
        trimmed.to_owned()
    // Return the extracted numeric prefix.
    } else {
        stripped.to_owned()
    }
}

/// Replaces clock format tokens with fixed sample time values.
/// - `format`: clock format template string.
fn format_clock_preview(format: &str) -> String {
    // Choice: use fixed sample values (`16:42:18 PM`) for deterministic previews.
    format
        .replace("HH", "16")
        .replace("hh", "04")
        .replace("mm", "42")
        .replace("ss", "18")
        .replace("a", "PM")
}

/// Replaces named or token-based date formats with fixed sample date text.
/// - `format`: preset name or date format template string.
fn format_date_preview(format: &str) -> String {
    match format {
        // Map the short preset to a compact numeric date.
        "short" => "25/12/26".to_owned(),
        // Map the medium preset to an abbreviated French month name.
        "medium" => "25 déc. 2026".to_owned(),
        // Map the long preset to a full French month name.
        "long" => "25 décembre 2026".to_owned(),
        // Replace individual date tokens in custom format strings.
        other => other
            .replace("yyyy", "2026")
            .replace("yy", "26")
            .replace("MMMM", "décembre")
            .replace("MMM", "déc.")
            .replace("MM", "12")
            .replace("dd", "25"),
    }
}

/// Draws a metric history sparkline with an optional axis and live sample series.
/// - `context`: Cairo drawing context.
/// - `item`: theme item providing colors and history styling.
/// - `rect`: bounding rectangle for the sparkline.
/// - `value`: fallback normalized value in `0.0..=1.0` for synthetic previews.
/// - `series`: optional slice of normalized samples to plot instead of synthetic data.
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
    // Choice: subtract 1 px so the final stroke stays inside the clipped bounds.
    let width = f64::from(rect.size.width - 1);
    let height = f64::from(rect.size.height - 1);
    let style = item.history_style();
    // Draw left and bottom axis lines when an axis color is configured.
    if let Some(color) = style.axis_color {
        set_color(context, color);
        context.set_line_width(1.0);
        // Choice: offset by `0.5` px to align 1 px axis strokes with pixel centers.
        context.move_to(x + 0.5, y);
        context.line_to(x + 0.5, y + height + 0.5);
        context.line_to(x + width, y + height + 0.5);
        context.stroke()?;
    }
    set_color(context, item.color);
    context.set_line_width(f64::from(style.line_width));
    context.new_sub_path();
    // Plot the live sample series when at least two points are available.
    if let Some(samples) = series.filter(|s| s.len() >= 2) {
        for (idx, &fraction) in samples.iter().enumerate() {
            let phase = idx as f64 / (samples.len() - 1) as f64;
            context.line_to(x + phase * width, y + (1.0 - fraction.clamp(0.0, 1.0)) * height);
        }
    // Generate a deterministic synthetic wave converging toward the target value.
    } else {
        // Choice: clamp sample count to `2..=80` for valid interpolation and bounded work.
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

/// Translates a rectangle by the given horizontal and vertical pixel offsets.
/// - `rect`: source rectangle to move.
/// - `[dx, dy]`: horizontal and vertical pixel offsets to apply.
fn offset_rect(rect: Rect, [dx, dy]: [i32; 2]) -> Rect {
    Rect::new(
        rect.position.x + dx,
        rect.position.y + dy,
        rect.size.width,
        rect.size.height,
    )
}

/// Computes the filled sub-rectangle of a progress bar for a normalized fraction.
/// - `rect`: full bounding rectangle of the bar.
/// - `fraction`: fill ratio clamped to `0.0..=1.0`.
/// - `reverse`: whether to fill from the trailing edge instead of the leading edge.
fn bar_fill_rect(rect: Rect, fraction: f64, reverse: bool) -> Rect {
    let f = fraction.clamp(0.0, 1.0);
    // Choice: treat bars wider than tall as horizontal and all others as vertical.
    if rect.size.width > rect.size.height {
        let filled_w = (f64::from(rect.size.width) * f).floor() as i32;
        // Anchor horizontal bars on the right edge when reversed.
        let x = if reverse {
            rect.position.x + rect.size.width - filled_w
        // Anchor horizontal bars on the left edge by default.
        } else {
            rect.position.x
        };
        Rect::new(x, rect.position.y, filled_w, rect.size.height)
    } else {
        let filled_h = (f64::from(rect.size.height) * f).floor() as i32;
        // Anchor vertical bars at the top edge when reversed.
        let y = if reverse {
            rect.position.y
        // Anchor vertical bars at the bottom edge by default.
        } else {
            rect.position.y + rect.size.height - filled_h
        };
        Rect::new(rect.position.x, y, rect.size.width, filled_h)
    }
}

/// Draws a radial gauge arc with optional track, rounded caps, and segmented gaps.
/// - `context`: Cairo drawing context.
/// - `rect`: bounding rectangle containing the gauge.
/// - `fraction`: fill ratio clamped to `0.0..=1.0`.
/// - `color`: RGB color used for the active value arc.
/// - `radial`: radial style configuration controlling angles, width, track, caps, and segments.
fn draw_radial(
    context: &Context,
    rect: Rect,
    fraction: f64,
    color: Color,
    radial: RadialStyle,
) -> Result<(), cairo::Error> {
    context.save()?;
    // Clip the gauge to its custom relative bounding box when configured.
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
    // Compute the positive angular sweep in the configured direction.
    let delta = if radial.clockwise {
        (radial.angle_end - radial.angle_start).rem_euclid(360)
    } else {
        (radial.angle_start - radial.angle_end).rem_euclid(360)
    };
    // Choice: treat distinct start and end angles with zero modulo delta as a full circle.
    let span = if delta == 0 && radial.angle_start != radial.angle_end {
        std::f64::consts::TAU
    } else {
        f64::from(delta).to_radians()
    };
    let center = rect.center();
    // Choice: cap stroke width at half the gauge width so the ring never inverts.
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
        // Sweep forward for clockwise gauges and backward for counter-clockwise gauges.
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
    // Compute the full track end angle along the gauge direction.
    let full_end = if radial.clockwise {
        start + span
    } else {
        start - span
    };
    // Draw the full background track arc when configured.
    if let Some(track) = radial.bar_background {
        set_color(context, track);
        stroke_arc(context, start, full_end)?;
        // Add a rounded cap at the track end when ellipse decoration is enabled.
        if radial.bar_decoration == RadialDecoration::Ellipse {
            draw_cap(context, full_end, track)?;
        }
    }
    // Match the signed sweep direction to the clockwise flag.
    let dir = if radial.clockwise { 1.0 } else { -1.0 };
    let value_span = span * fraction.clamp(0.0, 1.0);
    let value_end = start + dir * value_span;
    // Draw rounded caps at both ends of the active value arc when ellipse decoration is enabled.
    if radial.bar_decoration == RadialDecoration::Ellipse {
        draw_cap(context, start, color)?;
        draw_cap(context, value_end, color)?;
    }
    set_color(context, color);
    // Draw separated segments when both step count and gap angle are enabled.
    if radial.angle_sep > 0 && radial.angle_steps > 1 {
        let step = span / f64::from(radial.angle_steps);
        // Choice: cap each gap at 90% of a step so segments remain visible.
        let gap = f64::from(radial.angle_sep).to_radians().min(step * 0.9);
        let seg_count = (value_span / step).floor() as i32;
        for i in 0..seg_count {
            let a = start + dir * f64::from(i) * step;
            let b = start + dir * (f64::from(i + 1) * step - gap);
            stroke_arc(context, a, b)?;
        }
        let rem_start = start + dir * f64::from(seg_count) * step;
        // Choice: draw the trailing partial segment only when larger than `1e-4` radians.
        if (value_end - rem_start).abs() > 1e-4 {
            stroke_arc(context, rem_start, value_end)?;
        }
    // Draw a single continuous value arc when segmentation is disabled.
    } else {
        stroke_arc(context, start, value_end)?;
    }
    context.restore()
}

/// Draws clipped text aligned within the given rectangle.
/// - `context`: Cairo drawing context.
/// - `text`: string slice to render.
/// - `rect`: clipping and alignment bounding rectangle.
/// - `color`: RGB color used to paint the text.
/// - `size`: font size in Cairo user units.
/// - `alignment`: horizontal text alignment inside `rect`.
/// - `vertical`: vertical text alignment inside `rect`.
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
        // Align text flush with the left edge.
        TextAlign::Left => left,
        // Center text horizontally within the rectangle.
        TextAlign::Center => left + (width - extents.width()) / 2.0,
        // Align text flush with the right edge.
        TextAlign::Right => left + width - extents.width(),
    };
    let top = f64::from(rect.position.y);
    let height = f64::from(rect.size.height);
    let y = match vertical {
        // Align the top of the inked bounds with the top edge.
        VerticalAlign::Top => top - extents.y_bearing(),
        // Center the inked bounds vertically within the rectangle.
        VerticalAlign::Middle => top + (height - extents.height()) / 2.0 - extents.y_bearing(),
        // Align the bottom of the inked bounds with the bottom edge.
        VerticalAlign::Bottom => top + height - extents.height() - extents.y_bearing(),
    };
    context.move_to(x - extents.x_bearing(), y);
    set_color(context, color);
    context.show_text(text)?;
    context.restore()
}

/// Appends an axis-aligned rectangle path to the Cairo context.
/// - `context`: Cairo drawing context receiving the path.
/// - `rect`: rectangle position and size to add.
fn rectangle(context: &Context, rect: Rect) {
    context.rectangle(
        f64::from(rect.position.x),
        f64::from(rect.position.y),
        f64::from(rect.size.width),
        f64::from(rect.size.height),
    );
}

/// Sets the Cairo source color from an RGB byte triplet.
/// - `context`: Cairo drawing context to update.
/// - `[red, green, blue]`: RGB color channels in `0..=255`.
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
