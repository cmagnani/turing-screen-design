use std::collections::{BTreeMap, HashMap};
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use cairo::{Context, Format, ImageSurface};
use gtk::gio;
use gtk::prelude::*;

use crate::i18n::tr;
use crate::project::{Project, sha256};
use crate::render::{METRIC_LABEL, MONITOR_FONT, draw_backdrop, draw_preview_surface, item_font_size};
use crate::theme::{
    Color, Content, Element, Item, Metric, Presentation, Rect, TextAlign, Theme, VerticalAlign,
    radial_text_rect, radial_width, text_anchor,
};

const BACKGROUND: &str = "background.png";
const EDITABLE_PROJECT: &str = "theme.turing-project";
const PROJECT_COMMENT: &str = "# Turing Screen Design editable export: ";

#[derive(PartialEq, Eq)]
pub struct Issue {
    pub message: String,
    pub elements: Vec<Element>,
}

/// Collects export validation issues for visible items and overlaps in a theme.
/// - `theme`: theme to validate before exporting.
pub fn issues(theme: &Theme) -> impl Iterator<Item = Issue> {
    let mut issues: Vec<Issue> = Vec::new();
    // Report an issue when nothing visible would be exported.
    if !theme.has_visible_content() {
        issues.push(Issue {
            message: tr!(EmptyExport).into(),
            elements: Vec::new(),
        });
    }

    let mut slots = HashMap::new();
    let mut custom_slots = HashMap::new();
    for item in &theme.items {
        // Ignore hidden items during duplicate and name checks.
        if !item.visible {
            continue;
        }
        // Validate custom sensor names and duplicate custom sensor slots.
        if let Content::CustomMetric(sensor) = &item.content {
            // Reject the reserved `INTERVAL` key used as a YAML group setting.
            if sensor.name == "INTERVAL" {
                issues.push(Issue {
                    message: tr!(LayerNameLength).into(),
                    elements: vec![item.element()],
                });
                continue;
            }
            let (first, issue_index) = custom_slots
                .entry((sensor.name.as_str(), sensor.presentation))
                .or_insert((item.element(), None));
            // Group duplicate custom sensors that share the same name and presentation.
            if *first != item.element() {
                // Choice: record one issue per slot and append every duplicate element to it.
                let index = *issue_index.get_or_insert_with(|| {
                    issues.push(Issue {
                        message: tr!(DuplicateExportMetric, item = item.name()),
                        elements: vec![*first],
                    });
                    issues.len() - 1
                });
                issues[index].elements.push(item.element());
            }
            continue;
        }
        // Skip non-metric items since only metrics compete for export slots.
        let Content::Metric(metric, presentation) = item.content else {
            continue;
        };
        let (first, issue_index) = slots
            .entry((metric.path(), metric.key(presentation)))
            .or_insert((item.element(), None));
        // Group duplicate built-in metrics that map to the same YAML path and key.
        if *first != item.element() {
            // Choice: record one issue per slot and append every duplicate element to it.
            let index = *issue_index.get_or_insert_with(|| {
                issues.push(Issue {
                    message: tr!(DuplicateExportMetric, item = item.name()),
                    elements: vec![*first],
                });
                issues.len() - 1
            });
            issues[index].elements.push(item.element());
        }
    }
    for item in &theme.items {
        // Flag visible items whose bounds fall outside the screen area.
        if item.visible && !theme.profile.is_visible(item.rect) {
            issues.push(Issue {
                message: tr!(ItemOutsideVisibleArea, item = item.name()),
                elements: vec![item.element()],
            });
        }
    }
    // Choice: append pairwise overlap issues after per-item validation issues.
    issues
        .into_iter()
        .chain(theme.overlaps().map(|(first, second)| Issue {
            message: tr!(
                OverlappingItems,
                first = first.name(),
                second = second.name()
            ),
            elements: vec![first.element(), second.element()],
        }))
}

/// Exports a theme package with rendered assets, YAML manifest, and optional preview.
/// - `theme`: theme to render and serialize.
/// - `destination`: parent directory where the export folder will be created.
/// - `project_name`: optional preferred folder name and saved project name.
pub fn export(
    theme: &Theme,
    destination: &Path,
    project_name: Option<&str>,
) -> io::Result<PathBuf> {
    // Abort early with the first validation issue if the theme cannot be exported.
    if let Some(issue) = issues(theme).next() {
        return Err(io::Error::other(issue.message));
    }

    // Choice: stage all files in a hidden temporary directory before moving atomically.
    let staging = tempfile::Builder::new()
        .prefix(".turing-design-")
        .tempdir_in(destination)?;
    let screen = theme.profile.size();
    let surface = ImageSurface::create(Format::Rgb24, screen.width, screen.height)
        .map_err(io::Error::other)?;
    let context = Context::new(&surface).map_err(io::Error::other)?;
    draw_backdrop(&context, theme).map_err(io::Error::other)?;
    let mut background = Vec::new();
    surface
        .write_to_png(&mut background)
        .map_err(io::Error::other)?;
    let mut snapshot_project = Project::imported(theme.clone());
    // Store the sanitized project name inside the embedded snapshot when valid.
    if let Some(name) = valid_export_name(project_name) {
        snapshot_project.set_name(Some(name.to_owned()));
    }
    let snapshot = snapshot_project.encode()?;
    let mut yaml = yaml(theme);
    let yaml_checksum = sha256(yaml.as_bytes());
    writeln!(
        yaml,
        "{PROJECT_COMMENT}{yaml_checksum} {} {}",
        sha256(&background),
        sha256(snapshot.as_bytes())
    )
    .expect("writing to String");
    fs::write(staging.path().join(BACKGROUND), background)?;
    fs::write(staging.path().join(EDITABLE_PROJECT), snapshot.as_bytes())?;
    fs::write(staging.path().join("theme.yaml"), yaml)?;
    // Generate preview.png without altering the three editable-export checksums above.
    // Ignore preview rendering failures because the preview image is optional.
    if let Ok(preview_surface) = draw_preview_surface(theme, crate::metric::Scenario::Load) {
        let mut preview_png = Vec::new();
        // Write preview.png only when PNG encoding succeeds.
        if preview_surface.write_to_png(&mut preview_png).is_ok() {
            let _ = fs::write(staging.path().join("preview.png"), preview_png);
        }
    }

    move_export_dir(staging.path(), destination, project_name)
}

/// Validates and trims an optional export directory name.
/// - `name`: optional candidate name to check.
fn valid_export_name(name: Option<&str>) -> Option<&str> {
    let trimmed = name?.trim();
    // Choice: cap names at 100 chars and reject dotfiles, path separators, and control chars.
    if trimmed.is_empty()
        || trimmed.chars().count() > 100
        || trimmed.starts_with('.')
        || trimmed
            .chars()
            .any(|ch| matches!(ch, '/' | '\\') || ch.is_control())
    {
        return None;
    }
    Some(trimmed)
}

