use crate::i18n::Message;
use crate::metric::Metric;
use crate::theme::{
    BackdropFill, HistoryStyle, Presentation, Profile, RadialStyle, Rect, Shape, ShapeStyle, Theme,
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
    if let Some(item) = theme.item_mut(el) {
        item.rect = rect;
    }
}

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
    if let Some(item) = theme.item_mut(el) {
        item.show_background = show_bg;
        item.show_metric_label = show_label;
    }
    el
}

fn place_text_box(
    theme: &mut Theme,
    text: &str,
    rect: Rect,
    color: [u8; 3],
) -> crate::theme::Element {
    let el = theme.place_label(text.into(), rect.center());
    let _ = theme.apply_color(el, color);
    if let Some(item) = theme.item_mut(el) {
        item.rect = rect;
    }
    el
}

fn compact_portrait() -> Theme {
    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("3.5", "portrait").unwrap());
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

fn desk_landscape() -> Theme {
    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("3.5", "landscape").unwrap());
    theme.set_backdrop_fill(BackdropFill::RadialGradient {
        inner: [24, 38, 64],
        outer: [10, 14, 24],
    });
    card(&mut theme, Rect::new(14, 14, 218, 178), [26, 38, 60], 200, 16);
    card(&mut theme, Rect::new(248, 14, 218, 178), [26, 38, 60], 200, 16);
    let cpu = place_metric_box(&mut theme, Metric::Cpu, Presentation::Radial, Rect::new(48, 28, 150, 132), [56, 217, 245], false, false);
    if let Some(item) = theme.item_mut(cpu) {
        item.options.radial = Some(RadialStyle {
            width: Some(12),
            angle_start: 135,
            angle_end: 45,
            angle_sep: 0,
            clockwise: true,
            bar_background: Some([44, 58, 82]),
            show_text: true,
            font_color: Some([235, 245, 255]),
        });
    }
    place_text_box(&mut theme, "CPU", Rect::new(82, 160, 82, 22), [154, 184, 255]);
    let gpu = place_metric_box(&mut theme, Metric::Gpu, Presentation::Radial, Rect::new(282, 28, 150, 132), [119, 227, 189], false, false);
    if let Some(item) = theme.item_mut(gpu) {
        item.options.radial = Some(RadialStyle {
            width: Some(12),
            angle_start: 135,
            angle_end: 45,
            angle_sep: 0,
            clockwise: true,
            bar_background: Some([44, 58, 82]),
            show_text: true,
            font_color: Some([235, 245, 255]),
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
    if let Some(item) = theme.item_mut(cpu_hist) {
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

fn circular_dial() -> Theme {
    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("2.1", "portrait").unwrap());
    theme.set_backdrop_fill(BackdropFill::RadialGradient {
        inner: [24, 40, 68],
        outer: [8, 12, 22],
    });
    let cpu = place_metric_box(&mut theme, Metric::Cpu, Presentation::Radial, Rect::new(130, 120, 220, 220), [56, 217, 245], false, false);
    if let Some(item) = theme.item_mut(cpu) {
        item.options.radial = Some(RadialStyle {
            width: Some(16),
            angle_start: 135,
            angle_end: 45,
            angle_sep: 0,
            clockwise: true,
            bar_background: Some([36, 52, 78]),
            show_text: true,
            font_color: Some([235, 245, 255]),
        });
    }
    place_metric_box(&mut theme, Metric::Time, Presentation::Value, Rect::new(170, 56, 140, 44), [235, 245, 255], false, false);
    place_metric_box(&mut theme, Metric::CpuTemperature, Presentation::Value, Rect::new(112, 352, 124, 44), [255, 168, 96], false, true);
    place_metric_box(&mut theme, Metric::GpuTemperature, Presentation::Value, Rect::new(244, 352, 124, 44), [119, 227, 189], false, true);
    theme
}

fn wide_panoramic() -> Theme {
    let mut theme = Theme::default();
    theme.change_profile(Profile::from_display("9.2", "landscape").unwrap());
    theme.set_backdrop_fill(BackdropFill::LinearGradient {
        start: [10, 16, 28],
        end: [24, 18, 42],
        angle: 0,
    });
    let ys = 24;
    let h = 414;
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
}
