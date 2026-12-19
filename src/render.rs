use cairo::{Context, FontSlant, FontWeight};
use gtk::gdk::prelude::*;

use crate::theme::{
    Color, Content, Element, Guides, Item, Metric, Point, Presentation, RADIAL_END, RADIAL_START,
    Rect, Size, TextAlign, Theme, radial_text_rect, radial_width,
};

pub const MONITOR_FONT: &str = "roboto-mono/RobotoMono-Regular.ttf";
pub const METRIC_LABEL: Color = [178, 193, 214];
pub const METER_TRACK: Color = [47, 62, 84];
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
        Rect::new(bounds.right() - 1, bounds.bottom() - 1, size, size)
    }
}

pub fn draw_editor(
    context: &Context,
    theme: &Theme,
    viewport: Viewport,
    selected: &[Element],
    guides: Guides,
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
    draw_backdrop(context, theme)?;
    draw_items(context, theme)?;
    context.restore()?;

    context.set_line_width(1.0 / viewport.scale);
    screen_outline(context, visible, circular);
    set_color(context, [66, 83, 112]);
    context.stroke()?;

    if let Some((first, second)) = theme.overlap() {
        set_color(context, [255, 139, 143]);
        rectangle(context, first.rect);
        rectangle(context, second.rect);
        context.stroke()?;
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

    set_color(context, GUIDE_COLOR);
    context.set_dash(&[4.0 / viewport.scale, 3.0 / viewport.scale], 0.0);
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

pub fn draw_backdrop(context: &Context, theme: &Theme) -> Result<(), cairo::Error> {
    set_color(context, [16, 23, 35]);
    context.paint()?;
    if let Some(background) = &theme.background {
        context.save()?;
        rectangle(context, background.rect);
        context.clip();
        context.translate(
            f64::from(background.rect.position.x),
            f64::from(background.rect.position.y),
        );
        context.scale(
            f64::from(background.rect.size.width) / f64::from(background.image.width()),
            f64::from(background.rect.size.height) / f64::from(background.image.height()),
        );
        context.set_source_pixbuf(&background.image, 0.0, 0.0);
        context.paint()?;
        context.restore()?;
    }
    for item in &theme.items {
        if let Some(style) = &item.imported {
            if let Some(color) = style.background {
                let region = match item.content {
                    Content::Label(_) => item.rect,
                    Content::Metric(_, presentation) => item.metric_value_rect(presentation),
                };
                rectangle(context, region);
                set_color(context, color);
                context.fill()?;
            }
            continue;
        }
        if let Content::Metric(_, presentation) = item.content {
            rectangle(context, item.rect);
            set_color(context, [22, 33, 50]);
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
            if presentation == Presentation::Bar {
                rectangle(context, item.metric_value_rect(presentation));
                set_color(context, METER_TRACK);
                context.fill()?;
            }
        }
    }
    Ok(())
}

fn font_size(text: &str, rect: Rect, max: i32) -> i32 {
    let glyphs = text.chars().count().max(1) as f64;
    let width_limit = (f64::from(rect.size.width - 6) / (glyphs * 0.68)).floor() as i32;
    max.min(rect.size.height - 4).min(width_limit).max(1)
}

pub fn item_font_size(item: &Item, text: &str, rect: Rect, fallback: i32) -> i32 {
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

fn draw_items(context: &Context, theme: &Theme) -> Result<(), cairo::Error> {
    use Presentation::{Bar, History, Radial, Value};
    context.select_font_face("monospace", FontSlant::Normal, FontWeight::Normal);
    for item in &theme.items {
        match &item.content {
            Content::Label(text) => {
                draw_text(
                    context,
                    text,
                    item.rect,
                    item.color,
                    item_font_size(item, text, item.rect, 28),
                    item.alignment(),
                )?;
            }
            Content::Metric(metric, presentation) => {
                let label = metric.label();
                let rect = item.metric_label_rect();
                if item.imported.is_none() {
                    draw_text(
                        context,
                        label,
                        rect,
                        METRIC_LABEL,
                        font_size(label, rect, 14),
                        TextAlign::Center,
                    )?;
                }
                let value = item.metric_value_rect(*presentation);
                match presentation {
                    Value => draw_text(
                        context,
                        metric.simulated_text(),
                        value,
                        item.color,
                        item_font_size(item, metric.fitting_text(), value, 30),
                        item.alignment(),
                    )?,
                    Bar => {
                        let mut filled = value;
                        filled.size.width = (f64::from(value.size.width)
                            * item.simulated_fill(*metric, *presentation))
                        .floor() as i32;
                        rectangle(context, filled);
                        set_color(context, item.color);
                        context.fill()?;
                    }
                    History => draw_history(context, item, *metric, value)?,
                    Radial => {
                        draw_radial(
                            context,
                            value,
                            item.simulated_fill(*metric, *presentation),
                            item.color,
                        )?;
                        let text_rect = radial_text_rect(value);
                        draw_text(
                            context,
                            metric.simulated_text(),
                            text_rect,
                            item.color,
                            item_font_size(item, metric.fitting_text(), text_rect, 23),
                            TextAlign::Center,
                        )?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn draw_history(
    context: &Context,
    item: &Item,
    metric: Metric,
    rect: Rect,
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
    let value = item.simulated_fill(metric, Presentation::History);
    set_color(context, item.color);
    context.set_line_width(f64::from(style.line_width));
    context.new_sub_path();
    let samples = style.length.clamp(2, 80);
    for step in 0..samples {
        let phase = f64::from(step) / f64::from(samples - 1);
        let drift = (phase * 41.0).sin() * 0.09 + (phase * 15.0).sin() * 0.15;
        let fraction = (value + drift * (1.0 - phase)).clamp(0.0, 1.0);
        context.line_to(x + phase * width, y + (1.0 - fraction) * height);
    }
    context.stroke()?;
    context.restore()
}

fn draw_radial(
    context: &Context,
    rect: Rect,
    fraction: f64,
    color: Color,
) -> Result<(), cairo::Error> {
    let start = f64::from(RADIAL_START).to_radians();
    let span = f64::from((RADIAL_END - RADIAL_START).rem_euclid(360)).to_radians();
    let center = rect.center();
    let width = f64::from(radial_width(rect));
    let radius = (f64::from(rect.size.width) - width) / 2.0;
    let (x, y) = (f64::from(center.x), f64::from(center.y));
    context.set_line_width(width);
    set_color(context, METER_TRACK);
    context.new_sub_path();
    context.arc(x, y, radius, start, start + span);
    context.stroke()?;
    set_color(context, color);
    context.arc(x, y, radius, start, start + span * fraction);
    context.stroke()
}

fn draw_text(
    context: &Context,
    text: &str,
    rect: Rect,
    color: Color,
    size: i32,
    alignment: TextAlign,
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
    let y = f64::from(rect.position.y) + f64::from(rect.size.height) / 2.0;
    context.move_to(
        x - extents.x_bearing(),
        y - extents.height() / 2.0 - extents.y_bearing(),
    );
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
}