/// Moves the staged export directory to a unique destination folder name.
/// - `staging`: temporary directory containing the finished export files.
/// - `destination`: parent directory that receives the final export folder.
/// - `project_name`: optional preferred name used to pick the target directory.
fn move_export_dir(
    staging: &Path,
    destination: &Path,
    project_name: Option<&str>,
) -> io::Result<PathBuf> {
    let fallback_name = staging
        .file_name()
        .expect("temporary directory name")
        .to_string_lossy()
        .trim_start_matches('.')
        .to_owned();
    // Fall back to the unhidden staging directory name when no valid project name is given.
    let Some(base) = valid_export_name(project_name) else {
        let theme_dir = destination.join(fallback_name);
        gio::File::for_path(staging)
            .move_(
                &gio::File::for_path(&theme_dir),
                gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE,
                gio::Cancellable::NONE,
                None,
            )
            .map_err(io::Error::other)?;
        return Ok(theme_dir);
    };

    let suffix = fallback_name
        .strip_prefix("turing-design-")
        .unwrap_or(&fallback_name);
    // Choice: try the base name, numeric suffixes `2..=999`, then the temp suffix.
    let candidates = std::iter::once(base.to_owned())
        .chain((2..=999).map(|n| format!("{base}-{n}")))
        .chain(std::iter::once(format!("{base}-{suffix}")));

    for candidate in candidates {
        let theme_dir = destination.join(candidate);
        // Skip existing entries, including broken symlinks, before attempting a move.
        if fs::symlink_metadata(&theme_dir).is_ok() {
            continue;
        }
        match gio::File::for_path(staging).move_(
            &gio::File::for_path(&theme_dir),
            gio::FileCopyFlags::NO_FALLBACK_FOR_MOVE,
            gio::Cancellable::NONE,
            None,
        ) {
            // Return the final directory path once the move succeeds.
            Ok(()) => return Ok(theme_dir),
            // Retry with the next candidate if another entry appeared concurrently.
            Err(error) if error.matches(gio::IOErrorEnum::Exists) => continue,
            // Surface any non-collision filesystem error.
            Err(error) => return Err(io::Error::other(error)),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Could not choose a unique export directory name",
    ))
}

/// Checks whether a path points to the embedded editable project inside an export folder.
/// - `path`: filesystem path to inspect.
pub fn is_exported_project(path: &Path) -> bool {
    // Require the expected editable snapshot filename.
    if path.file_name() != Some(OsStr::new(EDITABLE_PROJECT)) {
        return false;
    }
    // Reject paths without a containing directory.
    let Some(parent) = path.parent() else {
        return false;
    };
    let manifest = parent.join("theme.yaml");
    // Ensure `theme.yaml` exists as a regular file and is not a symlink.
    if !fs::symlink_metadata(&manifest).is_ok_and(|metadata| metadata.is_file()) {
        return false;
    }
    // Choice: cap manifest reads at 2 MiB to avoid loading oversized files.
    const MAX_YAML_BYTES: u64 = 2 * 1024 * 1024;
    let mut source = String::new();
    File::open(&manifest)
        .and_then(|file| file.take(MAX_YAML_BYTES + 1).read_to_string(&mut source))
        .is_ok()
        && source.len() as u64 <= MAX_YAML_BYTES
        && source.contains(PROJECT_COMMENT)
}

/// Restores an editable project from an exported directory if all checksums match.
/// - `source`: contents of `theme.yaml` containing the trailing checksum comment.
/// - `directory`: export directory holding `background.png` and `theme.turing-project`.
pub fn restore_editable_project(source: &str, directory: &Path) -> Option<Project> {
    let (yaml, comment) = source.rsplit_once(PROJECT_COMMENT)?;
    let mut checksums = comment.split_ascii_whitespace();
    let (yaml_checksum, image_checksum, project_checksum) =
        (checksums.next()?, checksums.next()?, checksums.next()?);
    // Reject trailing tokens or a mismatched YAML manifest checksum.
    if checksums.next().is_some() || sha256(yaml.as_bytes()) != yaml_checksum {
        return None;
    }
    let image = directory.join(BACKGROUND);
    let project = directory.join(EDITABLE_PROJECT);
    // Verify both companion asset files exist as regular files.
    if ![&image, &project]
        .iter()
        .all(|asset| fs::symlink_metadata(asset).is_ok_and(|metadata| metadata.is_file()))
    {
        return None;
    }
    // Choice: cap reads at 16 MiB, larger than any RGB PNG produced at supported resolutions.
    const MAX_IMAGE: u64 = 16 * 1024 * 1024;
    let mut background = Vec::new();
    File::open(image)
        .ok()?
        .take(MAX_IMAGE + 1)
        .read_to_end(&mut background)
        .ok()?;
    // Reject oversized background images or a mismatched image checksum.
    if background.len() as u64 > MAX_IMAGE || sha256(&background) != image_checksum {
        return None;
    }
    Project::open_with_checksum(&project, Some(project_checksum)).ok()
}

/// Serializes a theme into a `theme.yaml` manifest string without checksum comments.
/// - `theme`: theme to serialize.
pub(crate) fn yaml(theme: &Theme) -> String {
    let profile = theme.profile;
    let size = profile.size();
    let mut yaml = String::new();
    // Emit the author field only when a non-blank author name is set.
    if let Some(author) = theme.author.as_deref().filter(|s| !s.trim().is_empty()) {
        let quoted = author.replace('\'', "''");
        writeln!(yaml, "author: '{quoted}'").expect("writing to String");
    }
    writeln!(
        yaml,
        "display:\n  DISPLAY_SIZE: '{}\"'\n  DISPLAY_ORIENTATION: {}",
        profile.diagonal(),
        profile.orientation(),
    )
    .expect("writing to String");
    // Emit the optional RGB LED color when configured.
    if let Some([r, g, b]) = theme.rgb_led {
        writeln!(yaml, "  DISPLAY_RGB_LED: \"{r}, {g}, {b}\"").expect("writing to String");
    }
    writeln!(
        yaml,
        "static_images:\n  BACKGROUND:\n    PATH: {BACKGROUND}\n    X: 0\n    Y: 0\n    WIDTH: {}\n    HEIGHT: {}",
        size.width, size.height
    )
    .expect("writing to String");
    // Return early when there are no items to serialize.
    if theme.items.is_empty() {
        return yaml;
    }

    let mut has_text = false;
    for (index, item) in theme.items.iter().enumerate() {
        // Omit hidden items from the exported YAML.
        if !item.visible {
            continue;
        }
        let (text, rect, color, max_font, font) = match &item.content {
            // Choice: cap standalone label preferred font size at `28`.
            Content::Label(text) => (
                text.as_str(),
                item.rect,
                item.color,
                item.preferred_font(28),
                item.font().unwrap_or(MONITOR_FONT),
            ),
            // Skip metric labels when hidden or unavailable.
            Content::Metric(..) if !item.has_metric_label() || !item.show_metric_label => continue,
            // Choice: cap built-in metric label font size at `14`.
            Content::Metric(metric, _) => (
                item.metric_label_text().unwrap_or(metric.label()),
                item.metric_label_rect(),
                item.metric_label_color().unwrap_or(METRIC_LABEL),
                14,
                item.font().unwrap_or(MONITOR_FONT),
            ),
            // Skip custom metric labels when hidden or unavailable.
            Content::CustomMetric(_) if !item.has_metric_label() || !item.show_metric_label => {
                continue;
            }
            // Choice: cap custom metric label font size at `14`.
            Content::CustomMetric(sensor) => (
                item.metric_label_text().unwrap_or(sensor.name.as_str()),
                item.metric_label_rect(),
                item.metric_label_color().unwrap_or(METRIC_LABEL),
                14,
                item.font().unwrap_or(MONITOR_FONT),
            ),
            // Shapes and images are baked into `background.png` instead of `static_text`.
            Content::Shape(..) | Content::Image { .. } => continue,
        };
        // Lazily emit the `static_text` header before the first exported label.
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
            font,
            item_font_size(item, text, rect, max_font),
            color,
            item.alignment(),
            item.vertical_alignment(),
        );
    }
    // Emit the `STATS` section only when at least one metric item is visible.
    if theme.items.iter().any(|item| {
        item.visible && matches!(item.content, Content::Metric(..) | Content::CustomMetric(_))
    }) {
        yaml.push_str("STATS:\n");
        for group in Metric::GROUPS {
            write_group(&mut yaml, theme, group);
        }
        write_custom_group(&mut yaml, theme);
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
    /// Recursively writes this channel's interval, child groups, and metrics as YAML.
    /// - `yaml`: output buffer receiving the serialized YAML lines.
    /// - `depth`: nesting depth used to compute indentation.
    fn write(&self, yaml: &mut String, depth: usize) {
        let indent = "  ".repeat(depth + 1);
        // Emit the polling interval before nested channels and meters.
        if let Some(interval) = self.interval {
            writeln!(yaml, "{indent}INTERVAL: {interval}").expect("writing to String");
        }
        for (&key, channel) in &self.children {
            writeln!(yaml, "{indent}{key}:").expect("writing to String");
            channel.write(yaml, depth + 1);
        }
        for &(metric, item, presentation) in &self.meters {
            metric_yaml(yaml, &indent, metric, item, presentation);
        }
    }
}

