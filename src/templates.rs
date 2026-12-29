use crate::i18n::Message;
use crate::metric::Metric;
use crate::theme::{
    BackdropFill, HistoryStyle, Presentation, Profile, RadialStyle, Rect, Shape, ShapeStyle,
    TextAlign, Theme, VerticalAlign,
};

pub struct Template {
    #[cfg(test)]
    pub id: &'static str,
    pub title: Message,
    pub description: Message,
    pub build: fn() -> Theme,
}

pub const ALL: &[Template] = &[
    Template {
        #[cfg(test)]
        id: "compact-35-portrait",
        title: Message::TemplateCompactTitle,
        description: Message::TemplateCompactDesc,
        build: compact_portrait,
    },
    Template {
        #[cfg(test)]
        id: "desk-35-landscape",
        title: Message::TemplateDeskTitle,
        description: Message::TemplateDeskDesc,
        build: desk_landscape,
    },
    Template {
        #[cfg(test)]
        id: "modern-monitor-35-landscape",
        title: Message::TemplateModernMonitorTitle,
        description: Message::TemplateModernMonitorDesc,
        build: modern_monitor_landscape,
    },
    Template {
        #[cfg(test)]
        id: "dashboard-5-landscape",
        title: Message::TemplateDashboardTitle,
        description: Message::TemplateDashboardDesc,
        build: dashboard_landscape,
    },
    Template {
        #[cfg(test)]
        id: "round-21",
        title: Message::TemplateRoundTitle,
        description: Message::TemplateRoundDesc,
        build: circular_dial,
    },
    Template {
        #[cfg(test)]
        id: "wide-92-landscape",
        title: Message::TemplateWideTitle,
        description: Message::TemplateWideDesc,
        build: wide_panoramic,
    },
];

/// Draws a filled rounded rectangle card onto the theme canvas.
/// - `theme`: theme to append the card shape to.
/// - `rect`: position and size of the card.
/// - `color`: RGB fill color as `[u8; 3]`.
/// - `alpha`: opacity of the fill (`0..=255`).
/// - `radius`: corner radius in pixels.
fn card(theme: &mut Theme, rect: Rect, color: [u8; 3], alpha: u8, radius: i32) {
    let el = theme.place_shape(
        Shape::Square,
        rect.center(),
        color,
        ShapeStyle {
            filled: true,
            line_width: 1,
            alpha,
            corner_radius: radius,
        },
    );
    // Assign the requested bounds because shape placement centers on default dimensions.
    if let Some(item) = theme.item_mut(el) {
        item.rect = rect;
    }
}

/// Places a metric element with explicit background and label visibility.
/// - `theme`: theme to append the metric element to.
/// - `metric`: metric kind to display.
/// - `presentation`: visual style such as value, bar, radial, or history.
/// - `rect`: position and size of the metric element.
/// - `color`: RGB foreground color as `[u8; 3]`.
/// - `show_bg`: whether to draw the element's built-in background.
/// - `show_label`: whether to display the metric's built-in label.
fn place_metric_box(
    theme: &mut Theme,
    metric: Metric,
    presentation: Presentation,
    rect: Rect,
    color: [u8; 3],
    show_bg: bool,
    show_label: bool,
) -> crate::theme::Element {
    let el = theme.place_metric_with_style(metric, presentation, rect, color);
    // Apply background and label visibility flags when the new element exists.
    if let Some(item) = theme.item_mut(el) {
        item.show_background = show_bg;
        item.show_metric_label = show_label;
    }
    el
}

/// Places a static text label with the given bounds and color.
/// - `theme`: theme to append the label element to.
/// - `text`: label text to display.
/// - `rect`: position and size of the label box.
/// - `color`: RGB text color as `[u8; 3]`.
fn place_text_box(
    theme: &mut Theme,
    text: &str,
    rect: Rect,
    color: [u8; 3],
) -> crate::theme::Element {
    let el = theme.place_label(text.into(), rect.center());
    let _ = theme.apply_color(el, color);
    // Override the default placed bounds with the caller's exact rectangle.
    if let Some(item) = theme.item_mut(el) {
        item.rect = rect;
    }
    el
}

/// Draws a filled rounded card with a thin 1-pixel border overlay.
/// - `theme`: theme to append the card and border shapes to.
/// - `rect`: position and size of the card.
/// - `fill`: RGB fill color as `[u8; 3]`.
/// - `alpha`: opacity of the fill (`0..=255`).
/// - `border`: RGB stroke color of the border as `[u8; 3]`.
/// - `border_alpha`: opacity of the border stroke (`0..=255`).
/// - `radius`: corner radius in pixels shared by fill and border.
fn bordered_card(
    theme: &mut Theme,
    rect: Rect,
    fill: [u8; 3],
    alpha: u8,
    border: [u8; 3],
    border_alpha: u8,
    radius: i32,
) {
    // Choice: layer a separate unfilled shape so fill and border can use independent alphas.
    card(theme, rect, fill, alpha, radius);
    let el = theme.place_shape(
        Shape::Square,
        rect.center(),
        border,
        ShapeStyle {
            filled: false,
            line_width: 1,
            alpha: border_alpha,
            corner_radius: radius,
        },
    );
    // Match the border shape bounds to the filled card rectangle.
    if let Some(item) = theme.item_mut(el) {
        item.rect = rect;
    }
}

