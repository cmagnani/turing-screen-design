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
    Presentation, Profile, Rect, Size, TextAlign, Theme,
};

pub struct ImportedTheme {
    pub theme: Theme,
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
    let documents =
        YamlLoader::load_from_str(&source).map_err(|error| tr!(InvalidYaml, error = error))?;
    let [root] = documents.as_slice() else {
        return Err(tr!(SingleThemeYaml).into());
    };
    let assets = path.parent().unwrap_or_else(|| Path::new("."));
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
    skipped += remaining;
    if background.is_none() && items.is_empty() && skipped > 0 {
        return Err(tr!(NothingImported).into());
    }
    let theme = Theme::from_project(profile, background, items)?;
    Ok(ImportedTheme { theme, skipped })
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
            let rect = Rect::new(
                integer(entry, "X", 0).saturating_sub(radius),
                integer(entry, "Y", 0).saturating_sub(radius),
                2 * radius,
                2 * radius,
            );
            let cropped = clip(rect, screen)?;
            if cropped.size.width.min(cropped.size.height) < 4 {
                return None;
            }
            cropped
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
        autoscale: entry["AUTOSCALE"].as_bool().unwrap_or(false),
        axis_color: entry["AXIS"]
            .as_bool()
            .unwrap_or(false)
            .then(|| self::color(&entry["AXIS_COLOR"]).unwrap_or(color)),
        axis_font_size: integer(entry, "AXIS_FONT_SIZE", 10).clamp(1, 128),
        line_width: integer(entry, "LINE_WIDTH", 2).clamp(1, 128),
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

fn text_rect(entry: &Yaml, screen: Size, characters: usize, font: i32) -> Option<Rect> {
    let width = positive(entry, "WIDTH");
    let height = positive(entry, "HEIGHT");
    let measured = (font * characters as i32 * 2 / 3 + 6).max(1);
    let w = width.unwrap_or(measured);
    let h = if width.is_some() {
        height.unwrap_or(font)
    } else {
        (font * 4 / 5).max(1)
    };
    let mut x = integer(entry, "X", 0);
    let mut y = integer(entry, "Y", 0);
    if width.is_none() {
        let mut anchor = entry["ANCHOR"].as_str().unwrap_or("lt").chars();
        let dx = match anchor.next() {
            Some('m') => w / 2,
            Some('r') => w,
            _ => 0,
        };
        let dy = match anchor.next() {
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
    entry["SHOW"].as_bool().unwrap_or_else(|| {
        entry["SHOW"]
            .as_str()
            .is_some_and(|value| value.eq_ignore_ascii_case("true"))
    })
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
}