/// Clamps radial angle steps so stepped ticks fit within a 359-degree arc.
/// - `angle_sep`: angular separation in degrees between ticks.
/// - `angle_steps`: requested number of angular steps.
fn clamped_angle_steps(angle_sep: i32, angle_steps: i32) -> i32 {
    // Choice: keep at least one step so the radial gauge stays valid.
    let steps = angle_steps.max(1);
    // Cap steps when positive separation is requested so the arc stays under 360 degrees.
    if angle_sep > 0 {
        steps.min((359 / angle_sep).max(1))
    // Leave steps unconstrained when there is no gap between ticks.
    } else {
        steps
    }
}

/// Writes optional radial styling overrides such as offset, bounding box, and decoration.
/// - `yaml`: output buffer receiving the YAML properties.
/// - `indent`: leading whitespace prefix for each property line.
/// - `radial`: radial style configuration to inspect.
fn write_radial_extra(yaml: &mut String, indent: &str, radial: &crate::theme::RadialStyle) {
    // Omit the default zero text offset.
    if radial.text_offset != [0, 0] {
        writeln!(
            yaml,
            "{indent}TEXT_OFFSET: [{}, {}]",
            radial.text_offset[0], radial.text_offset[1]
        )
        .expect("writing to String");
    }
    // Emit the custom bounding box when explicitly configured.
    if let Some([x1, y1, x2, y2]) = radial.custom_bbox {
        writeln!(yaml, "{indent}CUSTOM_BBOX: [{x1}, {y1}, {x2}, {y2}]")
            .expect("writing to String");
    }
    // Emit the bar decoration only when one is enabled.
    if radial.bar_decoration != crate::theme::RadialDecoration::None {
        writeln!(
            yaml,
            "{indent}BAR_DECORATION: \"{}\"",
            radial.bar_decoration.yaml_name()
        )
        .expect("writing to String");
    }
}

/// Writes the `STATS.CUSTOM` section for all visible custom sensor items.
/// - `yaml`: output buffer receiving the serialized YAML section.
/// - `theme`: theme supplying the custom sensor items.
fn write_custom_group(yaml: &mut String, theme: &Theme) {
    let mut by_name: BTreeMap<&str, Vec<(&Item, &crate::theme::CustomSensor)>> = BTreeMap::new();
    for item in &theme.items {
        // Collect visible custom sensors grouped by sensor name.
        if item.visible
            && let Content::CustomMetric(sensor) = &item.content
        {
            // Skip the reserved `INTERVAL` name so it cannot collide with the group key.
            if sensor.name == "INTERVAL" {
                continue;
            }
            by_name.entry(sensor.name.as_str()).or_default().push((item, sensor));
        }
    }
    // Omit the `CUSTOM` section when no valid custom sensors are visible.
    if by_name.is_empty() {
        return;
    }
    // Choice: use the first configured custom sensor interval, defaulting to `1` second.
    let interval = by_name
        .values()
        .flatten()
        .find_map(|(i, _)| i.interval())
        .unwrap_or(1);
    writeln!(yaml, "  CUSTOM:\n    INTERVAL: {interval}").expect("writing to String");
    for (name, entries) in by_name {
        writeln!(yaml, "    {name}:").expect("writing to String");
        for (item, sensor) in entries {
            let key = match sensor.presentation {
                // Map value displays to the `TEXT` YAML key.
                Presentation::Value => "TEXT",
                // Map bar meters to the `GRAPH` YAML key.
                Presentation::Bar => "GRAPH",
                // Map radial gauges to the `RADIAL` YAML key.
                Presentation::Radial => "RADIAL",
                // Map history charts to the `LINE_GRAPH` YAML key.
                Presentation::History => "LINE_GRAPH",
            };
            let rect = item.metric_value_rect(sensor.presentation);
            writeln!(yaml, "      {key}:\n        SHOW: true").expect("writing to String");
            match sensor.presentation {
                // Serialize text readout properties and font styling.
                Presentation::Value => {
                    geometry(yaml, "        ", rect);
                    writeln!(yaml, "        SHOW_UNIT: {}", item.show_unit())
                        .expect("writing to String");
                    // Emit `MIN_SIZE` only when a non-negative minimum is set.
                    if let Some(min_size) = item.min_size().filter(|&n| n >= 0) {
                        writeln!(yaml, "        MIN_SIZE: {min_size}").expect("writing to String");
                    }
                    // Choice: cap custom value font size at `30`.
                    text_options(
                        yaml,
                        "        ",
                        item.font().unwrap_or(MONITOR_FONT),
                        item_font_size(item, &sensor.sample, rect, 30),
                        item.color,
                        item.alignment(),
                        item.vertical_alignment(),
                    );
                }
                // Serialize linear bar geometry, range, and appearance.
                Presentation::Bar => {
                    geometry(yaml, "        ", rect);
                    // Choice: default custom sensor range to `(0.0, 100.0)` when unset.
                    let range = item.options.range.unwrap_or((0.0, 100.0));
                    meter_options(yaml, "        ", range, item.color);
                    writeln!(yaml, "        BAR_OUTLINE: {}", item.bar_outline())
                        .expect("writing to String");
                    writeln!(yaml, "        REVERSE_DIRECTION: {}", item.reverse_direction())
                        .expect("writing to String");
                    writeln!(yaml, "        BACKGROUND_IMAGE: {BACKGROUND}")
                        .expect("writing to String");
                }
                // Serialize line graph bounds, styling, and optional axis font.
                Presentation::History => {
                    geometry(yaml, "        ", rect);
                    // Choice: default custom sensor range to `(0.0, 100.0)` when unset.
                    let (min, max) = item.options.range.unwrap_or((0.0, 100.0));
                    let options = item.history_style();
                    let [r, g, b] = item.color;
                    let [ar, ag, ab] = options.axis_color.unwrap_or(item.color);
                    writeln!(
                        yaml,
                        "        MIN_VALUE: {min}\n        MAX_VALUE: {max}\n        HISTORY_SIZE: {}\n        AUTOSCALE: {}\n        LINE_COLOR: \"{r}, {g}, {b}\"\n        LINE_WIDTH: {}\n        AXIS: {}\n        AXIS_COLOR: \"{ar}, {ag}, {ab}\"\n        AXIS_FONT_SIZE: {}",
                        options.length,
                        options.autoscale,
                        options.line_width,
                        options.axis_color.is_some(),
                        options.axis_font_size,
                    )
                    .expect("writing to String");
                    // Emit `AXIS_FONT` only when a custom axis font is configured.
                    if let Some(axis_font) = item.axis_font() {
                        writeln!(yaml, "        AXIS_FONT: {axis_font}")
                            .expect("writing to String");
                    }
                    writeln!(yaml, "        BACKGROUND_IMAGE: {BACKGROUND}")
                        .expect("writing to String");
                }
                // Serialize radial gauge geometry, angles, colors, and text options.
                Presentation::Radial => {
                    let center = rect.center();
                    let radius = rect.size.width / 2;
                    let radial = item.radial_style();
                    // Choice: clamp custom radial thickness between `1` and the radius.
                    let width = radial
                        .width
                        .map_or_else(|| radial_width(rect), |w| w.clamp(1, radius.max(1)));
                    // Choice: default custom sensor range to `(0.0, 100.0)` when unset.
                    let range = item.options.range.unwrap_or((0.0, 100.0));
                    let [fr, fg, fb] = radial.font_color.unwrap_or(item.color);
                    // Choice: cap radial center text font size at `23`.
                    let font = item_font_size(item, &sensor.sample, radial_text_rect(rect), 23);
                    let angle_steps = clamped_angle_steps(radial.angle_sep, radial.angle_steps);
                    writeln!(
                        yaml,
                        "        X: {}\n        Y: {}\n        RADIUS: {radius}\n        WIDTH: {width}",
                        center.x, center.y
                    )
                    .expect("writing to String");
                    meter_options(yaml, "        ", range, item.color);
                    writeln!(
                        yaml,
                        "        ANGLE_START: {}\n        ANGLE_END: {}\n        ANGLE_STEPS: {angle_steps}\n        ANGLE_SEP: {}\n        CLOCKWISE: {}",
                        radial.angle_start, radial.angle_end, radial.angle_sep, radial.clockwise
                    )
                    .expect("writing to String");
                    // Enable the radial track background only when a color is set.
                    if let Some([r, g, b]) = radial.bar_background {
                        writeln!(
                            yaml,
                            "        DRAW_BAR_BACKGROUND: true\n        BAR_BACKGROUND_COLOR: \"{r}, {g}, {b}\""
                        )
                        .expect("writing to String");
                    // Explicitly disable the radial track background otherwise.
                    } else {
                        yaml.push_str("        DRAW_BAR_BACKGROUND: false\n");
                    }
                    writeln!(
                        yaml,
                        "        SHOW_TEXT: {}\n        SHOW_UNIT: {}\n        FONT: {}\n        FONT_SIZE: {font}\n        FONT_COLOR: \"{fr}, {fg}, {fb}\"",
                        radial.show_text,
                        item.show_unit(),
                        item.font().unwrap_or(MONITOR_FONT),
                    )
                    .expect("writing to String");
                    write_radial_extra(yaml, "        ", &radial);
                    writeln!(yaml, "        BACKGROUND_IMAGE: {BACKGROUND}")
                        .expect("writing to String");
                }
            }
        }
    }
}