/// Draws a straight accent line shape within the given rectangle.
/// - `theme`: theme to append the line shape to.
/// - `rect`: bounding box defining the line orientation and span.
/// - `color`: RGB stroke color as `[u8; 3]`.
/// - `alpha`: opacity of the line stroke (`0..=255`).
/// - `line_width`: stroke thickness in pixels.
fn accent_line(theme: &mut Theme, rect: Rect, color: [u8; 3], alpha: u8, line_width: i32) {
    let el = theme.place_shape(
        Shape::Line,
        rect.center(),
        color,
        ShapeStyle {
            filled: false,
            line_width,
            alpha,
            corner_radius: 0,
        },
    );
    // Override the default placed bounds so the line matches the caller's rectangle.
    if let Some(item) = theme.item_mut(el) {
        item.rect = rect;
    }
}

/// Places a vertically centered text label with custom font and alignment.
/// - `theme`: theme to append the label element to.
/// - `text`: label text to display.
/// - `rect`: position and size of the label box.
/// - `color`: RGB text color as `[u8; 3]`.
/// - `font`: relative font asset path to apply.
/// - `size`: font size in points or pixels.
/// - `align`: horizontal text alignment inside `rect`.
fn styled_label(
    theme: &mut Theme,
    text: &str,
    rect: Rect,
    color: [u8; 3],
    font: &str,
    size: i32,
    align: TextAlign,
) -> crate::theme::Element {
    let el = place_text_box(theme, text, rect, color);
    // Apply custom typography and alignment when the label item exists.
    if let Some(item) = theme.item_mut(el) {
        item.font = Some(font.to_owned());
        item.font_size = Some(size);
        item.alignment = Some(align);
        // Choice: vertically center labels so paired rows align cleanly.
        item.vertical_alignment = Some(VerticalAlign::Middle);
    }
    el
}

/// Places a transparent, label-less metric with custom font and alignment.
/// - `theme`: theme to append the metric element to.
/// - `metric`: metric kind to display.
/// - `presentation`: visual style for the metric.
/// - `rect`: position and size of the metric element.
/// - `color`: RGB foreground color as `[u8; 3]`.
/// - `font`: relative font asset path to apply.
/// - `size`: font size in points or pixels.
/// - `align`: horizontal text alignment inside `rect`.
#[allow(clippy::too_many_arguments)]
fn styled_metric(
    theme: &mut Theme,
    metric: Metric,
    presentation: Presentation,
    rect: Rect,
    color: [u8; 3],
    font: &str,
    size: i32,
    align: TextAlign,
) -> crate::theme::Element {
    // Choice: hide built-in background and label so cards control framing and labels explicitly.
    let el = place_metric_box(theme, metric, presentation, rect, color, false, false);
    // Apply custom typography and alignment when the metric item exists.
    if let Some(item) = theme.item_mut(el) {
        item.font = Some(font.to_owned());
        item.font_size = Some(size);
        item.alignment = Some(align);
        // Choice: vertically center metrics so values line up with adjacent labels.
        item.vertical_alignment = Some(VerticalAlign::Middle);
    }
    el
}

/// Places a flat progress bar metric with a custom track color and no outline.
/// - `theme`: theme to append the bar element to.
/// - `metric`: metric kind rendered as a bar.
/// - `rect`: position and size of the bar.
/// - `color`: RGB fill color for the active value as `[u8; 3]`.
/// - `track`: RGB background color for the unfilled track as `[u8; 3]`.
fn styled_bar(
    theme: &mut Theme,
    metric: Metric,
    rect: Rect,
    color: [u8; 3],
    track: [u8; 3],
) -> crate::theme::Element {
    let el = place_metric_box(theme, metric, Presentation::Bar, rect, color, false, false);
    // Apply flat bar styling when the bar item exists.
    if let Some(item) = theme.item_mut(el) {
        // Choice: remove the outline in favor of a solid track color for a cleaner flat look.
        item.options.bar_outline = false;
        item.options.bar_track_color = Some(track);
    }
    el
}

