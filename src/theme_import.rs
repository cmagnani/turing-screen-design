use std::fs::File;
use std::io::Read;
use std::path::Path;

use cairo::{Context, Format, ImageSurface};
use gtk::gdk::prelude::*;
use gtk::gdk_pixbuf::Pixbuf;
use yaml_rust2::{Yaml, YamlLoader};

use crate::i18n::tr;
use crate::theme::{
    Background, Color, Content, DEFAULT_FOREGROUND, HistoryStyle, ImportedStyle, Item, Metric,
    Presentation, Profile, RadialStyle, Rect, Size, TextAlign, Theme, VerticalAlign,
    valid_font_path,
};

pub struct ImportedTheme {
    pub theme: Theme,
    pub name: Option<String>,
    pub skipped: usize,
}

pub fn is_theme(path: &Path) -> bool {
    path.is_dir()
        || path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"))
}

pub fn load(path: &Path) -> Result<ImportedTheme, String> {
    let path = if path.is_dir() {
        path.join("theme.yaml")
    } else {
        path.to_owned()
    };
    if !path.is_file() {
        return Err(tr!(MissingThemeYaml).into());
    }
    let mut source = String::new();
    const MAX_YAML_BYTES: u64 = 2 * 1024 * 1024;
    File::open(&path)
        .and_then(|file| file.take(MAX_YAML_BYTES + 1).read_to_string(&mut source))
        .map_err(|error| tr!(ReadYamlError, error = error))?;
    if source.len() as u64 > MAX_YAML_BYTES {
        return Err(tr!(ThemeYamlTooLarge).into());
    }
    let assets = path.parent().unwrap_or_else(|| Path::new("."));
    if let Some(project) = crate::export::restore_editable_project(&source, assets) {
        return Ok(ImportedTheme {
            name: project.name(),
            theme: project.theme,
            skipped: 0,
        });
    }
    let documents =
        YamlLoader::load_from_str(&source).map_err(|error| tr!(InvalidYaml, error = error))?;
    let [root] = documents.as_slice() else {
        return Err(tr!(SingleThemeYaml).into());
    };
    convert(root, assets)
}

fn convert(root: &Yaml, assets: &Path) -> Result<ImportedTheme, String> {
    let display = &root["display"];
    if display.as_hash().is_none()
        && !["static_images", "static_text", "STATS"]
            .into_iter()
            .any(|key| root[key].as_hash().is_some())
    {
        return Err(tr!(NotTuringTheme).into());
    }
    let diagonal = match &display["DISPLAY_SIZE"] {
        Yaml::BadValue | Yaml::Null => String::from("3.5"),
        Yaml::String(size) | Yaml::Real(size) => size.clone(),
        Yaml::Integer(size) => size.to_string(),
        _ => return Err(tr!(InvalidThemeScreen).into()),
    };
    let orientation = display["DISPLAY_ORIENTATION"]
        .as_str()
        .unwrap_or("portrait");
    let profile = Profile::from_display(&diagonal, orientation).ok_or_else(|| {
        tr!(
            UnavailableProfile,
            diagonal = diagonal,
            orientation = orientation
        )
    })?;
    let screen = profile.size();
    let mut skipped = 0;
    let background = import_background(&root["static_images"], assets, screen, &mut skipped)?;
    let mut items = Vec::new();
    if let Some(labels) = root["static_text"].as_hash() {
        for entry in labels.values() {
            if let Some(item) = import_label(entry, screen) {
                items.push(item);
            } else {
                skipped += 1;
            }
        }
    }

    let stats = &root["STATS"];
    let mut remaining = enabled_count(stats);
    for metric in Metric::ALL {
        let path = metric.path();
        let sensor = path.iter().fold(stats, |node, key| &node[*key]);
        let timing = if metric.group() == "CPU" {
            sensor
        } else {
            &stats[metric.group()]
        };
        let interval = positive(timing, "INTERVAL");
        for style in Presentation::ALL {
            if !metric.supports(style) {
                continue;
            }
            let entry = &sensor[metric.key(style)];
            if enabled(entry)
                && let Some(item) = import_measure(entry, screen, metric, style, interval)
            {
                items.push(item);
                remaining -= 1;
            }
        }
    }
    let legacy_gpu_memory = &stats["GPU"]["MEMORY"]["TEXT"];
    if enabled(legacy_gpu_memory)
        && !items.iter().any(|item| {
            matches!(
                item.content,
                Content::Metric(Metric::GpuMemoryUsed, Presentation::Value)
            )
        })
        && let Some(item) = import_measure(
            legacy_gpu_memory,
            screen,
            Metric::GpuMemoryUsed,
            Presentation::Value,
            positive(&stats["GPU"], "INTERVAL"),
        )
    {
        items.push(item);
        remaining -= 1;
    }
    skipped += remaining;
    if background.is_none() && items.is_empty() && skipped > 0 {
        return Err(tr!(NothingImported).into());
    }
    let theme = Theme::from_project(profile, background, items)?;
    Ok(ImportedTheme {
        theme,
        name: None,
        skipped,
    })
}

