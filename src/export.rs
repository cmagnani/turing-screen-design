use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use cairo::{Context, Format, ImageSurface};
use gtk::gio;
use gtk::prelude::*;

use crate::i18n::tr;
use crate::render::{METER_TRACK, METRIC_LABEL, MONITOR_FONT, draw_backdrop, item_font_size};
use crate::theme::{
    Color, Content, Item, Metric, Presentation, RADIAL_END, RADIAL_START, Rect, TextAlign, Theme,
    radial_text_rect, radial_width,
};

const BACKGROUND: &str = "background.png";

pub fn export(theme: &Theme, destination: &Path) -> io::Result<PathBuf> {
    if theme.is_empty() {
        return Err(io::Error::other(tr!(EmptyExport)));
    }
    let mut slots = HashSet::new();
    for item in &theme.items {
        if let Content::Metric(metric, presentation) = item.content
            && !slots.insert((metric.path(), metric.key(presentation)))
        {
            return Err(io::Error::other(tr!(
                DuplicateExportMetric,
                item = item.name()
            )));
        }
    }
    if let Some((first, second)) = theme.overlap() {
        return Err(io::Error::other(tr!(
            OverlappingItems,
            first = first.name(),
            second = second.name()
        )));
    }

    let staging = tempfile::Builder::new()
        .prefix(".turing-design-")
        .tempdir_in(destination)?;
    let screen = theme.profile.size();
    let surface = ImageSurface::create(Format::Rgb24, screen.width, screen.height)
        .map_err(io::Error::other)?;
    let context = Context::new(&surface).map_err(io::Error::other)?;
    draw_backdrop(&context, theme).map_err(io::Error::other)?;
    surface
        .write_to_png(&mut File::create(staging.path().join(BACKGROUND))?)
        .map_err(io::Error::other)?;
    fs::write(staging.path().join("theme.yaml"), yaml(theme))?;

    let basename = staging
        .path()
        .file_name()
        .expect("temporary directory name");
    let theme_dir = destination.join(basename.to_string_lossy().trim_start_matches('.'));
    gio::File::for_path(staging.path())
        .move_(
            &gio::File::for_path(&theme_dir),
            gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE,
            gio::Cancellable::NONE,
            None,
        )
        .map_err(io::Error::other)?;
    Ok(theme_dir)
}

fn yaml(theme: &Theme) -> String {
    let profile = theme.profile;
    let size = profile.size();
    let mut yaml = format!(
        "display:\n  DISPLAY_SIZE: '{}\"'\n  DISPLAY_ORIENTATION: {}\nstatic_images:\n  BACKGROUND:\n    PATH: {BACKGROUND}\n    X: 0\n    Y: 0\n    WIDTH: {}\n    HEIGHT: {}\n",
        profile.diagonal(),
        profile.orientation(),
        size.width,
        size.height
    );
    if theme.items.is_empty() {
        return yaml;
    }

    let mut has_text = false;
    for (index, item) in theme.items.iter().enumerate() {
        let (text, rect, color, max_font) = match &item.content {
            Content::Label(text) => (
                text.as_str(),
                item.rect,
                item.color,
                item.preferred_font(28),
            ),
            Content::Metric(..) if item.imported.is_some() => continue,
            Content::Metric(metric, _) => {
                (metric.label(), item.metric_label_rect(), METRIC_LABEL, 14)
            }
        };
        if !has_text {
            yaml.push_str("static_text:\n");
            has_text = true;
        }
        let quoted = text.replace('\'', "''");
        writeln!(yaml, "  LABEL_{index}:\n    TEXT: '{quoted}'").expect("writing to String");
        geometry(&mut yaml, "    ", rect);
        text_options(
            &mut yaml,
            "    ",
            item_font_size(item, text, rect, max_font),
            color,
            item.alignment(),
        );
    }
    if theme
        .items
        .iter()
        .any(|item| matches!(item.content, Content::Metric(..)))
    {
        yaml.push_str("STATS:\n");
        for group in Metric::GROUPS {
            write_group(&mut yaml, theme, group);
        }
    }
    yaml
}

#[derive(Default)]
struct Channel<'a> {
    children: BTreeMap<&'static str, Channel<'a>>,
    meters: Vec<(Metric, &'a Item, Presentation)>,
    interval: Option<i32>,
}