/// Builds the compact 3.5-inch portrait template with stacked metric cards.
fn compact_portrait() -> Theme {
    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("3.5", "portrait").unwrap());
    // Choice: use a diagonal dark gradient to give stacked translucent cards subtle depth.
    theme.set_backdrop_fill(BackdropFill::LinearGradient {
        start: [14, 22, 42],
        end: [28, 18, 48],
        angle: 135,
    });
    card(&mut theme, Rect::new(14, 14, 292, 68), [30, 44, 72], 190, 14);
    place_metric_box(&mut theme, Metric::Time, Presentation::Value, Rect::new(26, 22, 160, 50), [235, 245, 255], false, false);
    place_metric_box(&mut theme, Metric::Date, Presentation::Value, Rect::new(190, 30, 108, 34), [154, 184, 255], false, false);

    card(&mut theme, Rect::new(14, 96, 292, 110), [24, 38, 62], 190, 14);
    place_metric_box(&mut theme, Metric::Cpu, Presentation::Bar, Rect::new(26, 110, 268, 38), [96, 180, 255], false, true);
    place_metric_box(&mut theme, Metric::CpuTemperature, Presentation::Value, Rect::new(26, 156, 130, 38), [255, 168, 96], false, true);
    place_metric_box(&mut theme, Metric::CpuFrequency, Presentation::Value, Rect::new(164, 156, 130, 38), [150, 220, 255], false, true);

    card(&mut theme, Rect::new(14, 220, 292, 110), [24, 38, 62], 190, 14);
    place_metric_box(&mut theme, Metric::Gpu, Presentation::Bar, Rect::new(26, 234, 268, 38), [119, 227, 189], false, true);
    place_metric_box(&mut theme, Metric::GpuTemperature, Presentation::Value, Rect::new(26, 280, 130, 38), [255, 168, 96], false, true);
    place_metric_box(&mut theme, Metric::GpuMemoryUsed, Presentation::Value, Rect::new(164, 280, 130, 38), [119, 227, 189], false, true);

    card(&mut theme, Rect::new(14, 344, 292, 120), [24, 38, 62], 190, 14);
    place_metric_box(&mut theme, Metric::Ram, Presentation::Bar, Rect::new(26, 358, 268, 38), [182, 148, 255], false, true);
    place_metric_box(&mut theme, Metric::DiskPercent, Presentation::Bar, Rect::new(26, 410, 268, 38), [255, 202, 123], false, true);
    theme
}

/// Builds the 3.5-inch landscape desk template with dual CPU/GPU radial gauges.
fn desk_landscape() -> Theme {
    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("3.5", "landscape").unwrap());
    // Choice: use a radial vignette backdrop to spotlight the paired gauge cards.
    theme.set_backdrop_fill(BackdropFill::RadialGradient {
        inner: [24, 38, 64],
        outer: [10, 14, 24],
    });
    card(&mut theme, Rect::new(14, 14, 218, 178), [26, 38, 60], 200, 16);
    card(&mut theme, Rect::new(248, 14, 218, 178), [26, 38, 60], 200, 16);
    let cpu = place_metric_box(&mut theme, Metric::Cpu, Presentation::Radial, Rect::new(48, 28, 150, 132), [56, 217, 245], false, false);
    // Configure a 270-degree open arc gauge when the CPU radial element exists.
    if let Some(item) = theme.item_mut(cpu) {
        // Choice: sweep clockwise from 135° to 45° to leave a bottom gap like a classic dial.
        item.options.radial = Some(RadialStyle {
            width: Some(12),
            angle_start: 135,
            angle_end: 45,
            angle_sep: 0,
            angle_steps: 10,
            clockwise: true,
            bar_background: Some([44, 58, 82]),
            show_text: true,
            font_color: Some([235, 245, 255]),
            ..RadialStyle::default()
        });
    }
    place_text_box(&mut theme, "CPU", Rect::new(82, 160, 82, 22), [154, 184, 255]);
    let gpu = place_metric_box(&mut theme, Metric::Gpu, Presentation::Radial, Rect::new(282, 28, 150, 132), [119, 227, 189], false, false);
    // Mirror the CPU radial arc style onto the GPU gauge when it exists.
    if let Some(item) = theme.item_mut(gpu) {
        item.options.radial = Some(RadialStyle {
            width: Some(12),
            angle_start: 135,
            angle_end: 45,
            angle_sep: 0,
            angle_steps: 10,
            clockwise: true,
            bar_background: Some([44, 58, 82]),
            show_text: true,
            font_color: Some([235, 245, 255]),
            ..RadialStyle::default()
        });
    }
    place_text_box(&mut theme, "GPU", Rect::new(316, 160, 82, 22), [119, 227, 189]);

    card(&mut theme, Rect::new(14, 206, 452, 100), [26, 38, 60], 200, 14);
    place_metric_box(&mut theme, Metric::Ram, Presentation::Bar, Rect::new(28, 218, 206, 34), [182, 148, 255], false, true);
    place_metric_box(&mut theme, Metric::DiskPercent, Presentation::Bar, Rect::new(248, 218, 206, 34), [255, 202, 123], false, true);
    place_metric_box(&mut theme, Metric::EthernetDownload, Presentation::Value, Rect::new(28, 260, 206, 34), [56, 217, 245], false, true);
    place_metric_box(&mut theme, Metric::Time, Presentation::Value, Rect::new(248, 260, 206, 34), [235, 245, 255], false, false);
    theme
}