fn import_background(
    images: &Yaml,
    directory: &Path,
    screen: Size,
    skipped: &mut usize,
) -> Result<Option<Background>, String> {
    let Some(images) = images.as_hash().filter(|images| !images.is_empty()) else {
        return Ok(None);
    };
    let root = directory
        .canonicalize()
        .map_err(|error| error.to_string())?;
    let surface = ImageSurface::create(Format::ARgb32, screen.width, screen.height)
        .map_err(|error| error.to_string())?;
    let context = Context::new(&surface).map_err(|error| error.to_string())?;
    let mut painted = false;
    for entry in images.values() {
        let Some((image, rect)) = read_asset(entry, &root, screen) else {
            *skipped += 1;
            continue;
        };
        context.save().map_err(|error| error.to_string())?;
        context.translate(f64::from(rect.position.x), f64::from(rect.position.y));
        context.scale(
            f64::from(rect.size.width) / f64::from(image.width()),
            f64::from(rect.size.height) / f64::from(image.height()),
        );
        context.set_source_pixbuf(&image, 0.0, 0.0);
        context.paint().map_err(|error| error.to_string())?;
        context.restore().map_err(|error| error.to_string())?;
        painted = true;
    }
    if !painted {
        return Ok(None);
    }
    let image = gtk::gdk::pixbuf_get_from_surface(&surface, 0, 0, screen.width, screen.height)
        .ok_or(tr!(ComposeImagesFailed))?;
    Ok(Some(Background::new(
        image,
        Rect::new(0, 0, screen.width, screen.height),
    )))
}

fn read_asset(entry: &Yaml, root: &Path, screen: Size) -> Option<(Pixbuf, Rect)> {
    let file = root.join(entry["PATH"].as_str()?).canonicalize().ok()?;
    if !file.starts_with(root) || !file.is_file() {
        return None;
    }
    let (_, native_width, native_height) = Pixbuf::file_info(&file)?;
    let width = positive(entry, "WIDTH").unwrap_or(native_width);
    let height = positive(entry, "HEIGHT").unwrap_or(native_height);
    let rect = Rect::new(
        integer(entry, "X", 0),
        integer(entry, "Y", 0),
        width,
        height,
    );
    clip(rect, screen)?;
    let image = Pixbuf::from_file_at_scale(
        &file,
        width.min(screen.width),
        height.min(screen.height),
        false,
    )
    .ok()?;
    Some((image, rect))
}

fn import_label(entry: &Yaml, screen: Size) -> Option<Item> {
    let text = entry["TEXT"]
        .as_str()?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let text: String = text
        .chars()
        .filter(|&ch| !ch.is_control() && !matches!(ch, '\u{fffe}' | '\u{ffff}'))
        .take(80)
        .collect();
    if text.trim().is_empty() {
        return None;
    }
    let font = font_size(entry);
    let rect = text_rect(entry, screen, text.chars().count(), font)?;
    Some(Item::from_layer(
        Content::Label(text),
        rect,
        color(&entry["FONT_COLOR"]).unwrap_or(DEFAULT_FOREGROUND),
        Some(ImportedStyle {
            font_size: Some(font),
            range: None,
            background: background_color(entry),
            alignment: alignment(entry),
            vertical_alignment: vertical_alignment(entry),
            font: font_path(entry, "FONT"),
            ..ImportedStyle::default()
        }),
    ))
}