/// Writes a single built-in `STATS` group tree for all visible items in that group.
/// - `yaml`: output buffer receiving the serialized YAML section.
/// - `theme`: theme supplying the metric items.
/// - `group`: metric group name to collect and emit.
fn write_group(yaml: &mut String, theme: &Theme, group: &str) {
    let mut root = Channel::default();
    for item in &theme.items {
        // Ignore hidden items when building the group tree.
        if !item.visible {
            continue;
        }
        // Skip non-metric items and custom sensors handled elsewhere.
        let Content::Metric(metric, presentation) = item.content else {
            continue;
        };
        // Process only metrics belonging to the requested group.
        if metric.group() != group {
            continue;
        }
        // Choice: store a single interval at the root for non-`CPU` groups.
        if group != "CPU" {
            root.interval = root.interval.or(item.interval());
        }
        let mut channel = &mut root;
        for (idx, &key) in metric.path()[1..].iter().enumerate() {
            channel = channel.children.entry(key).or_default();
            // Choice: store per-subcategory intervals for `CPU` metrics.
            if group == "CPU" && idx == 0 {
                channel.interval = channel.interval.or(item.interval());
            }
        }
        channel.meters.push((metric, item, presentation));
    }
    // Omit empty groups from the `STATS` section.
    if root.children.is_empty() && root.meters.is_empty() {
        return;
    }
    // Default each `CPU` subcategory interval to `1` second.
    if group == "CPU" {
        for child in root.children.values_mut() {
            child.interval = child.interval.or(Some(1));
        }
    // Choice: default `WEATHER` polling to `300` seconds and other groups to `1` second.
    } else {
        let default_interval = if group == "WEATHER" { 300 } else { 1 };
        root.interval = root.interval.or(Some(default_interval));
    }
    writeln!(yaml, "  {group}:").expect("writing to String");
    root.write(yaml, 1);
}

/// Writes the YAML configuration block for a single built-in metric presentation.
/// - `yaml`: output buffer receiving the serialized YAML block.
/// - `indent`: leading whitespace prefix for the metric key.
/// - `metric`: built-in metric definition being serialized.
/// - `item`: theme item holding geometry and style settings.
/// - `presentation`: display style to emit for the metric.
fn metric_yaml(
    yaml: &mut String,
    indent: &str,
    metric: Metric,
    item: &Item,
    presentation: Presentation,
) {
    let key = metric.key(presentation);
    let prop = format!("{indent}  ");
    let rect = item.metric_value_rect(presentation);
    writeln!(yaml, "{indent}{key}:\n{prop}SHOW: true").expect("writing to String");
    match presentation {
        // Serialize text readout properties, optional format, and font styling.
        Presentation::Value => {
            geometry(yaml, &prop, rect);
            writeln!(yaml, "{prop}SHOW_UNIT: {}", item.show_unit()).expect("writing to String");
            // Emit `MIN_SIZE` only when a non-negative minimum is set.
            if let Some(min_size) = item.min_size().filter(|&n| n >= 0) {
                writeln!(yaml, "{prop}MIN_SIZE: {min_size}").expect("writing to String");
            }
            let format = match metric {
                // Default date formatting to `"medium"` when unset.
                Metric::Date => Some(item.format().unwrap_or("medium")),
                // Default time formatting to `"HH:mm:ss"` when unset.
                Metric::Time => Some(item.format().unwrap_or("HH:mm:ss")),
                // Other metrics do not use a `FORMAT` property.
                _ => None,
            };
            // Escape single quotes before emitting the YAML `FORMAT` string.
            if let Some(format) = format {
                let quoted = format.replace('\'', "''");
                writeln!(yaml, "{prop}FORMAT: '{quoted}'").expect("writing to String");
            }
            // Choice: cap built-in metric value font size at `30`.
            text_options(
                yaml,
                &prop,
                item.font().unwrap_or(MONITOR_FONT),
                item_font_size(item, metric.fitting_text(), rect, 30),
                item.color,
                item.alignment(),
                item.vertical_alignment(),
            );
        }
        // Serialize linear bar geometry, range, and appearance.
        Presentation::Bar => {
            geometry(yaml, &prop, rect);
            meter_options(yaml, &prop, item.range(metric), item.color);
            writeln!(yaml, "{prop}BAR_OUTLINE: {}", item.bar_outline()).expect("writing to String");
            writeln!(yaml, "{prop}REVERSE_DIRECTION: {}", item.reverse_direction())
                .expect("writing to String");
            writeln!(yaml, "{prop}BACKGROUND_IMAGE: {BACKGROUND}").expect("writing to String");
        }
        // Serialize line graph bounds, styling, and optional axis font.
        Presentation::History => {
            geometry(yaml, &prop, rect);
            let (min, max) = item.range(metric);
            let options = item.history_style();
            let [r, g, b] = item.color;
            let [ar, ag, ab] = options.axis_color.unwrap_or(item.color);
            writeln!(yaml,
                "{prop}MIN_VALUE: {min}\n{prop}MAX_VALUE: {max}\n{prop}HISTORY_SIZE: {}\n{prop}AUTOSCALE: {}\n{prop}LINE_COLOR: \"{r}, {g}, {b}\"\n{prop}LINE_WIDTH: {}\n{prop}AXIS: {}\n{prop}AXIS_COLOR: \"{ar}, {ag}, {ab}\"\n{prop}AXIS_FONT_SIZE: {}",
                options.length, options.autoscale, options.line_width, options.axis_color.is_some(), options.axis_font_size,
            ).expect("writing to String");
            // Emit `AXIS_FONT` only when a custom axis font is configured.
            if let Some(axis_font) = item.axis_font() {
                writeln!(yaml, "{prop}AXIS_FONT: {axis_font}").expect("writing to String");
            }
            writeln!(yaml, "{prop}BACKGROUND_IMAGE: {BACKGROUND}").expect("writing to String");
        }

        // Serialize radial gauge geometry, angles, colors, and text options.
        Presentation::Radial => {
            let center = rect.center();
            let radius = rect.size.width / 2;
            let radial = item.radial_style();
            // Choice: clamp custom radial thickness between `1` and the radius.
            let width = radial
                .width
                .map_or_else(|| radial_width(rect), |w| w.clamp(1, radius.max(1)));
            // Choice: cap radial center text font size at `23`.
            let font = item_font_size(item, metric.fitting_text(), radial_text_rect(rect), 23);
            let angle_steps = clamped_angle_steps(radial.angle_sep, radial.angle_steps);
            writeln!(
                yaml,
                "{prop}X: {}\n{prop}Y: {}\n{prop}RADIUS: {radius}\n{prop}WIDTH: {width}",
                center.x, center.y
            )
            .expect("writing to String");
            meter_options(yaml, &prop, item.range(metric), item.color);
            writeln!(
                yaml,
                "{prop}ANGLE_START: {}\n{prop}ANGLE_END: {}\n{prop}ANGLE_STEPS: {angle_steps}\n{prop}ANGLE_SEP: {}\n{prop}CLOCKWISE: {}",
                radial.angle_start, radial.angle_end, radial.angle_sep, radial.clockwise
            )
            .expect("writing to String");
            // Enable the radial track background only when a color is set.
            if let Some([r, g, b]) = radial.bar_background {
                writeln!(
                    yaml,
                    "{prop}DRAW_BAR_BACKGROUND: true\n{prop}BAR_BACKGROUND_COLOR: \"{r}, {g}, {b}\""
                )
                .expect("writing to String");
            // Explicitly disable the radial track background otherwise.
            } else {
                writeln!(yaml, "{prop}DRAW_BAR_BACKGROUND: false").expect("writing to String");
            }
            writeln!(
                yaml,
                "{prop}SHOW_TEXT: {}\n{prop}SHOW_UNIT: {}",
                radial.show_text,
                item.show_unit()
            )
            .expect("writing to String");
            let [r, g, b] = radial.font_color.unwrap_or(item.color);
            let font_name = item.font().unwrap_or(MONITOR_FONT);
            writeln!(
                yaml,
                "{prop}FONT: {font_name}\n{prop}FONT_SIZE: {font}\n{prop}FONT_COLOR: \"{r}, {g}, {b}\""
            )
            .expect("writing to String");
            write_radial_extra(yaml, &prop, &radial);
            writeln!(yaml, "{prop}BACKGROUND_IMAGE: {BACKGROUND}").expect("writing to String");
        }
    }
}