/// Builds the 3.5-inch landscape modern monitor template with header, CPU/GPU, and bottom cards.
fn modern_monitor_landscape() -> Theme {
    const FONT_MONO_BOLD: &str = "jetbrains-mono/JetBrainsMono-Bold.ttf";
    const FONT_MONO_REG: &str = "jetbrains-mono/JetBrainsMono-Regular.ttf";
    const FONT_SANS_BOLD: &str = "roboto/Roboto-Bold.ttf";

    const CARD_FILL: [u8; 3] = [19, 27, 44];
    const CARD_BORDER: [u8; 3] = [82, 112, 160];
    const INSET_FILL: [u8; 3] = [11, 17, 29];
    const TRACK: [u8; 3] = [33, 46, 70];

    const TEXT_PRIMARY: [u8; 3] = [236, 244, 255];
    const TEXT_MUTED: [u8; 3] = [138, 158, 188];
    const CYAN: [u8; 3] = [56, 208, 255];
    const EMERALD: [u8; 3] = [52, 211, 153];
    const AMBER: [u8; 3] = [251, 168, 76];
    const VIOLET: [u8; 3] = [167, 139, 250];
    const GOLD: [u8; 3] = [251, 191, 36];
    const SKY: [u8; 3] = [56, 189, 248];
    const TEAL: [u8; 3] = [74, 222, 198];

    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("3.5", "landscape").unwrap());
    theme.set_backdrop_fill(BackdropFill::LinearGradient {
        start: [9, 13, 24],
        end: [17, 24, 42],
        angle: 135,
    });

    let radial_style = RadialStyle {
        width: Some(8),
        angle_start: 135,
        angle_end: 45,
        angle_sep: 0,
        angle_steps: 10,
        clockwise: true,
        bar_background: Some(TRACK),
        show_text: true,
        font_color: Some(TEXT_PRIMARY),
        ..RadialStyle::default()
    };

    // Band 1 — Header bar
    bordered_card(&mut theme, Rect::new(8, 8, 464, 36), CARD_FILL, 238, CARD_BORDER, 68, 8);
    accent_line(&mut theme, Rect::new(15, 15, 4, 22), CYAN, 255, 3);
    accent_line(&mut theme, Rect::new(103, 14, 4, 24), CARD_BORDER, 80, 1);
    accent_line(&mut theme, Rect::new(287, 14, 4, 24), CARD_BORDER, 80, 1);

    styled_label(&mut theme, "MONITOR", Rect::new(23, 14, 78, 24), TEXT_PRIMARY, FONT_SANS_BOLD, 12, TextAlign::Left);
    styled_label(&mut theme, "UP", Rect::new(110, 16, 24, 20), TEXT_MUTED, FONT_MONO_BOLD, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::Uptime, Presentation::Value, Rect::new(134, 14, 150, 24), [186, 204, 230], FONT_MONO_REG, 10, TextAlign::Left);
    let date = styled_metric(&mut theme, Metric::Date, Presentation::Value, Rect::new(294, 14, 84, 24), [160, 186, 224], FONT_MONO_REG, 11, TextAlign::Center);
    // Override the date display format when the element exists.
    if let Some(item) = theme.item_mut(date) {
        item.options.format = Some("dd/MM/yyyy".to_owned());
    }
    let time = styled_metric(&mut theme, Metric::Time, Presentation::Value, Rect::new(382, 12, 84, 28), CYAN, FONT_MONO_BOLD, 14, TextAlign::Right);
    // Use a 24-hour clock format with seconds when the element exists.
    if let Some(item) = theme.item_mut(time) {
        item.options.format = Some("HH:mm:ss".to_owned());
    }

    // Band 2A — CPU Card
    bordered_card(&mut theme, Rect::new(8, 52, 228, 158), CARD_FILL, 238, CARD_BORDER, 68, 10);
    accent_line(&mut theme, Rect::new(18, 53, 44, 4), CYAN, 255, 2);
    bordered_card(&mut theme, Rect::new(16, 168, 212, 34), INSET_FILL, 230, CYAN, 42, 6);

    styled_label(&mut theme, "CPU", Rect::new(18, 58, 42, 18), CYAN, FONT_SANS_BOLD, 12, TextAlign::Left);
    styled_metric(&mut theme, Metric::CpuFrequency, Presentation::Value, Rect::new(136, 57, 92, 20), [168, 224, 255], FONT_MONO_BOLD, 11, TextAlign::Right);
    let cpu_radial = styled_metric(&mut theme, Metric::Cpu, Presentation::Radial, Rect::new(16, 79, 86, 86), CYAN, FONT_MONO_BOLD, 16, TextAlign::Center);
    // Apply the shared compact radial dial style when the CPU gauge exists.
    if let Some(item) = theme.item_mut(cpu_radial) {
        item.options.radial = Some(radial_style);
    }
    styled_label(&mut theme, "TEMP", Rect::new(108, 80, 38, 20), TEXT_MUTED, FONT_MONO_REG, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::CpuTemperature, Presentation::Value, Rect::new(150, 80, 78, 20), AMBER, FONT_MONO_BOLD, 12, TextAlign::Right);
    styled_bar(&mut theme, Metric::CpuTemperature, Rect::new(104, 100, 132, 20), AMBER, TRACK);
    styled_label(&mut theme, "FAN", Rect::new(108, 124, 38, 20), TEXT_MUTED, FONT_MONO_REG, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::CpuFan, Presentation::Value, Rect::new(150, 124, 78, 20), [220, 232, 248], FONT_MONO_BOLD, 12, TextAlign::Right);
    styled_bar(&mut theme, Metric::CpuFan, Rect::new(104, 144, 132, 20), [120, 198, 240], TRACK);
    let cpu_hist = styled_metric(&mut theme, Metric::Cpu, Presentation::History, Rect::new(18, 170, 208, 30), CYAN, FONT_MONO_REG, 8, TextAlign::Left);
    // Configure the CPU sparkline with a fixed scale when the element exists.
    if let Some(item) = theme.item_mut(cpu_hist) {
        // Choice: keep autoscale off for percentage metrics so height reflects true utilization.
        item.options.history = Some(HistoryStyle {
            length: 40,
            autoscale: false,
            axis_color: None,
            axis_font_size: 8,
            line_width: 2,
        });
    }

    // Band 2B — GPU Card
    bordered_card(&mut theme, Rect::new(244, 52, 228, 158), CARD_FILL, 238, CARD_BORDER, 68, 10);
    accent_line(&mut theme, Rect::new(254, 53, 44, 4), EMERALD, 255, 2);
    bordered_card(&mut theme, Rect::new(252, 168, 212, 34), INSET_FILL, 230, EMERALD, 42, 6);

    styled_label(&mut theme, "GPU", Rect::new(254, 58, 42, 18), EMERALD, FONT_SANS_BOLD, 12, TextAlign::Left);
    styled_metric(&mut theme, Metric::GpuFps, Presentation::Value, Rect::new(372, 57, 92, 20), [145, 240, 205], FONT_MONO_BOLD, 11, TextAlign::Right);
    let gpu_radial = styled_metric(&mut theme, Metric::Gpu, Presentation::Radial, Rect::new(252, 79, 86, 86), EMERALD, FONT_MONO_BOLD, 16, TextAlign::Center);
    // Apply the shared compact radial dial style when the GPU gauge exists.
    if let Some(item) = theme.item_mut(gpu_radial) {
        item.options.radial = Some(radial_style);
    }
    styled_label(&mut theme, "TEMP", Rect::new(344, 80, 38, 20), TEXT_MUTED, FONT_MONO_REG, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::GpuTemperature, Presentation::Value, Rect::new(386, 80, 78, 20), AMBER, FONT_MONO_BOLD, 12, TextAlign::Right);
    styled_label(&mut theme, "FAN", Rect::new(344, 101, 38, 20), TEXT_MUTED, FONT_MONO_REG, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::GpuFan, Presentation::Value, Rect::new(386, 101, 78, 20), [220, 232, 248], FONT_MONO_BOLD, 12, TextAlign::Right);
    styled_label(&mut theme, "VRAM", Rect::new(344, 122, 38, 20), TEXT_MUTED, FONT_MONO_REG, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::GpuMemoryUsed, Presentation::Value, Rect::new(386, 122, 78, 20), TEAL, FONT_MONO_BOLD, 11, TextAlign::Right);
    styled_bar(&mut theme, Metric::GpuMemoryPercent, Rect::new(340, 144, 132, 20), TEAL, TRACK);
    let gpu_hist = styled_metric(&mut theme, Metric::Gpu, Presentation::History, Rect::new(254, 170, 208, 30), EMERALD, FONT_MONO_REG, 8, TextAlign::Left);
    // Configure the GPU sparkline with a fixed scale when the element exists.
    if let Some(item) = theme.item_mut(gpu_hist) {
        // Choice: keep autoscale off so GPU load compares directly to the CPU sparkline.
        item.options.history = Some(HistoryStyle {
            length: 40,
            autoscale: false,
            axis_color: None,
            axis_font_size: 8,
            line_width: 2,
        });
    }

    // Band 3A — Memory Card
    bordered_card(&mut theme, Rect::new(8, 218, 156, 94), CARD_FILL, 238, CARD_BORDER, 68, 10);
    accent_line(&mut theme, Rect::new(18, 219, 36, 4), VIOLET, 255, 2);

    styled_label(&mut theme, "RAM", Rect::new(16, 224, 34, 20), VIOLET, FONT_SANS_BOLD, 11, TextAlign::Left);
    styled_metric(&mut theme, Metric::RamUsed, Presentation::Value, Rect::new(54, 224, 102, 20), TEXT_PRIMARY, FONT_MONO_BOLD, 11, TextAlign::Right);
    styled_bar(&mut theme, Metric::Ram, Rect::new(12, 245, 88, 20), VIOLET, TRACK);
    styled_metric(&mut theme, Metric::Ram, Presentation::Value, Rect::new(100, 245, 56, 20), [196, 176, 255], FONT_MONO_BOLD, 11, TextAlign::Right);
    styled_label(&mut theme, "SWAP", Rect::new(16, 267, 42, 20), TEXT_MUTED, FONT_MONO_REG, 9, TextAlign::Left);
    styled_bar(&mut theme, Metric::SwapPercent, Rect::new(12, 287, 152, 20), [129, 140, 248], TRACK);

    // Band 3B — Storage Card
    bordered_card(&mut theme, Rect::new(172, 218, 140, 94), CARD_FILL, 238, CARD_BORDER, 68, 10);
    accent_line(&mut theme, Rect::new(182, 219, 36, 4), GOLD, 255, 2);

    styled_label(&mut theme, "DISK", Rect::new(180, 224, 42, 20), GOLD, FONT_SANS_BOLD, 11, TextAlign::Left);
    styled_metric(&mut theme, Metric::DiskPercent, Presentation::Value, Rect::new(248, 224, 56, 20), [253, 214, 108], FONT_MONO_BOLD, 11, TextAlign::Right);
    styled_bar(&mut theme, Metric::DiskPercent, Rect::new(176, 245, 136, 20), GOLD, TRACK);
    styled_label(&mut theme, "USED", Rect::new(180, 267, 36, 20), TEXT_MUTED, FONT_MONO_REG, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::DiskUsed, Presentation::Value, Rect::new(220, 267, 84, 20), [220, 232, 248], FONT_MONO_BOLD, 10, TextAlign::Right);
    styled_label(&mut theme, "FREE", Rect::new(180, 287, 36, 20), TEXT_MUTED, FONT_MONO_REG, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::DiskFree, Presentation::Value, Rect::new(220, 287, 84, 20), [168, 218, 200], FONT_MONO_BOLD, 10, TextAlign::Right);

    // Band 3C — Network Card
    bordered_card(&mut theme, Rect::new(320, 218, 152, 94), CARD_FILL, 238, CARD_BORDER, 68, 10);
    accent_line(&mut theme, Rect::new(330, 219, 36, 4), SKY, 255, 2);
    bordered_card(&mut theme, Rect::new(326, 286, 140, 22), INSET_FILL, 230, SKY, 42, 5);

    styled_label(&mut theme, "ETH", Rect::new(328, 224, 42, 20), SKY, FONT_SANS_BOLD, 11, TextAlign::Left);
    styled_metric(&mut theme, Metric::Ping, Presentation::Value, Rect::new(404, 224, 60, 20), [45, 212, 191], FONT_MONO_BOLD, 10, TextAlign::Right);
    styled_label(&mut theme, "DL", Rect::new(328, 245, 28, 20), SKY, FONT_MONO_BOLD, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::EthernetDownload, Presentation::Value, Rect::new(360, 245, 104, 20), TEXT_PRIMARY, FONT_MONO_BOLD, 11, TextAlign::Right);
    styled_label(&mut theme, "UL", Rect::new(328, 266, 28, 20), [244, 114, 182], FONT_MONO_BOLD, 9, TextAlign::Left);
    styled_metric(&mut theme, Metric::EthernetUpload, Presentation::Value, Rect::new(360, 266, 104, 20), TEXT_PRIMARY, FONT_MONO_BOLD, 11, TextAlign::Right);
    let net_hist = styled_metric(&mut theme, Metric::EthernetDownload, Presentation::History, Rect::new(328, 287, 136, 20), SKY, FONT_MONO_REG, 8, TextAlign::Left);
    // Configure the download sparkline with autoscaling when the element exists.
    if let Some(item) = theme.item_mut(net_hist) {
        // Choice: enable autoscale because network throughput has no fixed upper bound.
        item.options.history = Some(HistoryStyle {
            length: 30,
            autoscale: true,
            axis_color: None,
            axis_font_size: 8,
            line_width: 2,
        });
    }

    theme
}