fn import_measure(
    entry: &Yaml,
    screen: Size,
    metric: Metric,
    presentation: Presentation,
    interval: Option<i32>,
) -> Option<Item> {
    let font = font_size(entry);
    let rect = match presentation {
        Presentation::Value => {
            text_rect(entry, screen, metric.fitting_text().chars().count(), font)?
        }
        Presentation::Bar | Presentation::History => clip(
            Rect::new(
                integer(entry, "X", 0),
                integer(entry, "Y", 0),
                positive(entry, "WIDTH")?,
                positive(entry, "HEIGHT")?,
            ),
            screen,
        )?,
        Presentation::Radial => {
            let radius = positive(entry, "RADIUS")?;
            if radius < 2 || radius > screen.width.min(screen.height) / 2 {
                return None;
            }
            let cx = integer(entry, "X", 0);
            let cy = integer(entry, "Y", 0);
            let rect = Rect::new(
                cx.saturating_sub(radius),
                cy.saturating_sub(radius),
                2 * radius,
                2 * radius,
            );
            if clip(rect, screen)? == rect {
                rect
            } else {
                let max_r = cx.min(screen.width - cx).min(cy).min(screen.height - cy);
                if max_r < 2 {
                    return None;
                }
                Rect::new(cx - max_r, cy - max_r, 2 * max_r, 2 * max_r)
            }
        }
    };
    let min = number(&entry["MIN_VALUE"]).unwrap_or(0.0);
    let max = number(&entry["MAX_VALUE"]).unwrap_or_else(|| f64::from(metric.scale_max()));
    let range = (max > min && (max - min).is_finite()).then_some((min, max));
    let ink = match presentation {
        Presentation::Value => "FONT_COLOR",
        Presentation::History => "LINE_COLOR",
        _ => "BAR_COLOR",
    };
    let color = color(&entry[ink]).unwrap_or(DEFAULT_FOREGROUND);
    let history = (presentation == Presentation::History).then(|| HistoryStyle {
        length: integer(entry, "HISTORY_SIZE", 50).clamp(2, 10_000),
        autoscale: boolean(entry, "AUTOSCALE").unwrap_or(false),
        axis_color: boolean(entry, "AXIS")
            .unwrap_or(false)
            .then(|| self::color(&entry["AXIS_COLOR"]).unwrap_or(color)),
        axis_font_size: integer(entry, "AXIS_FONT_SIZE", 10).clamp(1, 128),
        line_width: integer(entry, "LINE_WIDTH", 2).clamp(1, 128),
    });
    let show_unit = matches!(presentation, Presentation::Value | Presentation::Radial)
        .then(|| boolean(entry, "SHOW_UNIT"))
        .flatten();
    let font_name = font_path(entry, "FONT");
    let axis_font = (presentation == Presentation::History)
        .then(|| font_path(entry, "AXIS_FONT"))
        .flatten();
    let radial = (presentation == Presentation::Radial).then(|| RadialStyle {
        width: positive(entry, "WIDTH").map(|w| w.clamp(1, (rect.size.width / 2).max(1))),
        angle_start: integer(entry, "ANGLE_START", 0),
        angle_end: integer(entry, "ANGLE_END", 360),
        angle_sep: integer(entry, "ANGLE_SEP", 0).clamp(0, 359),
        clockwise: boolean(entry, "CLOCKWISE").unwrap_or(true),
        bar_background: boolean(entry, "DRAW_BAR_BACKGROUND")
            .unwrap_or(false)
            .then(|| self::color(&entry["BAR_BACKGROUND_COLOR"]).unwrap_or([0, 0, 0])),
        show_text: boolean(entry, "SHOW_TEXT").unwrap_or(false),
        font_color: self::color(&entry["FONT_COLOR"]),
    });
    let format = entry["FORMAT"]
        .as_str()
        .filter(|value| crate::theme::valid_date_format(value))
        .map(str::to_owned);
    Some(Item::from_layer(
        Content::Metric(metric, presentation),
        rect,
        color,
        Some(ImportedStyle {
            font_size: Some(font),
            range,
            background: background_color(entry),
            history,
            interval,
            format,
            alignment: alignment(entry),
            vertical_alignment: vertical_alignment(entry),
            show_unit,
            font: font_name,
            axis_font,
            radial,
        }),
    ))
}