impl Channel<'_> {
    fn write(&self, yaml: &mut String, depth: usize) {
        let indent = "  ".repeat(depth + 1);
        if let Some(interval) = self.interval {
            writeln!(yaml, "{indent}INTERVAL: {interval}").expect("writing to String");
        }
        for (&key, channel) in &self.children {
            writeln!(yaml, "{indent}{key}:").expect("writing to String");
            channel.write(yaml, depth + 1);
        }
        for &(metric, item, presentation) in &self.meters {
            if depth == 2 {
                metric_yaml(yaml, metric, item, presentation);
            } else {
                let mut block = String::new();
                metric_yaml(&mut block, metric, item, presentation);
                let extra_indent = "  ".repeat(depth - 2);
                for line in block.lines() {
                    writeln!(yaml, "{extra_indent}{line}").expect("writing to String");
                }
            }
        }
    }
}

fn write_group(yaml: &mut String, theme: &Theme, group: &str) {
    let mut root = Channel::default();
    for item in &theme.items {
        let Content::Metric(metric, presentation) = item.content else {
            continue;
        };
        if metric.group() != group {
            continue;
        }
        if group != "CPU" {
            root.interval = root.interval.or(item.interval());
        }
        let mut channel = &mut root;
        for &key in &metric.path()[1..] {
            channel = channel.children.entry(key).or_default();
        }
        if group == "CPU" {
            channel.interval = channel.interval.or(item.interval()).or(Some(1));
        }
        channel.meters.push((metric, item, presentation));
    }
    if root.children.is_empty() {
        return;
    }
    if group != "CPU" {
        root.interval = root.interval.or(Some(1));
    }
    writeln!(yaml, "  {group}:").expect("writing to String");
    root.write(yaml, 1);
}

fn metric_yaml(yaml: &mut String, metric: Metric, item: &Item, presentation: Presentation) {
    let key = metric.key(presentation);
    let rect = item.metric_value_rect(presentation);
    writeln!(yaml, "      {key}:\n        SHOW: true").expect("writing to String");
    match presentation {
        Presentation::Value => {
            geometry(yaml, "        ", rect);
            yaml.push_str("        SHOW_UNIT: true\n");
            let format = match metric {
                Metric::Date => Some(item.format().unwrap_or("medium")),
                Metric::Time => Some(item.format().unwrap_or("HH:mm:ss")),
                _ => None,
            };
            if let Some(format) = format {
                let quoted = format.replace('\'', "''");
                writeln!(yaml, "        FORMAT: '{quoted}'").expect("writing to String");
            }
            text_options(
                yaml,
                "        ",
                item_font_size(item, metric.fitting_text(), rect, 30),
                item.color,
                item.alignment(),
            );
        }
        Presentation::Bar => {
            geometry(yaml, "        ", rect);
            meter_options(yaml, item.range(metric), item.color);
            yaml.push_str("        BAR_OUTLINE: false\n");
            writeln!(yaml, "        BACKGROUND_IMAGE: {BACKGROUND}").expect("writing to String");
        }
        Presentation::History => {
            geometry(yaml, "        ", rect);
            let (min, max) = item.range(metric);
            let options = item.history_style();
            let [r, g, b] = item.color;
            let [ar, ag, ab] = options.axis_color.unwrap_or(item.color);
            writeln!(yaml,
                "        MIN_VALUE: {min}\n        MAX_VALUE: {max}\n        HISTORY_SIZE: {}\n        AUTOSCALE: {}\n        LINE_COLOR: \"{r}, {g}, {b}\"\n        LINE_WIDTH: {}\n        AXIS: {}\n        AXIS_COLOR: \"{ar}, {ag}, {ab}\"\n        AXIS_FONT_SIZE: {}\n        BACKGROUND_IMAGE: {BACKGROUND}",
                options.length, options.autoscale, options.line_width, options.axis_color.is_some(), options.axis_font_size,
            ).expect("writing to String");
        }

        Presentation::Radial => {
            let center = rect.center();
            let radius = rect.size.width / 2;
            let width = radial_width(rect);
            let font = item_font_size(item, metric.fitting_text(), radial_text_rect(rect), 23);
            let [r, g, b] = METER_TRACK;
            writeln!(
                yaml,
                "        X: {}\n        Y: {}\n        RADIUS: {radius}\n        WIDTH: {width}",
                center.x, center.y
            )
            .expect("writing to String");
            meter_options(yaml, item.range(metric), item.color);
            writeln!(yaml,
                "        ANGLE_START: {RADIAL_START}\n        ANGLE_END: {RADIAL_END}\n        ANGLE_SEP: 0\n        CLOCKWISE: true\n        DRAW_BAR_BACKGROUND: true\n        BAR_BACKGROUND_COLOR: \"{r}, {g}, {b}\"\n        SHOW_TEXT: true\n        SHOW_UNIT: true"
            ).expect("writing to String");
            let [r, g, b] = item.color;
            writeln!(yaml,
                "        FONT: {MONITOR_FONT}\n        FONT_SIZE: {font}\n        FONT_COLOR: \"{r}, {g}, {b}\"\n        BACKGROUND_IMAGE: {BACKGROUND}"
            ).expect("writing to String");
        }
    }
}