/// Builds the 5-inch landscape dashboard template with history charts and summary footer.
fn dashboard_landscape() -> Theme {
    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("5", "landscape").unwrap());
    theme.set_backdrop_fill(BackdropFill::LinearGradient {
        start: [10, 16, 30],
        end: [20, 30, 52],
        angle: 90,
    });
    card(&mut theme, Rect::new(16, 16, 768, 64), [24, 36, 58], 205, 14);
    place_text_box(&mut theme, "SYSTEM MONITOR", Rect::new(32, 30, 260, 36), [235, 245, 255]);
    place_metric_box(&mut theme, Metric::Time, Presentation::Value, Rect::new(560, 26, 206, 44), [56, 217, 245], false, false);

    card(&mut theme, Rect::new(16, 96, 376, 174), [22, 34, 54], 200, 14);
    place_metric_box(&mut theme, Metric::Cpu, Presentation::Value, Rect::new(32, 108, 170, 44), [96, 180, 255], false, true);
    place_metric_box(&mut theme, Metric::CpuTemperature, Presentation::Value, Rect::new(212, 108, 164, 44), [255, 168, 96], false, true);
    let cpu_hist = place_metric_box(&mut theme, Metric::Cpu, Presentation::History, Rect::new(32, 162, 344, 92), [96, 180, 255], false, false);
    // Configure the CPU history graph with labeled axes when the element exists.
    if let Some(item) = theme.item_mut(cpu_hist) {
        // Choice: disable autoscale and show 50 samples for a readable 0–100% chart.
        item.options.history = Some(HistoryStyle {
            length: 50,
            autoscale: false,
            axis_color: Some([80, 105, 140]),
            axis_font_size: 10,
            line_width: 2,
        });
    }

    card(&mut theme, Rect::new(408, 96, 376, 174), [22, 34, 54], 200, 14);
    place_metric_box(&mut theme, Metric::Gpu, Presentation::Value, Rect::new(424, 108, 170, 44), [119, 227, 189], false, true);
    place_metric_box(&mut theme, Metric::GpuTemperature, Presentation::Value, Rect::new(604, 108, 164, 44), [255, 168, 96], false, true);
    let gpu_hist = place_metric_box(&mut theme, Metric::Gpu, Presentation::History, Rect::new(424, 162, 344, 92), [119, 227, 189], false, false);
    // Mirror the CPU history graph configuration onto the GPU chart when it exists.
    if let Some(item) = theme.item_mut(gpu_hist) {
        item.options.history = Some(HistoryStyle {
            length: 50,
            autoscale: false,
            axis_color: Some([80, 105, 140]),
            axis_font_size: 10,
            line_width: 2,
        });
    }

    card(&mut theme, Rect::new(16, 286, 768, 178), [22, 34, 54], 200, 14);
    place_metric_box(&mut theme, Metric::Ram, Presentation::Bar, Rect::new(32, 304, 344, 38), [182, 148, 255], false, true);
    place_metric_box(&mut theme, Metric::DiskPercent, Presentation::Bar, Rect::new(424, 304, 344, 38), [255, 202, 123], false, true);
    place_metric_box(&mut theme, Metric::GpuMemoryUsed, Presentation::Value, Rect::new(32, 358, 220, 38), [119, 227, 189], false, true);
    place_metric_box(&mut theme, Metric::EthernetDownload, Presentation::Value, Rect::new(280, 358, 220, 38), [56, 217, 245], false, true);
    place_metric_box(&mut theme, Metric::EthernetUpload, Presentation::Value, Rect::new(528, 358, 240, 38), [255, 157, 179], false, true);
    place_metric_box(&mut theme, Metric::Uptime, Presentation::Value, Rect::new(32, 410, 344, 38), [178, 193, 214], false, true);
    place_metric_box(&mut theme, Metric::Date, Presentation::Value, Rect::new(424, 410, 344, 38), [178, 193, 214], false, true);
    theme
}