fn alignment(entry: &Yaml) -> TextAlign {
    let alignment = entry["ALIGN"].as_str().unwrap_or_else(|| {
        match entry["ANCHOR"]
            .as_str()
            .and_then(|anchor| anchor.chars().next())
        {
            Some('m') => "center",
            Some('r') => "right",
            _ => "left",
        }
    });
    TextAlign::from_name(alignment)
}

fn vertical_alignment(entry: &Yaml) -> VerticalAlign {
    entry["ANCHOR"]
        .as_str()
        .map_or(VerticalAlign::Middle, VerticalAlign::from_anchor)
}

fn text_rect(entry: &Yaml, screen: Size, characters: usize, font: i32) -> Option<Rect> {
    let width = positive(entry, "WIDTH");
    let height = positive(entry, "HEIGHT");
    let measured = (font * characters as i32 * 2 / 3 + 6).max(1);
    let mut w = width.unwrap_or(measured);
    let mut h = height.unwrap_or_else(|| (font * 6 / 5).max(font + 2));
    let mut x = integer(entry, "X", 0);
    let mut y = integer(entry, "Y", 0);
    if width.is_none() {
        let mut anchor = entry["ANCHOR"].as_str().unwrap_or("lt").chars();
        let horizontal = anchor.next();
        let vertical = anchor.next();
        if horizontal == Some('m') && x > 0 && x < screen.width {
            w = w.min(2 * x.min(screen.width - x)).max(1);
        }
        if height.is_none() && vertical == Some('m') && y > 0 && y < screen.height {
            h = h.min(2 * y.min(screen.height - y)).max(1);
        }
        let dx = match horizontal {
            Some('m') => w / 2,
            Some('r') => w,
            _ => 0,
        };
        let dy = match vertical {
            Some('m') => h / 2,
            Some('b' | 's') => h,
            _ => 0,
        };
        x = x.saturating_sub(dx);
        y = y.saturating_sub(dy);
    }
    clip(Rect::new(x, y, w, h), screen)
}

fn clip(rect: Rect, screen: Size) -> Option<Rect> {
    let x = rect.position.x.max(0);
    let y = rect.position.y.max(0);
    let right = rect
        .position
        .x
        .saturating_add(rect.size.width)
        .min(screen.width);
    let bottom = rect
        .position
        .y
        .saturating_add(rect.size.height)
        .min(screen.height);
    (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
}

fn integer(entry: &Yaml, key: &str, fallback: i32) -> i32 {
    entry[key]
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .unwrap_or(fallback)
}

fn positive(entry: &Yaml, key: &str) -> Option<i32> {
    let number = integer(entry, key, 0);
    (number > 0).then_some(number)
}

fn number(value: &Yaml) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_i64().map(|n| n as f64))
        .filter(|n| n.is_finite())
}

fn font_size(entry: &Yaml) -> i32 {
    integer(entry, "FONT_SIZE", 10).clamp(1, 128)
}

fn font_path(entry: &Yaml, key: &str) -> Option<String> {
    entry[key]
        .as_str()
        .filter(|value| valid_font_path(value))
        .map(str::to_owned)
}

fn boolean(entry: &Yaml, key: &str) -> Option<bool> {
    entry[key].as_bool().or_else(|| {
        let value = entry[key].as_str()?;
        if value.eq_ignore_ascii_case("true") {
            Some(true)
        } else if value.eq_ignore_ascii_case("false") {
            Some(false)
        } else {
            None
        }
    })
}

fn background_color(entry: &Yaml) -> Option<Color> {
    if entry["BACKGROUND_IMAGE"]
        .as_str()
        .is_some_and(|path| !path.is_empty())
    {
        return None;
    }
    color(&entry["BACKGROUND_COLOR"])
}