/// Writes numeric range bounds and bar color properties for meter widgets.
/// - `yaml`: output buffer receiving the YAML properties.
/// - `indent`: leading whitespace prefix for each property line.
/// - `(min, max)`: minimum and maximum metric values.
/// - `[r, g, b]`: RGB color components for the meter bar.
fn meter_options(yaml: &mut String, indent: &str, (min, max): (f64, f64), [r, g, b]: Color) {
    writeln!(
        yaml,
        "{indent}MIN_VALUE: {min}\n{indent}MAX_VALUE: {max}\n{indent}BAR_COLOR: \"{r}, {g}, {b}\"",
    )
    .expect("writing to String");
}

/// Writes position and size properties for a rectangular widget.
/// - `yaml`: output buffer receiving the YAML properties.
/// - `indent`: leading whitespace prefix for each property line.
/// - `rect`: rectangle providing `X`, `Y`, `WIDTH`, and `HEIGHT`.
fn geometry(yaml: &mut String, indent: &str, rect: Rect) {
    writeln!(
        yaml,
        "{indent}X: {}\n{indent}Y: {}\n{indent}WIDTH: {}\n{indent}HEIGHT: {}",
        rect.position.x, rect.position.y, rect.size.width, rect.size.height
    )
    .expect("writing to String");
}