/// Builds the 2.1-inch round display template centered on a CPU radial dial.
fn circular_dial() -> Theme {
    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("2.1", "portrait").unwrap());
    // Choice: use a radial gradient backdrop centered behind the circular dial.
    theme.set_backdrop_fill(BackdropFill::RadialGradient {
        inner: [24, 40, 68],
        outer: [8, 12, 22],
    });
    let cpu = place_metric_box(&mut theme, Metric::Cpu, Presentation::Radial, Rect::new(130, 120, 220, 220), [56, 217, 245], false, false);
    // Configure a wide centered arc gauge when the CPU radial element exists.
    if let Some(item) = theme.item_mut(cpu) {
        // Choice: use a 16-pixel stroke and open bottom arc to fit the round bezel.
        item.options.radial = Some(RadialStyle {
            width: Some(16),
            angle_start: 135,
            angle_end: 45,
            angle_sep: 0,
            angle_steps: 10,
            clockwise: true,
            bar_background: Some([36, 52, 78]),
            show_text: true,
            font_color: Some([235, 245, 255]),
            ..RadialStyle::default()
        });
    }
    place_metric_box(&mut theme, Metric::Time, Presentation::Value, Rect::new(170, 56, 140, 44), [235, 245, 255], false, false);
    place_metric_box(&mut theme, Metric::CpuTemperature, Presentation::Value, Rect::new(112, 352, 124, 44), [255, 168, 96], false, true);
    place_metric_box(&mut theme, Metric::GpuTemperature, Presentation::Value, Rect::new(244, 352, 124, 44), [119, 227, 189], false, true);
    theme
}