fn meter_options(yaml: &mut String, (min, max): (f64, f64), [r, g, b]: Color) {
    writeln!(
        yaml,
        "        MIN_VALUE: {min}\n        MAX_VALUE: {max}\n        BAR_COLOR: \"{r}, {g}, {b}\"",
    )
    .expect("writing to String");
}

fn geometry(yaml: &mut String, indent: &str, rect: Rect) {
    writeln!(
        yaml,
        "{indent}X: {}\n{indent}Y: {}\n{indent}WIDTH: {}\n{indent}HEIGHT: {}",
        rect.position.x, rect.position.y, rect.size.width, rect.size.height
    )
    .expect("writing to String");
}

fn text_options(
    yaml: &mut String,
    indent: &str,
    size: i32,
    [r, g, b]: Color,
    alignment: TextAlign,
) {
    let name = alignment.name();
    let anchor = alignment.anchor();
    writeln!(
        yaml,
        "{indent}FONT: {MONITOR_FONT}\n{indent}FONT_SIZE: {size}\n{indent}FONT_COLOR: \"{r}, {g}, {b}\"\n{indent}BACKGROUND_IMAGE: {BACKGROUND}\n{indent}ALIGN: {name}\n{indent}ANCHOR: {anchor}"
    ).expect("writing to String");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;

    use gtk::gdk_pixbuf::{Colorspace, Pixbuf};

    use crate::project::Project;
    use crate::theme::{Background, Point, Profile, Size};

    #[test]
    fn every_upstream_profile_exports_and_reopens_at_the_expected_resolution() {
        let directory = tempfile::tempdir().unwrap();
        let expected = [
            ("0.96", 80, 160),
            ("2.1", 480, 480),
            ("2.8", 480, 480),
            ("3.5", 320, 480),
            ("4.6", 320, 960),
            ("5", 480, 800),
            ("5.2", 720, 1280),
            ("8", 800, 1280),
            ("8.8", 480, 1920),
            ("9.2", 480, 1920),
            ("12.3", 720, 1920),
        ];
        assert_eq!(Profile::all().count(), expected.len() * 2);
        for (diagonal, w, h) in expected {
            for (orientation, width, height) in [("portrait", w, h), ("landscape", h, w)] {
                let profile = Profile::from_display(diagonal, orientation).unwrap();
                let screen = Size::new(width, height);
                assert_eq!(profile.size(), screen, "{diagonal} {orientation}");
                let mut theme = Theme::default();
                theme.change_profile(profile);
                let image = Pixbuf::new(Colorspace::Rgb, true, 8, width, height).unwrap();
                image.fill(0x435268ff);
                theme.background = Some(Background::new(image, Rect::new(0, 0, width, height)));
                theme.place_label(
                    "Atelier".into(),
                    Point {
                        x: width / 2,
                        y: height / 2,
                    },
                );
                let exported = export(&theme, directory.path()).unwrap();
                let yaml = fs::read_to_string(exported.join("theme.yaml")).unwrap();
                assert!(yaml.contains(&format!("DISPLAY_SIZE: '{diagonal}\"'")));
                assert!(yaml.contains(&format!("DISPLAY_ORIENTATION: {orientation}")));
                let png = File::open(exported.join(BACKGROUND)).unwrap();
                let reader = png::Decoder::new(BufReader::new(png)).read_info().unwrap();
                assert_eq!(
                    (reader.info().width, reader.info().height),
                    (width as u32, height as u32)
                );
                let mut project = Project::imported(theme);
                let path = project.save(directory.path()).unwrap().unwrap().path;
                let restored = Project::open(&path).unwrap();
                assert_eq!(restored.theme.profile, profile);
                let background = restored.theme.background.unwrap();
                assert_eq!(background.rect, Rect::new(0, 0, width, height));
                assert_eq!(
                    (background.image.width(), background.image.height()),
                    (width, height)
                );
            }
        }
    }

    #[test]
    fn exports_cpu_frequency_and_radial_temperature_under_one_cpu_group() {
        let mut theme = Theme::default();
        let frequency = theme.place_metric(Metric::CpuFrequency, Point { x: 80, y: 80 });
        assert!(
            theme
                .apply_presentation(frequency, Presentation::Radial)
                .is_err()
        );
        theme
            .apply_presentation(frequency, Presentation::Bar)
            .unwrap();
        let temperature = theme.place_metric(Metric::CpuTemperature, Point { x: 240, y: 190 });
        theme
            .apply_presentation(temperature, Presentation::Radial)
            .unwrap();
        let gpu = theme.place_metric(Metric::GpuTemperature, Point { x: 180, y: 350 });
        theme.apply_presentation(gpu, Presentation::Radial).unwrap();

        let yaml = yaml(&theme);
        assert_eq!(yaml.matches("  CPU:\n").count(), 1);
        assert_eq!(yaml.matches("      RADIAL:\n").count(), 2);
        let cpu = yaml
            .split_once("  CPU:\n")
            .unwrap()
            .1
            .split_once("  GPU:\n")
            .unwrap()
            .0;
        assert!(cpu.contains("    FREQUENCY:\n      INTERVAL: 1\n      GRAPH:"));
        assert!(cpu.contains("        MAX_VALUE: 6\n"));
        let radial = cpu.split_once("    TEMPERATURE:\n").unwrap().1;
        assert!(radial.contains("      INTERVAL: 1\n      RADIAL:"));
        assert!(radial.contains("        MAX_VALUE: 110\n"));
        assert!(radial.contains("        DRAW_BAR_BACKGROUND: true\n"));
    }

    #[test]
    fn export_reports_duplicate_native_metric_slots_and_accepts_a_different_style() {
        let directory = tempfile::tempdir().unwrap();
        let mut theme = Theme::default();
        let original = theme.place_metric(Metric::Cpu, Point { x: 80, y: 80 });
        let duplicate = theme.duplicate_selection(&[original]).unwrap()[0];
        theme.move_group(&theme.element_rects(&[duplicate]), Point { x: 150, y: 0 });
        let error = export(&theme, directory.path()).unwrap_err();
        assert_eq!(
            error.to_string(),
            tr!(DuplicateExportMetric, item = theme.items[0].name())
        );
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);

        theme
            .apply_presentation(duplicate, Presentation::Bar)
            .unwrap();
        let exported = export(&theme, directory.path()).unwrap();
        let yaml = fs::read_to_string(exported.join("theme.yaml")).unwrap();
        assert_eq!(yaml.matches("      TEXT:\n").count(), 1);
        assert_eq!(yaml.matches("      GRAPH:\n").count(), 1);
    }

    #[test]
    fn one_metric_keeps_both_renderings_in_a_single_yaml_section() {
        let mut theme = Theme::default();
        theme.change_profile(Profile::from_display("5", "landscape").unwrap());
        let bar = theme.place_metric(Metric::Gpu, Point { x: 120, y: 70 });
        theme.apply_presentation(bar, Presentation::Bar).unwrap();
        let value = theme.place_metric(Metric::Gpu, Point { x: 380, y: 70 });
        assert!(theme.apply_presentation(value, Presentation::Bar).is_err());
        theme.place_metric(Metric::Ram, Point { x: 620, y: 70 });
        theme.place_label("L'écran: Ω".into(), Point { x: 250, y: 220 });

        let yaml = yaml(&theme);
        assert!(yaml.contains("DISPLAY_SIZE: '5\"'\n  DISPLAY_ORIENTATION: landscape"));
        assert_eq!(yaml.matches("    PERCENTAGE:\n").count(), 1);
        assert!(yaml.contains("    PERCENTAGE:\n      GRAPH:\n        SHOW: true"));
        assert!(yaml.contains("      TEXT:\n        SHOW: true"));
        assert!(yaml.contains("    VIRTUAL:\n      PERCENT_TEXT:\n        SHOW: true"));
        assert!(yaml.contains("    TEXT: 'L''écran: Ω'"));
    }
}