/// Writes font, color, background, and alignment properties for text widgets.
/// - `yaml`: output buffer receiving the YAML properties.
/// - `indent`: leading whitespace prefix for each property line.
/// - `font`: font family or name used to render the text.
/// - `size`: font size in points.
/// - `[r, g, b]`: RGB color components for the text.
/// - `alignment`: horizontal text alignment.
/// - `vertical`: vertical text alignment used to compute the anchor.
fn text_options(
    yaml: &mut String,
    indent: &str,
    font: &str,
    size: i32,
    [r, g, b]: Color,
    alignment: TextAlign,
    vertical: VerticalAlign,
) {
    let name = alignment.name();
    let anchor = text_anchor(alignment, vertical);
    writeln!(
        yaml,
        "{indent}FONT: {font}\n{indent}FONT_SIZE: {size}\n{indent}FONT_COLOR: \"{r}, {g}, {b}\"\n{indent}BACKGROUND_IMAGE: {BACKGROUND}\n{indent}ALIGN: {name}\n{indent}ANCHOR: {anchor}"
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
                let exported = export(&theme, directory.path(), None).unwrap();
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
        let error = export(&theme, directory.path(), None).unwrap_err();
        assert_eq!(
            error.to_string(),
            tr!(DuplicateExportMetric, item = theme.items[0].name())
        );
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);

        theme
            .apply_presentation(duplicate, Presentation::Bar)
            .unwrap();
        let exported = export(&theme, directory.path(), None).unwrap();
        let yaml = fs::read_to_string(exported.join("theme.yaml")).unwrap();
        assert_eq!(yaml.matches("      TEXT:\n").count(), 1);
        assert_eq!(yaml.matches("      GRAPH:\n").count(), 1);
    }

    #[test]
    fn checks_report_every_conflict_and_group_all_copies_of_a_metric() {
        let mut theme = Theme::default();
        assert!(issues(&theme).next().unwrap().elements.is_empty());

        let cpu = theme.place_metric(Metric::Cpu, Point { x: 80, y: 80 });
        let first = theme.duplicate_selection(&[cpu]).unwrap()[0];
        let second = theme.duplicate_selection(&[cpu]).unwrap()[0];
        let conflicts: Vec<_> = issues(&theme).map(|issue| issue.elements).collect();
        assert_eq!(
            conflicts,
            [
                vec![cpu, first, second],
                vec![cpu, first],
                vec![cpu, second],
                vec![first, second]
            ]
        );

        theme.remove(first);
        theme.apply_presentation(second, Presentation::Bar).unwrap();
        assert_eq!(
            issues(&theme)
                .map(|issue| issue.elements)
                .collect::<Vec<_>>(),
            [vec![cpu, second]]
        );
        theme.remove(second);
        assert!(issues(&theme).next().is_none());
    }

    #[test]
    fn reimport_keeps_cards_editable_and_the_original_wallpaper_intact() {
        let directory = tempfile::tempdir().unwrap();
        let mut theme = Theme::default();
        theme.change_profile(Profile::from_display("3.5", "landscape").unwrap());
        let wallpaper = Pixbuf::new(Colorspace::Rgb, false, 8, 500, 320).unwrap();
        wallpaper.fill(0x875429ff);
        let background_rect = Rect::new(-10, 0, 500, 320);
        theme.background = Some(Background::new(wallpaper, background_rect));
        let fan = theme.place_metric(Metric::GpuFan, Point { x: 110, y: 80 });
        theme.apply_presentation(fan, Presentation::Radial).unwrap();
        let cpu = theme.place_metric(Metric::Cpu, Point { x: 360, y: 260 });
        let item = theme.item_mut(cpu).unwrap();
        item.show_metric_label = false;
        item.show_background = false;

        let fan_rect = theme.rect(fan).unwrap();
        let point = Point {
            x: fan_rect.position.x + 3,
            y: fan_rect.position.y + 3,
        };
        let pixel = |exported: &Path, point: Point| {
            let file = File::open(exported.join(BACKGROUND)).unwrap();
            let mut reader = png::Decoder::new(BufReader::new(file)).read_info().unwrap();
            let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
            let image = reader.next_frame(&mut bytes).unwrap();
            assert_eq!(image.color_type, png::ColorType::Rgb);
            let offset = point.y as usize * image.line_size + point.x as usize * 3;
            <[u8; 3]>::try_from(&bytes[offset..offset + 3]).unwrap()
        };
        let exported = export(&theme, directory.path(), None).unwrap();
        assert_eq!(pixel(&exported, point), [22, 33, 50]);

        let mut restored = crate::theme_import::load(&exported).unwrap().theme;
        assert_eq!(restored.background.as_ref().unwrap().rect, background_rect);
        assert_eq!(restored.items.len(), 2);
        assert!(!restored.items[1].show_metric_label && !restored.items[1].show_background);
        assert_eq!(
            restored.items[1].metric_value_rect(Presentation::Value),
            restored.items[1].rect
        );
        let fan = restored.items[0].element();
        let mut moved = fan_rect;
        moved.position.x += 120;
        restored.move_element(fan, moved);
        let reexported = export(&restored, directory.path(), None).unwrap();
        let new_point = Point {
            x: point.x + 120,
            y: point.y,
        };
        assert_eq!(pixel(&reexported, point), [0x87, 0x54, 0x29]);
        assert_eq!(pixel(&reexported, new_point), [22, 33, 50]);

        restored.item_mut(fan).unwrap().show_background = false;
        let transparent = export(&restored, directory.path(), None).unwrap();
        assert_eq!(pixel(&transparent, new_point), [0x87, 0x54, 0x29]);
        let yaml_path = exported.join("theme.yaml");
        let yaml = fs::read_to_string(&yaml_path).unwrap();
        let edited_yaml = format!("# Edited outside the designer\n{yaml}");
        assert!(restore_editable_project(&edited_yaml, &exported).is_none());
        fs::write(&yaml_path, edited_yaml).unwrap();
        fs::remove_file(exported.join(BACKGROUND)).unwrap();
        let edited = crate::theme_import::load(&exported).unwrap().theme;
        assert!(!edited.items.is_empty());
        assert!(edited.items.iter().all(|item| item.imported.is_some()));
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

    #[test]
    fn opening_exported_theme_project_detaches_location_and_preserves_editable_export() {
        let directory = tempfile::tempdir().unwrap();
        let projects_dir = tempfile::tempdir().unwrap();
        let mut theme = Theme::default();
        theme.place_label("Original".into(), Point { x: 100, y: 100 });
        let exported = export(&theme, directory.path(), None).unwrap();
        let snapshot = exported.join(EDITABLE_PROJECT);
        assert!(is_exported_project(&snapshot));
        let original_yaml = fs::read_to_string(exported.join("theme.yaml")).unwrap();

        let mut opened = Project::open(&snapshot).unwrap();
        assert!(opened.path().is_none());
        opened.change(|theme| {
            let item = theme.items[0].element();
            theme.set_label_text(item, "Edited").unwrap();
        });
        let saved = opened.save(projects_dir.path()).unwrap().unwrap();
        assert!(saved.path.starts_with(projects_dir.path()));

        assert_eq!(
            fs::read_to_string(exported.join("theme.yaml")).unwrap(),
            original_yaml
        );
        let restored = restore_editable_project(&original_yaml, &exported)
            .unwrap()
            .theme;
        assert_eq!(restored.items[0].name(), "Original");
        assert!(restored.items[0].imported.is_none());
    }

    #[test]
    fn export_checks_reject_items_outside_visible_area_on_9_2_and_circular_screens() {
        let mut theme = Theme::default();
        theme.change_profile(Profile::from_display("9.2", "landscape").unwrap());
        let hidden = theme.place_label("Hidden".into(), Point { x: 200, y: 460 });
        assert_eq!(
            issues(&theme).map(|issue| issue.elements).collect::<Vec<_>>(),
            vec![vec![hidden]]
        );
        theme.move_element(hidden, Rect::new(150, 400, 100, 40));
        assert!(issues(&theme).next().is_none());

        let mut round = Theme::default();
        round.change_profile(Profile::from_display("2.1", "portrait").unwrap());
        let corner = round.place_label("Corner".into(), Point { x: 20, y: 20 });
        assert_eq!(
            issues(&round).map(|issue| issue.elements).collect::<Vec<_>>(),
            vec![vec![corner]]
        );
    }

    #[test]
    fn exports_and_round_trips_gpu_memory_used_as_text_only() {
        let directory = tempfile::tempdir().unwrap();
        let mut theme = Theme::default();
        theme.change_profile(Profile::from_display("5", "landscape").unwrap());
        let vram = theme.place_metric(Metric::GpuMemoryUsed, Point { x: 160, y: 120 });
        theme.place_metric(Metric::Gpu, Point { x: 420, y: 120 });

        assert!(theme.apply_presentation(vram, Presentation::Bar).is_err());
        assert!(theme.apply_presentation(vram, Presentation::Radial).is_err());
        assert!(
            theme
                .apply_presentation(vram, Presentation::History)
                .is_err()
        );

        let yaml = yaml(&theme);
        assert_eq!(yaml.matches("  GPU:\n").count(), 1);
        let gpu = yaml.split_once("  GPU:\n").unwrap().1;
        assert!(gpu.starts_with("    INTERVAL: 1\n"));
        assert!(gpu.contains("    MEMORY_USED:\n      TEXT:\n        SHOW: true"));

        let mut project = Project::imported(theme);
        let saved = project.save(directory.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap();
        assert!(reopened.theme.items.iter().any(|item| {
            item.content == Content::Metric(Metric::GpuMemoryUsed, Presentation::Value)
        }));
    }

    #[test]
    fn exports_using_project_name_and_avoids_overwriting_existing_folder() {
        let destination = tempfile::tempdir().unwrap();
        let mut theme = Theme::default();
        theme.place_label("Atelier".into(), Point { x: 100, y: 120 });

        let first = export(&theme, destination.path(), Some("Mon tableau")).unwrap();
        assert_eq!(first, destination.path().join("Mon tableau"));
        assert!(first.join("theme.yaml").is_file());
        assert!(first.join(BACKGROUND).is_file());
        assert!(first.join(EDITABLE_PROJECT).is_file());
        assert!(
            fs::read_to_string(first.join(EDITABLE_PROJECT))
                .unwrap()
                .contains("Nom=Mon tableau")
        );
        let reimported = crate::theme_import::load(&first).unwrap();
        assert_eq!(reimported.name.as_deref(), Some("Mon tableau"));

        let second = export(&theme, destination.path(), Some("Mon tableau")).unwrap();
        assert_eq!(second, destination.path().join("Mon tableau-2"));
        assert!(first.join("theme.yaml").is_file());
        assert!(second.join("theme.yaml").is_file());

        for bad in [None, Some(""), Some("../bad"), Some(".hidden")] {
            let exported = export(&theme, destination.path(), bad).unwrap();
            let dir_name = exported.file_name().unwrap().to_string_lossy();
            assert!(
                dir_name.starts_with("turing-design-"),
                "expected fallback name for {bad:?}, got {dir_name}"
            );
        }
    }

    #[test]
    fn exports_custom_font_and_explicit_size_for_native_label_and_metric() {
        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point { x: 120, y: 80 });
        theme.set_font(label, Some("roboto/Roboto-Bold.ttf")).unwrap();
        theme.set_font_size(label, Some(24)).unwrap();
        let cpu = theme.place_metric(Metric::Cpu, Point { x: 160, y: 200 });
        theme.set_font(cpu, Some("roboto/Roboto-Bold.ttf")).unwrap();
        theme.set_font_size(cpu, Some(24)).unwrap();

        let out = yaml(&theme);
        assert_eq!(out.matches("FONT: roboto/Roboto-Bold.ttf").count(), 3);
        assert!(out.contains("LABEL_0:\n    TEXT: 'Titre'"));
        let label_block = out.split_once("LABEL_0:").unwrap().1.split_once("LABEL_1:").unwrap().0;
        assert!(label_block.contains("FONT_SIZE: 24"));
        let cpu_block = out.split_once("  CPU:").unwrap().1;
        assert!(cpu_block.contains("FONT_SIZE: 24"));
    }

    #[test]
    fn exports_horizontal_and_vertical_text_anchors() {
        let mut theme = Theme::default();
        let label = theme.place_label("TopLeft".into(), Point { x: 100, y: 80 });
        theme.set_alignment(label, TextAlign::Left).unwrap();
        theme
            .set_vertical_alignment(label, VerticalAlign::Top)
            .unwrap();
        let cpu = theme.place_metric(Metric::Cpu, Point { x: 160, y: 200 });
        theme.set_alignment(cpu, TextAlign::Right).unwrap();
        theme
            .set_vertical_alignment(cpu, VerticalAlign::Bottom)
            .unwrap();
        let ram = theme.place_metric(Metric::Ram, Point { x: 160, y: 280 });
        theme.apply_presentation(ram, Presentation::Bar).unwrap();
        theme.set_alignment(ram, TextAlign::Left).unwrap();
        theme
            .set_vertical_alignment(ram, VerticalAlign::Bottom)
            .unwrap();

        let out = yaml(&theme);
        let label_block = out
            .split_once("LABEL_0:")
            .unwrap()
            .1
            .split_once("LABEL_1:")
            .unwrap()
            .0;
        assert!(label_block.contains("ALIGN: left\n"));
        assert!(label_block.contains("ANCHOR: lt\n"));
        let cpu_label_block = out
            .split_once("LABEL_1:")
            .unwrap()
            .1
            .split_once("LABEL_2:")
            .unwrap()
            .0;
        assert!(cpu_label_block.contains("ALIGN: right\n"));
        assert!(cpu_label_block.contains("ANCHOR: rb\n"));
        let ram_label_block = out
            .split_once("LABEL_2:")
            .unwrap()
            .1
            .split_once("STATS:")
            .unwrap()
            .0;
        assert!(ram_label_block.contains("ALIGN: left\n"));
        assert!(ram_label_block.contains("ANCHOR: lb\n"));
        let cpu_block = out.split_once("  CPU:").unwrap().1;
        assert!(cpu_block.contains("ALIGN: right\n"));
        assert!(cpu_block.contains("ANCHOR: rb\n"));
    }

    #[test]
    fn export_bakes_shapes_into_background_omits_from_yaml_and_restores_project() {
        use crate::theme::{Point, Shape, ShapeStyle};

        let destination = tempfile::tempdir().unwrap();
        let mut theme = Theme::default();
        theme.place_shape(
            Shape::Square,
            Point { x: 120, y: 120 },
            [255, 0, 0],
            ShapeStyle {
                filled: true,
                line_width: 3,
                ..ShapeStyle::default()
            },
        );
        theme.place_metric(Metric::Cpu, Point { x: 120, y: 120 });

        assert!(issues(&theme).next().is_none());
        let out_dir = export(&theme, destination.path(), Some("ShapesTheme")).unwrap();
        let yaml_text = fs::read_to_string(out_dir.join("theme.yaml")).unwrap();
        assert!(!yaml_text.contains("forme"));
        assert!(!yaml_text.contains("Square"));
        assert!(!yaml_text.contains("Carré"));

        let mut png_file = fs::File::open(out_dir.join(BACKGROUND)).unwrap();
        let mut surface = cairo::ImageSurface::create_from_png(&mut png_file).unwrap();
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap();
        let offset = 90usize * stride + 90usize * 4;
        let pixel = u32::from_ne_bytes(data[offset..offset + 4].try_into().unwrap()) & 0x00ff_ffff;
        assert_eq!(pixel, 0x00ff_0000);

        let restored = restore_editable_project(&yaml_text, &out_dir).unwrap();
        assert!(out_dir.join("preview.png").is_file());
        assert_eq!(restored.theme.items.len(), 2);
        assert_eq!(
            restored.theme.items[0].content,
            Content::Shape(
                Shape::Square,
                ShapeStyle {
                    filled: true,
                    line_width: 3,
                    ..ShapeStyle::default()
                }
            )
        );
    }

    #[test]
    fn exports_ping_at_stats_root_with_all_presentations() {
        let mut theme = Theme::default();
        theme.change_profile(Profile::from_display("5", "landscape").unwrap());
        theme.place_metric_with_style(
            Metric::Ping,
            Presentation::Value,
            Rect::new(20, 20, 120, 32),
            [56, 208, 255],
        );
        theme.place_metric_with_style(
            Metric::Ping,
            Presentation::Bar,
            Rect::new(20, 60, 120, 24),
            [56, 208, 255],
        );
        theme.place_metric_with_style(
            Metric::Ping,
            Presentation::Radial,
            Rect::new(20, 100, 100, 100),
            [56, 208, 255],
        );
        theme.place_metric_with_style(
            Metric::Ping,
            Presentation::History,
            Rect::new(150, 20, 180, 60),
            [56, 208, 255],
        );

        let out = yaml(&theme);
        assert!(!out.contains("  NET:\n"));
        let ping = out.split_once("  PING:\n").unwrap().1;
        assert!(ping.starts_with("    INTERVAL: 1\n"));
        assert!(ping.contains("\n    TEXT:\n      SHOW: true\n"));
        assert!(ping.contains("\n    GRAPH:\n      SHOW: true\n"));
        assert!(ping.contains("\n    RADIAL:\n      SHOW: true\n"));
        assert!(ping.contains("\n    LINE_GRAPH:\n      SHOW: true\n"));
        assert!(ping.contains("\n      ANGLE_STEPS: 10\n"));
    }

    #[test]
    fn swap_percent_only_supports_graphical_presentations() {
        let mut theme = Theme::default();
        let swap = theme.place_metric(Metric::SwapPercent, Point { x: 120, y: 100 });
        assert_eq!(
            theme.item(swap).unwrap().content,
            Content::Metric(Metric::SwapPercent, Presentation::Bar)
        );
        assert!(theme.apply_presentation(swap, Presentation::Value).is_err());
        theme.place_metric_with_style(
            Metric::SwapPercent,
            Presentation::Radial,
            Rect::new(40, 160, 100, 100),
            [129, 140, 248],
        );
        theme.place_metric_with_style(
            Metric::SwapPercent,
            Presentation::History,
            Rect::new(160, 160, 120, 60),
            [129, 140, 248],
        );

        let out = yaml(&theme);
        assert!(out.contains("    SWAP:\n      GRAPH:\n        SHOW: true"));
        assert!(out.contains("      RADIAL:\n        SHOW: true"));
        assert!(out.contains("      LINE_GRAPH:\n        SHOW: true"));
        assert!(!out.contains("PERCENT_TEXT"));
    }

    #[test]
    fn exports_custom_sensors_with_group_interval_and_valid_radial_and_history() {
        use crate::theme::{CustomSensor, ImportedStyle, RadialStyle};

        let mut theme = Theme::default();
        theme.change_profile(Profile::from_display("5", "landscape").unwrap());
        let radial = theme.place_custom_metric(
            CustomSensor {
                name: "MyPower".into(),
                presentation: Presentation::Radial,
                sample: "120 W".into(),
            },
            Point { x: 100, y: 100 },
        );
        if let Some(item) = theme.item_mut(radial) {
            item.options.interval = Some(5);
            item.options.radial = Some(RadialStyle {
                width: Some(10),
                angle_start: 135,
                angle_end: 45,
                angle_sep: 4,
                angle_steps: 12,
                clockwise: true,
                bar_background: Some([33, 46, 70]),
                show_text: true,
                font_color: Some([255, 255, 255]),
                ..RadialStyle::default()
            });
        }
        let history = theme.place_custom_metric(
            CustomSensor {
                name: "MyPower".into(),
                presentation: Presentation::History,
                sample: "120 W".into(),
            },
            Point { x: 350, y: 100 },
        );
        if let Some(item) = theme.item_mut(history) {
            item.imported = Some(ImportedStyle {
                axis_font: Some("roboto/Roboto-Bold.ttf".into()),
                ..ImportedStyle::default()
            });
        }

        let out = yaml(&theme);
        let custom = out.split_once("  CUSTOM:\n").unwrap().1;
        assert!(custom.starts_with("    INTERVAL: 5\n    MyPower:\n"));
        assert_eq!(custom.matches("INTERVAL:").count(), 1);

        let radial_block = custom
            .split_once("      RADIAL:\n")
            .unwrap()
            .1
            .split_once("      LINE_GRAPH:\n")
            .unwrap()
            .0;
        assert_eq!(radial_block.matches("        X:").count(), 1);
        assert_eq!(radial_block.matches("        Y:").count(), 1);
        assert_eq!(radial_block.matches("        WIDTH:").count(), 1);
        assert!(!radial_block.contains("HEIGHT:"));
        assert!(radial_block.contains("        ANGLE_STEPS: 12\n"));
        assert!(radial_block.contains("        DRAW_BAR_BACKGROUND: true\n"));
        assert!(radial_block.contains("        BAR_BACKGROUND_COLOR: \"33, 46, 70\"\n"));

        let hist_block = custom.split_once("      LINE_GRAPH:\n").unwrap().1;
        assert!(hist_block.contains("        AXIS_FONT: roboto/Roboto-Bold.ttf\n"));

        assert!(theme.set_custom_sensor_name(radial, "INTERVAL").is_err());
        if let Some(item) = theme.item_mut(radial)
            && let Content::CustomMetric(sensor) = &mut item.content
        {
            sensor.name = "INTERVAL".into();
        }
        assert!(issues(&theme).any(|issue| issue.elements == vec![radial]));
        let filtered = yaml(&theme);
        assert!(!filtered.contains("    INTERVAL:\n      RADIAL:"));
    }

    #[test]
    fn cpu_channel_interval_uses_explicit_interval_from_later_widget() {
        let mut theme = Theme::default();
        theme.place_metric(Metric::Cpu, Point { x: 100, y: 80 });
        let hist = theme.place_metric_with_style(
            Metric::Cpu,
            Presentation::History,
            Rect::new(40, 140, 200, 60),
            [56, 208, 255],
        );
        theme.item_mut(hist).unwrap().options.interval = Some(5);

        let out = yaml(&theme);
        assert!(out.contains("    PERCENTAGE:\n      INTERVAL: 5\n"));
    }

    #[test]
    fn clamps_radial_angle_steps_and_allows_gpu_fps_radial() {
        use crate::theme::RadialStyle;

        assert_eq!(clamped_angle_steps(0, 0), 1);
        assert_eq!(clamped_angle_steps(0, 20), 20);
        assert_eq!(clamped_angle_steps(10, 40), 35);
        assert_eq!(clamped_angle_steps(359, 5), 1);

        let mut theme = Theme::default();
        let fps = theme.place_metric(Metric::GpuFps, Point { x: 120, y: 120 });
        theme.apply_presentation(fps, Presentation::Radial).unwrap();
        theme.item_mut(fps).unwrap().options.radial = Some(RadialStyle {
            angle_sep: 20,
            angle_steps: 25,
            ..RadialStyle::default()
        });
        let out = yaml(&theme);
        assert!(out.contains("    FPS:\n      RADIAL:\n"));
        assert!(out.contains("        ANGLE_STEPS: 17\n"));
    }

    #[test]
    fn exports_cpu_load_gpu_net_totals_uptime_seconds_and_weather() {
        let mut theme = Theme::default();
        theme.change_profile(Profile::from_display("5", "landscape").unwrap());
        let l1 = theme.place_metric(Metric::CpuLoad1, Point { x: 40, y: 20 });
        theme.item_mut(l1).unwrap().options.interval = Some(5);
        theme.place_metric(Metric::CpuLoad5, Point { x: 140, y: 20 });
        theme.place_metric(Metric::CpuLoad15, Point { x: 240, y: 20 });
        theme.place_metric(Metric::GpuMemoryTotal, Point { x: 40, y: 60 });
        let gfreq = theme.place_metric(Metric::GpuFrequency, Point { x: 160, y: 60 });
        assert!(theme.apply_presentation(gfreq, Presentation::Radial).is_err());
        theme.place_metric(Metric::EthernetDownloaded, Point { x: 40, y: 100 });
        theme.place_metric(Metric::EthernetUploaded, Point { x: 160, y: 100 });
        theme.place_metric(Metric::WifiDownloaded, Point { x: 40, y: 140 });
        theme.place_metric(Metric::WifiUploaded, Point { x: 160, y: 140 });
        theme.place_metric(Metric::UptimeSeconds, Point { x: 40, y: 180 });
        theme.place_metric(Metric::WeatherTemperature, Point { x: 40, y: 220 });
        theme.place_metric(Metric::WeatherTemperatureFelt, Point { x: 160, y: 220 });
        theme.place_metric(Metric::WeatherUpdateTime, Point { x: 280, y: 220 });
        theme.place_metric(Metric::WeatherHumidity, Point { x: 40, y: 260 });
        theme.place_metric(Metric::WeatherDescription, Point { x: 160, y: 260 });

        let out = yaml(&theme);
        assert!(out.contains("    LOAD:\n      INTERVAL: 5\n      FIFTEEN:\n"));
        let load_one = out.split_once("      ONE:\n").unwrap().1.split_once("  GPU:\n").unwrap().0;
        assert!(!load_one.contains("INTERVAL:"));
        assert!(out.contains("    MEMORY_TOTAL:\n      TEXT:\n        SHOW: true\n"));
        assert!(out.contains("    FREQUENCY:\n      TEXT:\n        SHOW: true\n"));
        assert!(out.contains("      DOWNLOADED:\n        TEXT:\n          SHOW: true\n"));
        assert!(out.contains("      UPLOADED:\n        TEXT:\n          SHOW: true\n"));
        assert!(out.contains("    SECONDS:\n      TEXT:\n        SHOW: true\n"));
        let weather = out.split_once("  WEATHER:\n").unwrap().1;
        assert!(weather.starts_with("    INTERVAL: 300\n"));
        assert!(weather.contains("    TEMPERATURE:\n"));
        assert!(weather.contains("    TEMPERATURE_FELT:\n"));
        assert!(weather.contains("    UPDATE_TIME:\n"));
        assert!(weather.contains("    HUMIDITY:\n"));
        assert!(weather.contains("    WEATHER_DESCRIPTION:\n"));
    }

    #[test]
    fn exports_theme_metadata_and_advanced_widget_options() {
        use crate::theme::{RadialDecoration, RadialStyle};

        let mut theme = Theme::default();
        theme.set_author(Some("O'Brien"));
        theme.set_rgb_led(Some([12, 34, 56]));
        let cpu = theme.place_metric(Metric::Cpu, Point { x: 80, y: 60 });
        theme.item_mut(cpu).unwrap().options.min_size = Some(4);
        let ram = theme.place_metric(Metric::Ram, Point { x: 80, y: 120 });
        theme.apply_presentation(ram, Presentation::Bar).unwrap();
        theme.item_mut(ram).unwrap().options.reverse_direction = Some(true);
        let gpu = theme.place_metric(Metric::Gpu, Point { x: 180, y: 180 });
        theme.apply_presentation(gpu, Presentation::Radial).unwrap();
        theme.item_mut(gpu).unwrap().options.radial = Some(RadialStyle {
            angle_steps: 12,
            angle_sep: 4,
            text_offset: [3, -2],
            custom_bbox: Some([2, 4, 70, 72]),
            bar_decoration: RadialDecoration::Ellipse,
            ..RadialStyle::default()
        });

        let out = yaml(&theme);
        assert!(out.starts_with("author: 'O''Brien'\ndisplay:\n"));
        assert!(out.contains("  DISPLAY_RGB_LED: \"12, 34, 56\"\n"));
        assert!(out.contains("        MIN_SIZE: 4\n"));
        assert!(out.contains("        REVERSE_DIRECTION: true\n"));
        assert!(out.contains("        TEXT_OFFSET: [3, -2]\n"));
        assert!(out.contains("        CUSTOM_BBOX: [2, 4, 70, 72]\n"));
        assert!(out.contains("        BAR_DECORATION: \"Ellipse\"\n"));
    }
}