/// Builds the 9.2-inch panoramic landscape template arranged in four equal cards.
fn wide_panoramic() -> Theme {
    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("9.2", "landscape").unwrap());
    // Choice: use a horizontal gradient to tie all four wide-screen columns together.
    theme.set_backdrop_fill(BackdropFill::LinearGradient {
        start: [10, 16, 28],
        end: [24, 18, 42],
        angle: 0,
    });
    let ys = 24;
    let h = 414;
    // Choice: place four 450 px cards with 24 px outer margins and gutters across the 1920 px canvas.
    for x in [24, 498, 972, 1446] {
        card(&mut theme, Rect::new(x, ys, 450, h), [24, 36, 58], 195, 20);
    }
    // Card 1: Clock & Date
    place_metric_box(&mut theme, Metric::Time, Presentation::Value, Rect::new(56, 90, 386, 110), [235, 245, 255], false, false);
    place_metric_box(&mut theme, Metric::Date, Presentation::Value, Rect::new(56, 230, 386, 60), [154, 184, 255], false, false);
    place_metric_box(&mut theme, Metric::Uptime, Presentation::Value, Rect::new(56, 320, 386, 60), [178, 193, 214], false, true);

    // Card 2: CPU
    place_metric_box(&mut theme, Metric::Cpu, Presentation::Radial, Rect::new(534, 54, 190, 190), [56, 217, 245], false, false);
    place_metric_box(&mut theme, Metric::CpuTemperature, Presentation::Value, Rect::new(738, 86, 180, 56), [255, 168, 96], false, true);
    place_metric_box(&mut theme, Metric::CpuFrequency, Presentation::Value, Rect::new(738, 156, 180, 56), [150, 220, 255], false, true);
    place_metric_box(&mut theme, Metric::Cpu, Presentation::History, Rect::new(534, 266, 380, 138), [56, 217, 245], false, false);

    // Card 3: GPU
    place_metric_box(&mut theme, Metric::Gpu, Presentation::Radial, Rect::new(1008, 54, 190, 190), [119, 227, 189], false, false);
    place_metric_box(&mut theme, Metric::GpuTemperature, Presentation::Value, Rect::new(1212, 86, 180, 56), [255, 168, 96], false, true);
    place_metric_box(&mut theme, Metric::GpuMemoryUsed, Presentation::Value, Rect::new(1212, 156, 180, 56), [119, 227, 189], false, true);
    place_metric_box(&mut theme, Metric::Gpu, Presentation::History, Rect::new(1008, 266, 380, 138), [119, 227, 189], false, false);

    // Card 4: RAM, Disk, Net
    place_metric_box(&mut theme, Metric::Ram, Presentation::Bar, Rect::new(1480, 68, 382, 58), [182, 148, 255], false, true);
    place_metric_box(&mut theme, Metric::DiskPercent, Presentation::Bar, Rect::new(1480, 150, 382, 58), [255, 202, 123], false, true);
    place_metric_box(&mut theme, Metric::EthernetDownload, Presentation::Value, Rect::new(1480, 240, 382, 62), [56, 217, 245], false, true);
    place_metric_box(&mut theme, Metric::EthernetUpload, Presentation::Value, Rect::new(1480, 326, 382, 62), [255, 157, 179], false, true);
    theme
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_templates_pass_export_checks_with_zero_issues() {
        for template in ALL {
            let theme = (template.build)();
            let issues: Vec<_> = crate::export::issues(&theme).map(|i| i.message).collect();
            assert!(
                issues.is_empty(),
                "template {} has issues: {issues:?}",
                template.id
            );
            let dir = tempfile::tempdir().unwrap();
            crate::export::export(&theme, dir.path(), Some(template.id)).unwrap();
        }
    }

    #[test]
    fn modern_monitor_landscape_covers_all_subsystems_and_roundtrips() {
        use crate::theme::Content;

        let theme = modern_monitor_landscape();
        assert_eq!(theme.profile.size().width, 480);
        assert_eq!(theme.profile.size().height, 320);
        assert_eq!(theme.profile.diagonal(), "3.5");
        assert_eq!(theme.profile.orientation(), "landscape");

        let issues: Vec<_> = crate::export::issues(&theme).map(|i| i.message).collect();
        assert!(issues.is_empty(), "unexpected issues: {issues:?}");

        for item in &theme.items {
            match &item.content {
                Content::Metric(..) => {
                    assert!(
                        item.rect.size.width >= 56 && item.rect.size.height >= 20,
                        "metric {} too small: {:?}",
                        item.name(),
                        item.rect.size
                    );
                }
                Content::Label(text) => {
                    assert!(
                        item.rect.size.width >= 24 && item.rect.size.height >= 14,
                        "label {text} too small: {:?}",
                        item.rect.size
                    );
                }
                _ => {}
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let exported =
            crate::export::export(&theme, dir.path(), Some("modern-monitor-35-landscape")).unwrap();
        let yaml = std::fs::read_to_string(exported.join("theme.yaml")).unwrap();
        assert!(yaml.contains("  PING:\n    INTERVAL: 1\n    TEXT:"));
        let swap = yaml
            .split_once("    SWAP:\n")
            .unwrap()
            .1
            .split_once("    VIRTUAL:\n")
            .unwrap()
            .0;
        assert!(!swap.contains("PERCENT_TEXT"));
        let restored = crate::export::restore_editable_project(&yaml, &exported).unwrap();
        assert_eq!(restored.theme.items.len(), theme.items.len());
        assert_eq!(restored.theme.profile.size(), theme.profile.size());
    }
}