fn color(yaml: &Yaml) -> Option<Color> {
    let components: Vec<_> = if let Some(text) = yaml.as_str() {
        text.split(',')
            .map(|value| value.trim().parse::<u8>().ok())
            .collect()
    } else {
        yaml.as_vec()?
            .iter()
            .map(|value| value.as_i64().and_then(|n| u8::try_from(n).ok()))
            .collect()
    };
    match components.as_slice() {
        [Some(r), Some(g), Some(b)] => Some([*r, *g, *b]),
        _ => None,
    }
}

fn enabled(entry: &Yaml) -> bool {
    boolean(entry, "SHOW").unwrap_or(false)
}

fn enabled_count(node: &Yaml) -> usize {
    node.as_hash().map_or(0, |entries| {
        usize::from(enabled(node)) + entries.values().map(enabled_count).sum::<usize>()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Point;

    #[test]
    fn imports_native_geometry_and_counts_unsupported_displays() {
        let documents = YamlLoader::load_from_str(
            r#"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: landscape
static_text:
  NAME:
    TEXT: Atelier
    X: 15
    Y: 22
    WIDTH: 110
    HEIGHT: 25
    FONT_SIZE: 15
STATS:
  CPU:
    TEMPERATURE:
      RADIAL:
        SHOW: True
        X: 251
        Y: 112
        RADIUS: 38
        MIN_VALUE: 20
        MAX_VALUE: 90
        BAR_COLOR: [11, 33, 99]
      UNSUPPORTED:
        SHOW: true
  DISK:
    USED:
      GRAPH:
        SHOW: true
"#,
        )
        .unwrap();
        let imported = convert(&documents[0], Path::new(".")).unwrap();
        assert_eq!(
            imported.theme.profile,
            Profile::from_display("3.5", "landscape").unwrap()
        );
        assert_eq!(imported.skipped, 2);
        let items = imported.theme.items;
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].rect, Rect::new(15, 22, 110, 25));
        assert_eq!(items[1].rect, Rect::new(213, 74, 76, 76));
        assert_eq!(
            items[1].metric_value_rect(Presentation::Radial).center(),
            Point { x: 251, y: 112 }
        );
        assert_eq!(items[1].range(Metric::CpuTemperature), (20.0, 90.0));
        assert_eq!(items[1].color, [11, 33, 99]);
    }

    #[test]
    fn imports_the_display_section_for_each_supported_profile() {
        for profile in Profile::all() {
            let source = format!(
                "display:\n  DISPLAY_SIZE: '{}\"'\n  DISPLAY_ORIENTATION: {}\n",
                profile.diagonal(),
                profile.orientation(),
            );
            let docs = YamlLoader::load_from_str(&source).unwrap();
            let imported = convert(&docs[0], Path::new(".")).unwrap();
            assert_eq!(imported.theme.profile, profile);
        }
    }

    #[test]
    fn accepts_numeric_and_human_readable_screen_sizes() {
        for (size, diagonal) in [
            ("5.2", "5.2"),
            ("8", "8"),
            ("'8.0\"'", "8"),
            ("'9,2″'", "9.2"),
        ] {
            let source =
                format!("display: {{DISPLAY_SIZE: {size}, DISPLAY_ORIENTATION: landscape}}");
            let docs = YamlLoader::load_from_str(&source).unwrap();
            let imported = convert(&docs[0], Path::new(".")).unwrap();
            assert_eq!(imported.theme.profile.diagonal(), diagonal);
            assert_eq!(imported.theme.profile.orientation(), "landscape");
        }
    }

    #[test]
    fn rejects_unrelated_yaml_and_unknown_screen_sizes() {
        for source in [
            "config: {THEME: sample}",
            "display: {DISPLAY_SIZE: '17.5\"'}",
        ] {
            let docs = YamlLoader::load_from_str(source).unwrap();
            assert!(convert(&docs[0], Path::new(".")).is_err());
        }
    }

    #[test]
    fn text_without_width_preserves_font_size_respects_height_and_keeps_center_anchor() {
        let docs = YamlLoader::load_from_str(
            r#"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: portrait
static_text:
  A:
    TEXT: Test
    X: 160
    Y: 100
    FONT_SIZE: 16
    ANCHOR: mm
  B:
    TEXT: Tall
    X: 20
    Y: 20
    HEIGHT: 40
    FONT_SIZE: 18
  C:
    TEXT: EdgeCentered
    X: 30
    Y: 200
    FONT_SIZE: 24
    ANCHOR: mm
"#,
        )
        .unwrap();
        let imported = convert(&docs[0], Path::new(".")).unwrap();
        let [a, b, c] = imported.theme.items.as_slice() else {
            panic!("Three labels expected");
        };
        assert!(a.rect.size.height >= 18);
        assert_eq!(
            crate::render::item_font_size(a, "Test", a.rect, 28),
            16
        );
        assert_eq!(b.rect.size.height, 40);
        assert_eq!(c.rect.center().x, 30);
        assert_eq!(c.rect.position.x, 0);
        assert_eq!(c.rect.size.width, 60);
    }

    #[test]
    fn edge_radial_preserves_center_and_square_shape_and_skips_offscreen_center() {
        let docs = YamlLoader::load_from_str(
            r#"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: portrait
STATS:
  CPU:
    TEMPERATURE:
      RADIAL:
        SHOW: true
        X: 30
        Y: 100
        RADIUS: 40
  GPU:
    TEMPERATURE:
      RADIAL:
        SHOW: true
        X: -10
        Y: 100
        RADIUS: 40
"#,
        )
        .unwrap();
        let imported = convert(&docs[0], Path::new(".")).unwrap();
        assert_eq!(imported.skipped, 1);
        assert_eq!(imported.theme.items.len(), 1);
        let radial = &imported.theme.items[0];
        assert_eq!(radial.rect, Rect::new(0, 70, 60, 60));
        assert_eq!(
            radial.metric_value_rect(Presentation::Radial).center(),
            Point { x: 30, y: 100 }
        );
    }

    #[test]
    fn imports_and_round_trips_native_text_radial_and_history_options() {
        use crate::project::Project;

        let docs = YamlLoader::load_from_str(
            r#"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: landscape
static_text:
  TITLE:
    TEXT: Custom
    X: 10
    Y: 10
    WIDTH: 120
    HEIGHT: 24
    FONT: roboto/Roboto-Bold.ttf
    FONT_SIZE: 16
STATS:
  CPU:
    PERCENTAGE:
      TEXT:
        SHOW: true
        X: 10
        Y: 50
        WIDTH: 100
        HEIGHT: 24
        SHOW_UNIT: false
        FONT: roboto/Roboto-Regular.ttf
        FONT_SIZE: 16
      LINE_GRAPH:
        SHOW: true
        X: 10
        Y: 90
        WIDTH: 180
        HEIGHT: 50
        AXIS: True
        AXIS_COLOR: 200, 100, 50
        AXIS_FONT: roboto/Roboto-Black.ttf
        AXIS_FONT_SIZE: 11
        LINE_WIDTH: 3
      RADIAL:
        SHOW: true
        X: 300
        Y: 120
        RADIUS: 42
        WIDTH: 9
        ANGLE_START: 180
        ANGLE_END: 0
        ANGLE_SEP: 5
        CLOCKWISE: False
        DRAW_BAR_BACKGROUND: True
        BAR_BACKGROUND_COLOR: 12, 34, 56
        SHOW_TEXT: False
        SHOW_UNIT: False
        FONT: roboto/Roboto-Italic.ttf
        FONT_COLOR: 250, 240, 230
"#,
        )
        .unwrap();
        let imported = convert(&docs[0], Path::new(".")).unwrap();
        assert_eq!(imported.skipped, 0);

        let mut project = Project::imported(imported.theme);
        let dir = tempfile::tempdir().unwrap();
        let saved = project.save(dir.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap();
        let out = crate::export::yaml(&reopened.theme);

        assert!(out.contains("FONT: roboto/Roboto-Bold.ttf"));
        assert!(out.contains("FONT: roboto/Roboto-Regular.ttf"));
        assert!(out.contains("SHOW_UNIT: false"));
        assert!(out.contains("AXIS_FONT: roboto/Roboto-Black.ttf"));
        assert!(out.contains("WIDTH: 9"));
        assert!(out.contains("ANGLE_START: 180"));
        assert!(out.contains("ANGLE_END: 0"));
        assert!(out.contains("ANGLE_SEP: 5"));
        assert!(out.contains("CLOCKWISE: false"));
        assert!(out.contains("DRAW_BAR_BACKGROUND: true"));
        assert!(out.contains("BAR_BACKGROUND_COLOR: \"12, 34, 56\""));
        assert!(out.contains("SHOW_TEXT: false"));
        assert!(out.contains("FONT: roboto/Roboto-Italic.ttf"));
        assert!(out.contains("FONT_COLOR: \"250, 240, 230\""));
    }

    #[test]
    fn imports_gpu_memory_used_and_legacy_fallback_without_duplicates() {
        let modern = YamlLoader::load_from_str(
            r#"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: landscape
STATS:
  GPU:
    INTERVAL: 3
    MEMORY_USED:
      TEXT:
        SHOW: true
        X: 10
        Y: 20
"#,
        )
        .unwrap();
        let imported = convert(&modern[0], Path::new(".")).unwrap();
        assert_eq!(imported.skipped, 0);
        assert_eq!(imported.theme.items.len(), 1);
        assert_eq!(
            imported.theme.items[0].content,
            Content::Metric(Metric::GpuMemoryUsed, Presentation::Value)
        );
        assert_eq!(imported.theme.items[0].interval(), Some(3));

        let legacy = YamlLoader::load_from_str(
            r#"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: landscape
STATS:
  GPU:
    INTERVAL: 2
    MEMORY:
      TEXT:
        SHOW: true
        X: 10
        Y: 20
"#,
        )
        .unwrap();
        let imported = convert(&legacy[0], Path::new(".")).unwrap();
        assert_eq!(imported.skipped, 0);
        assert_eq!(imported.theme.items.len(), 1);
        assert_eq!(
            imported.theme.items[0].content,
            Content::Metric(Metric::GpuMemoryUsed, Presentation::Value)
        );
        assert_eq!(imported.theme.items[0].interval(), Some(2));

        let both = YamlLoader::load_from_str(
            r#"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: landscape
STATS:
  GPU:
    INTERVAL: 4
    MEMORY_USED:
      TEXT:
        SHOW: true
        X: 10
        Y: 20
    MEMORY:
      TEXT:
        SHOW: true
        X: 10
        Y: 60
"#,
        )
        .unwrap();
        let imported = convert(&both[0], Path::new(".")).unwrap();
        assert_eq!(imported.skipped, 1);
        assert_eq!(imported.theme.items.len(), 1);
        assert_eq!(
            imported.theme.items[0].content,
            Content::Metric(Metric::GpuMemoryUsed, Presentation::Value)
        );
        assert_eq!(imported.theme.items[0].interval(), Some(4));
    }

    #[test]
    fn imports_and_round_trips_vertical_and_horizontal_anchors() {
        use crate::project::Project;

        let docs = YamlLoader::load_from_str(
            r#"
display:
  DISPLAY_SIZE: 3.5"
  DISPLAY_ORIENTATION: landscape
static_text:
  TOP_LEFT:
    TEXT: TL
    X: 10
    Y: 10
    WIDTH: 80
    HEIGHT: 30
    FONT_SIZE: 14
    ANCHOR: lt
  BOTTOM_RIGHT:
    TEXT: BR
    X: 100
    Y: 50
    WIDTH: 80
    HEIGHT: 30
    FONT_SIZE: 14
    ANCHOR: rb
"#,
        )
        .unwrap();
        let imported = convert(&docs[0], Path::new(".")).unwrap();
        assert_eq!(imported.theme.items[0].alignment(), TextAlign::Left);
        assert_eq!(
            imported.theme.items[0].vertical_alignment(),
            VerticalAlign::Top
        );
        assert_eq!(imported.theme.items[1].alignment(), TextAlign::Right);
        assert_eq!(
            imported.theme.items[1].vertical_alignment(),
            VerticalAlign::Bottom
        );

        let mut project = Project::imported(imported.theme);
        let dir = tempfile::tempdir().unwrap();
        let saved = project.save(dir.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap();
        let out = crate::export::yaml(&reopened.theme);
        assert!(out.contains("ALIGN: left\n"));
        assert!(out.contains("ANCHOR: lt\n"));
        assert!(out.contains("ALIGN: right\n"));
        assert!(out.contains("ANCHOR: rb\n"));
    }
}
