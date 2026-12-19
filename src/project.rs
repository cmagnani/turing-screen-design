use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::i18n::tr;
use crate::theme::{
    Background, Content, HistoryStyle, IMAGE_SIZE, ImportedStyle, Item, Metric, Presentation,
    Profile, Rect, TextAlign, Theme,
};

pub const EXTENSION: &str = "turing-project";
const VERSION: i32 = 1;
// Includes a 1920 × 1920 RGBA PNG encoded in base64, plus the layer data.
const MAX_MIB: usize = 24;
const MAX_BYTES: usize = MAX_MIB * 1024 * 1024;
const UNDO_STEPS: usize = 50;
const PROJECT_GROUP: &str = "Projet";
const IMAGE_GROUP: &str = "Fond";
const ITEM_GROUP_KEY: &str = "Groupe";
const ASPECT_KEY: &str = "Proportions verrouillées";
const UNLOCKED_GROUPS_KEY: &str = "Groupes aux proportions libres";

pub fn directory() -> PathBuf {
    glib::user_data_dir()
        .join("turing-screen-design")
        .join("projects")
}

pub fn is_project(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
}

struct Location {
    path: PathBuf,
    etag: Option<glib::GString>,
    contents: glib::GString,
}

#[derive(Default)]
pub struct Project {
    pub theme: Theme,
    history: VecDeque<Theme>,
    location: Option<Location>,
    dirty: bool,
    encoded_background: Option<(Pixbuf, glib::GString)>,
}

pub struct Saved {
    pub path: PathBuf,
    pub copied: bool,
}

impl Project {
    pub fn new(profile: Profile) -> Self {
        let mut project = Self::default();
        project.theme.profile = profile;
        project
    }

    pub fn imported(theme: Theme) -> Self {
        Self {
            theme,
            dirty: true,
            ..Self::default()
        }
    }

    pub fn change(&mut self, change: impl FnOnce(&mut Theme)) {
        let before = self.theme.clone();
        change(&mut self.theme);
        self.record(before);
    }

    pub fn edit<T, E>(&mut self, edit: impl FnOnce(&mut Theme) -> Result<T, E>) -> Result<T, E> {
        let before = self.theme.clone();
        match edit(&mut self.theme) {
            Ok(value) => {
                self.record(before);
                Ok(value)
            }
            Err(error) => {
                self.theme = before;
                Err(error)
            }
        }
    }

    pub fn record(&mut self, before: Theme) {
        if self.theme != before {
            if self.history.len() == UNDO_STEPS {
                self.history.pop_front();
            }
            self.history.push_back(before);
            self.dirty = true;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.history.pop_back() else {
            return false;
        };
        self.theme = previous;
        self.dirty = true;
        true
    }

    pub fn path(&self) -> Option<&Path> {
        self.location
            .as_ref()
            .map(|location| location.path.as_path())
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let path = path.canonicalize()?;
        if !path.is_file() {
            return Err(invalid(tr!(ProjectLocal)));
        }
        let file = gio::File::for_path(&path);
        let stream = file
            .read(gio::Cancellable::NONE)
            .map_err(io::Error::other)?;
        let info = stream
            .query_info("standard::size,etag::value", gio::Cancellable::NONE)
            .map_err(io::Error::other)?;
        let size = usize::try_from(info.size())
            .ok()
            .filter(|&size| size <= MAX_BYTES)
            .ok_or_else(|| invalid(tr!(ProjectFileLimit, MAX_MIB = MAX_MIB)))?;
        let mut bytes = vec![0; size + 1];
        let (actual, error) = stream
            .read_all(&mut bytes, gio::Cancellable::NONE)
            .map_err(io::Error::other)?;
        if let Some(error) = error {
            return Err(io::Error::other(error));
        }
        if actual != size {
            return Err(invalid(tr!(ProjectChangedDuringRead)));
        }
        let text = std::str::from_utf8(&bytes[..actual]).map_err(io::Error::other)?;
        if text.contains('\0') {
            return Err(invalid(tr!(InvalidProjectFile)));
        }
        let mut project = Self::decode(text)?;
        project.location = Some(Location {
            path,
            etag: info.etag(),
            contents: text.into(),
        });
        Ok(project)
    }

    pub fn save(&mut self, directory: &Path) -> io::Result<Option<Saved>> {
        if !self.dirty {
            return Ok(None);
        }
        let contents = self.encode()?;
        let mut copied = false;
        if let Some(location) = &mut self.location {
            if let Ok(new_etag) = replace_existing(location, &contents) {
                location.etag = new_etag;
                location.contents = contents;
                self.dirty = false;
                return Ok(Some(Saved {
                    path: location.path.clone(),
                    copied,
                }));
            }
            // Preserve a file that became unwritable or was changed by another editor.
            copied = true;
        }
        let location = save_new(directory, contents)?;
        let path = location.path.clone();
        self.location = Some(location);
        self.dirty = false;
        Ok(Some(Saved { path, copied }))
    }

    fn encode(&mut self) -> io::Result<glib::GString> {
        let file = glib::KeyFile::new();
        file.set_integer(PROJECT_GROUP, "Version", VERSION);
        file.set_string(PROJECT_GROUP, "Taille", self.theme.profile.diagonal());
        file.set_string(
            PROJECT_GROUP,
            "Orientation",
            self.theme.profile.orientation(),
        );
        let count =
            i32::try_from(self.theme.items.len()).map_err(|_| invalid(tr!(TooManyLayers)))?;
        file.set_integer(PROJECT_GROUP, "Calques", count);
        let unlocked = self
            .theme
            .unlocked_groups()
            .map(|id| format!("{id};"))
            .collect::<String>();
        if !unlocked.is_empty() {
            file.set_value(PROJECT_GROUP, UNLOCKED_GROUPS_KEY, &unlocked);
        }
        if let Some(background) = &self.theme.background {
            if self
                .encoded_background
                .as_ref()
                .is_none_or(|(image, _)| image != &background.image)
            {
                let png = encode_image(&background.image)?;
                self.encoded_background =
                    Some((background.image.clone(), glib::base64_encode(&png)));
            }
            if let Some((_, png)) = &self.encoded_background {
                file.set_string(IMAGE_GROUP, "PNG", png.as_str());
            }
            write_rect(&file, IMAGE_GROUP, background.rect);
            if !background.aspect_locked {
                file.set_boolean(IMAGE_GROUP, ASPECT_KEY, false);
            }
        } else {
            self.encoded_background = None;
        }
        for (index, item) in self.theme.items.iter().enumerate() {
            let group = format!("Calque {index}");
            write_rect(&file, &group, item.rect);
            if let Some(id) = item.group {
                file.set_integer(&group, ITEM_GROUP_KEY, id);
            }
            if item.aspect_locked {
                file.set_boolean(&group, ASPECT_KEY, true);
            }
            let [r, g, b] = item.color;
            file.set_value(&group, "Couleur", &format!("{r};{g};{b};"));
            if let Some(style) = &item.imported {
                file.set_boolean(&group, "Importé", true);
                if let Some(font) = style.font_size {
                    file.set_integer(&group, "Police", font);
                }
                if let Some((min, max)) = style.range {
                    file.set_double(&group, "Minimum", min);
                    file.set_double(&group, "Maximum", max);
                }
                if let Some([r, g, b]) = style.background {
                    file.set_value(&group, "Fond importé", &format!("{r};{g};{b};"));
                }
                file.set_string(&group, "Alignement", style.alignment.name());
                if let Some(interval) = style.interval {
                    file.set_integer(&group, "Intervalle", interval);
                }
                if let Some(format) = &style.format {
                    file.set_string(&group, "Format", format);
                }
                if let Some(history) = style.history {
                    file.set_integer(&group, "Historique", history.length);
                    file.set_boolean(&group, "Échelle automatique", history.autoscale);
                    file.set_integer(&group, "Police des axes", history.axis_font_size);
                    file.set_integer(&group, "Épaisseur du tracé", history.line_width);
                    if let Some([r, g, b]) = history.axis_color {
                        file.set_value(&group, "Axes", &format!("{r};{g};{b};"));
                    }
                }
            }
            match &item.content {
                Content::Label(text) => {
                    file.set_string(&group, "Type", "texte");
                    file.set_string(&group, "Texte", text);
                }
                Content::Metric(metric, presentation) => {
                    file.set_string(&group, "Type", "mesure");
                    file.set_string(&group, "Mesure", metric.project_key());
                    file.set_string(
                        &group,
                        "Style",
                        match presentation {
                            Presentation::Value => "valeur",
                            Presentation::Bar => "barre",
                            Presentation::Radial => "cercle",
                            Presentation::History => "courbe",
                        },
                    );
                }
            }
        }
        let data = file.to_data();
        if data.len() > MAX_BYTES {
            return Err(invalid(tr!(ProjectLimit, MAX_MIB = MAX_MIB)));
        }
        Ok(data)
    }

    fn decode(text: &str) -> io::Result<Self> {
        let file = glib::KeyFile::new();
        file.load_from_data(text, glib::KeyFileFlags::NONE)
            .map_err(io::Error::other)?;
        if integer(&file, PROJECT_GROUP, "Version")? != VERSION {
            return Err(invalid(tr!(UnsupportedProjectVersion)));
        }
        let diagonal = file
            .string(PROJECT_GROUP, "Taille")
            .map_err(io::Error::other)?;
        let orientation = file
            .string(PROJECT_GROUP, "Orientation")
            .map_err(io::Error::other)?;
        let profile = Profile::from_display(diagonal.as_str(), orientation.as_str())
            .ok_or_else(|| invalid(tr!(UnknownProfile)))?;
        let count = usize::try_from(integer(&file, PROJECT_GROUP, "Calques")?)
            .ok()
            .filter(|&count| count < file.groups().len())
            .ok_or_else(|| invalid(tr!(IncompleteLayers)))?;
        let mut encoded_background = None;
        let background = if file.has_group(IMAGE_GROUP) {
            let encoded = file.string(IMAGE_GROUP, "PNG").map_err(io::Error::other)?;
            let image = decode_image(encoded.as_str())?;
            encoded_background = Some((image.clone(), encoded));
            let mut background = Background::new(image, read_rect(&file, IMAGE_GROUP)?);
            background.aspect_locked = read_aspect_lock(&file, IMAGE_GROUP)?.unwrap_or(true);
            Some(background)
        } else {
            None
        };
        let mut layers = Vec::with_capacity(count);
        for index in 0..count {
            let group = format!("Calque {index}");
            let kind = file.string(&group, "Type").map_err(io::Error::other)?;
            let content = match kind.as_str() {
                "texte" => Content::Label(
                    file.string(&group, "Texte")
                        .map_err(io::Error::other)?
                        .into(),
                ),
                "mesure" => {
                    let label = file.string(&group, "Mesure").map_err(io::Error::other)?;
                    let metric = Metric::ALL
                        .into_iter()
                        .find(|metric| metric.project_key() == label.as_str())
                        .ok_or_else(|| invalid(tr!(UnknownMetric)))?;
                    let style = match file
                        .string(&group, "Style")
                        .map_err(io::Error::other)?
                        .as_str()
                    {
                        "valeur" => Presentation::Value,
                        "barre" => Presentation::Bar,
                        "cercle" => Presentation::Radial,
                        "courbe" => Presentation::History,
                        _ => return Err(invalid(tr!(UnknownMetricStyle))),
                    };
                    Content::Metric(metric, style)
                }
                _ => return Err(invalid(tr!(UnknownLayerType))),
            };
            let color = read_color(&file, &group, "Couleur")?;
            let imported = if file.has_key(&group, "Importé").map_err(io::Error::other)?
                && file.boolean(&group, "Importé").map_err(io::Error::other)?
            {
                let font_size = if file.has_key(&group, "Police").map_err(io::Error::other)? {
                    Some(integer(&file, &group, "Police")?)
                } else {
                    None
                };
                let range = if file.has_key(&group, "Minimum").map_err(io::Error::other)? {
                    Some((
                        file.double(&group, "Minimum").map_err(io::Error::other)?,
                        file.double(&group, "Maximum").map_err(io::Error::other)?,
                    ))
                } else {
                    None
                };
                let background = if file
                    .has_key(&group, "Fond importé")
                    .map_err(io::Error::other)?
                {
                    Some(read_color(&file, &group, "Fond importé")?)
                } else {
                    None
                };
                let interval = file
                    .integer(&group, "Intervalle")
                    .ok()
                    .filter(|&value| value > 0);
                let format = file.string(&group, "Format").ok().map(String::from);
                let alignment = file
                    .string(&group, "Alignement")
                    .ok()
                    .map_or(TextAlign::Center, |name| TextAlign::from_name(&name));
                let history = if file
                    .has_key(&group, "Historique")
                    .map_err(io::Error::other)?
                {
                    let axis_color = if file.has_key(&group, "Axes").map_err(io::Error::other)? {
                        Some(read_color(&file, &group, "Axes")?)
                    } else {
                        None
                    };
                    Some(HistoryStyle {
                        length: integer(&file, &group, "Historique")?.clamp(2, 10_000),
                        autoscale: file.boolean(&group, "Échelle automatique").unwrap_or(false),
                        axis_color,
                        axis_font_size: integer(&file, &group, "Police des axes")?.clamp(1, 128),
                        line_width: integer(&file, &group, "Épaisseur du tracé")?.clamp(1, 128),
                    })
                } else {
                    None
                };
                Some(ImportedStyle {
                    font_size,
                    range,
                    background,
                    history,
                    interval,
                    format,
                    alignment,
                })
            } else {
                None
            };
            let mut item = Item::from_layer(content, read_rect(&file, &group)?, color, imported);
            item.aspect_locked = read_aspect_lock(&file, &group)?.unwrap_or(false);
            if file
                .has_key(&group, ITEM_GROUP_KEY)
                .map_err(io::Error::other)?
            {
                let id = integer(&file, &group, ITEM_GROUP_KEY)?;
                if id < 1 {
                    return Err(invalid(tr!(InvalidGroupId)));
                }
                item.group = Some(id);
            }
            layers.push(item);
        }
        let mut theme = Theme::from_project(profile, background, layers).map_err(invalid)?;
        if file
            .has_key(PROJECT_GROUP, UNLOCKED_GROUPS_KEY)
            .map_err(io::Error::other)?
        {
            let groups = file
                .integer_list(PROJECT_GROUP, UNLOCKED_GROUPS_KEY)
                .map_err(io::Error::other)?;
            theme.restore_unlocked_groups(groups);
        }
        Ok(Self {
            theme,
            encoded_background,
            ..Self::default()
        })
    }
}

fn read_aspect_lock(file: &glib::KeyFile, group: &str) -> io::Result<Option<bool>> {
    file.has_key(group, ASPECT_KEY)
        .map_err(io::Error::other)?
        .then(|| file.boolean(group, ASPECT_KEY).map_err(io::Error::other))
        .transpose()
}

fn replace_existing(location: &Location, contents: &str) -> io::Result<Option<glib::GString>> {
    let parent = location
        .path
        .parent()
        .ok_or_else(|| invalid(tr!(ProjectFolderMissing)))?;
    let lock = File::open(parent)?;
    lock.try_lock().map_err(io::Error::other)?;
    let etag = location
        .etag
        .as_ref()
        .ok_or_else(|| invalid(tr!(UnknownFileVersion)))?;
    // Some local filesystems give consecutive writes the same modification time.
    let mut current = Vec::new();
    File::open(&location.path)?
        .take(location.contents.len() as u64 + 1)
        .read_to_end(&mut current)?;
    if current != location.contents.as_bytes() {
        return Err(invalid(tr!(ProjectChangedElsewhere)));
    }
    gio::File::for_path(&location.path)
        .replace_contents(
            contents.as_bytes(),
            Some(etag.as_str()),
            false,
            gio::FileCreateFlags::PRIVATE | gio::FileCreateFlags::REPLACE_DESTINATION,
            gio::Cancellable::NONE,
        )
        .map_err(io::Error::other)
}

fn save_new(directory: &Path, contents: glib::GString) -> io::Result<Location> {
    fs::create_dir_all(directory)?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".projet-")
        .tempfile_in(directory)?;
    let name = temporary
        .path()
        .file_name()
        .expect("temporary project name");
    let stem = name.to_string_lossy();
    let path = directory.join(format!("{}.{EXTENSION}", stem.trim_start_matches('.')));
    temporary.write_all(contents.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary
        .persist_noclobber(&path)
        .map_err(|error| error.error)?;
    let etag = gio::File::for_path(&path)
        .query_info(
            "etag::value",
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        .ok()
        .and_then(|info| info.etag());
    Ok(Location {
        path,
        etag,
        contents,
    })
}

fn write_rect(file: &glib::KeyFile, group: &str, rect: Rect) {
    file.set_integer(group, "X", rect.position.x);
    file.set_integer(group, "Y", rect.position.y);
    file.set_integer(group, "Largeur", rect.size.width);
    file.set_integer(group, "Hauteur", rect.size.height);
}

fn read_rect(file: &glib::KeyFile, group: &str) -> io::Result<Rect> {
    Ok(Rect::new(
        integer(file, group, "X")?,
        integer(file, group, "Y")?,
        integer(file, group, "Largeur")?,
        integer(file, group, "Hauteur")?,
    ))
}

fn read_color(file: &glib::KeyFile, group: &str, key: &str) -> io::Result<[u8; 3]> {
    let components = file.integer_list(group, key).map_err(io::Error::other)?;
    let [r, g, b] = components.as_slice() else {
        return Err(invalid(tr!(InvalidColor)));
    };
    let [Ok(r), Ok(g), Ok(b)] = [*r, *g, *b].map(u8::try_from) else {
        return Err(invalid(tr!(InvalidColor)));
    };
    Ok([r, g, b])
}

fn integer(file: &glib::KeyFile, group: &str, key: &str) -> io::Result<i32> {
    file.integer(group, key).map_err(io::Error::other)
}

fn encode_image(image: &Pixbuf) -> io::Result<Vec<u8>> {
    let width = image.width() as usize;
    let height = image.height() as usize;
    let channels = image.n_channels() as usize;
    let stride = image.rowstride() as usize;
    let source = image.read_pixel_bytes();
    let mut pixels = Vec::with_capacity(width * height * channels);
    for row in source.as_ref().chunks(stride) {
        pixels.extend_from_slice(&row[..width * channels]);
    }
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width as u32, height as u32);
    encoder.set_color(if image.has_alpha() {
        png::ColorType::Rgba
    } else {
        png::ColorType::Rgb
    });
    encoder
        .write_header()
        .map_err(io::Error::other)?
        .write_image_data(&pixels)
        .map_err(io::Error::other)?;
    Ok(png)
}

fn decode_image(encoded: &str) -> io::Result<Pixbuf> {
    let bytes = glib::base64_decode(encoded);
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits { bytes: MAX_BYTES });
    let mut reader = decoder.read_info().map_err(io::Error::other)?;
    let info = reader.info();
    if !(1..=IMAGE_SIZE as u32).contains(&info.width)
        || !(1..=IMAGE_SIZE as u32).contains(&info.height)
    {
        return Err(invalid(tr!(InvalidEmbeddedImageDimensions)));
    }
    if info.bit_depth != png::BitDepth::Eight
        || !matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba)
    {
        return Err(invalid(tr!(InvalidEmbeddedImagePng)));
    }
    let len = reader
        .output_buffer_size()
        .ok_or_else(|| invalid(tr!(EmbeddedImageTooLarge)))?;
    let mut pixels = vec![0; len];
    let frame = reader.next_frame(&mut pixels).map_err(io::Error::other)?;
    let stride = frame.line_size as i32;
    Ok(Pixbuf::from_bytes(
        &glib::Bytes::from_owned(pixels),
        Colorspace::Rgb,
        frame.color_type == png::ColorType::Rgba,
        8,
        frame.width as i32,
        frame.height as i32,
        stride,
    ))
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::gdk_pixbuf::Colorspace;

    use crate::theme::{Element, Point, Size};

    #[test]
    fn project_round_trips_a_radial_sensor() {
        let mut project = Project::default();
        project.change(|theme| {
            let item = theme.place_metric(Metric::GpuTemperature, Point { x: 120, y: 160 });
            theme
                .apply_presentation(item, Presentation::Radial)
                .unwrap();
        });
        let stored = project.encode().unwrap();
        let restored = Project::decode(&stored).unwrap();
        assert!(matches!(
            restored.theme.items[0].content,
            Content::Metric(Metric::GpuTemperature, Presentation::Radial)
        ));
        assert_eq!(restored.theme.items[0].rect, project.theme.items[0].rect);
    }

    #[test]
    fn project_restores_object_group_and_background_locks_independently() {
        let mut project = Project::default();
        let a = project.theme.place_label("A".into(), Point::default());
        let b = project.theme.place_label("B".into(), Point::default());
        let image = Pixbuf::new(Colorspace::Rgb, false, 8, 24, 24).unwrap();
        image.fill(0x3e3344ff);
        project.theme.background = Some(Background::new(image, Rect::new(0, 0, 24, 24)));
        project.theme.set_aspect_lock(&[Element::Background], false);
        project.theme.set_aspect_lock(&[a], true);
        project.theme.group_selection(&[a, b]).unwrap();
        assert_eq!(project.theme.aspect_lock(&[a, b]), Some(true));
        project.change(|theme| theme.set_aspect_lock(&[a, b], false));
        let stored = project.encode().unwrap();
        assert!(project.undo());
        assert_eq!(project.theme.aspect_lock(&[a, b]), Some(true));

        let mut restored = Project::decode(&stored).unwrap();
        let a = restored.theme.items[0].element();
        let b = restored.theme.items[1].element();
        assert_eq!(restored.theme.aspect_lock(&[a, b]), Some(false));
        assert_eq!(
            restored.theme.aspect_lock(&[Element::Background]),
            Some(false)
        );
        restored.theme.ungroup_selection(&[a]);
        assert_eq!(restored.theme.aspect_lock(&[a]), Some(true));
        assert_eq!(restored.theme.aspect_lock(&[b]), Some(false));
        restored.theme.group_selection(&[a, b]).unwrap();
        assert_eq!(restored.theme.aspect_lock(&[a, b]), Some(true));
    }

    #[test]
    fn duplicated_groups_with_metrics_reopen_and_undo_as_one_edit() {
        let mut project = Project::default();
        let cpu = project
            .theme
            .place_metric(Metric::Cpu, Point { x: 95, y: 70 });
        let label = project
            .theme
            .place_label("Titre".into(), Point { x: 220, y: 180 });
        project.theme.apply_color(cpu, [15, 20, 35]).unwrap();
        project.theme.group_selection(&[cpu, label]).unwrap();
        project.theme.set_aspect_lock(&[cpu, label], false);

        let copies = project
            .edit(|theme| theme.duplicate_selection(&[label, cpu]))
            .unwrap();
        assert_eq!(project.theme.aspect_lock(&copies), Some(false));
        assert_eq!(
            project.theme.rect(copies[0]),
            Some(Rect::new(187, 171, 86, 38))
        );
        assert_eq!(
            project.theme.rect(copies[1]),
            Some(Rect::new(29, 53, 152, 54))
        );
        assert_eq!(project.theme.items[2].color, [15, 20, 35]);
        let stored = project.encode().unwrap();
        let reopened = Project::decode(&stored).unwrap();
        let layers = &reopened.theme.items;
        assert_eq!(layers.len(), 4);
        assert_eq!(layers[0].content, layers[2].content);
        assert_eq!(layers[1].content, layers[3].content);
        assert_ne!(layers[0].group, layers[2].group);
        let reopened_group = [layers[2].element(), layers[3].element()];
        assert_eq!(reopened.theme.aspect_lock(&reopened_group), Some(false));
        assert!(project.undo());
        assert!(!project.can_undo());
        assert_eq!(project.theme.items.len(), 2);
        assert_eq!(project.theme.aspect_lock(&[cpu, label]), Some(false));
    }

    #[test]
    fn project_reopens_after_moving_it_with_the_background_embedded() {
        let directory = tempfile::tempdir().unwrap();
        let image = Pixbuf::new(Colorspace::Rgb, true, 8, 320, 480).unwrap();
        image.fill(0x125489d0);
        let background = Rect::new(0, 0, 320, 480);
        let mut project = Project::default();
        project.change(|theme| {
            theme.background = Some(Background::new(image, background));
            let label = theme.place_label("L’écran Ω".to_string(), Point { x: 120, y: 210 });
            theme.apply_color(label, [20, 200, 101]).unwrap();
        });
        let saved = project.save(directory.path()).unwrap().unwrap();
        let moved = directory.path().join("déplacé.turing-project");
        fs::rename(&saved.path, &moved).unwrap();
        let loaded = Project::open(&moved).unwrap();
        assert_eq!(loaded.path(), Some(moved.as_path()));
        assert!(!loaded.can_undo());
        assert_eq!(loaded.theme.items[0].name(), "L’écran Ω");
        assert_eq!(loaded.theme.items[0].color, [20, 200, 101]);
        let restored = loaded.theme.background.unwrap();
        assert_eq!(restored.rect, background);
        assert_eq!(
            restored.image.read_pixel_bytes().as_ref()[..4],
            [0x12, 0x54, 0x89, 0xd0]
        );
    }

    #[test]
    fn projects_keep_groups_after_reordering_saving_and_reopening() {
        let directory = tempfile::tempdir().unwrap();
        let mut project = Project::default();
        let [first, second, unrelated] = project
            .edit(|theme| {
                let [a, b, c] =
                    ["A", "B", "C"].map(|name| theme.place_label(name.into(), Point::default()));
                theme.group_selection(&[a, b])?;
                theme.reorder(a, c, true);
                Ok::<_, &str>([theme.rect(a), theme.rect(b), theme.rect(c)])
            })
            .unwrap();
        let path = project.save(directory.path()).unwrap().unwrap().path;
        let mut loaded = Project::open(&path).unwrap();
        let [b, c, a] = loaded.theme.items.as_slice() else {
            panic!("Trois objets attendus");
        };
        assert_eq!(b.name(), "B");
        assert_eq!(c.name(), "C");
        assert_eq!(a.name(), "A");
        assert_eq!(
            [Some(a.rect), Some(b.rect), Some(c.rect)],
            [first, second, unrelated]
        );
        let [a, b, c] = [a.element(), b.element(), c.element()];
        assert_eq!(loaded.theme.selection_unit(a), vec![b, a]);
        assert_eq!(loaded.theme.selection_unit(c), vec![c]);
        loaded.change(|theme| theme.ungroup_selection(&[a]));
        assert_eq!(loaded.theme.selection_unit(b), vec![b]);
        assert!(loaded.undo());
        assert_eq!(loaded.theme.selection_unit(b), vec![a, b]);
    }

    #[test]
    fn undo_restores_the_original_profile_and_records_only_completed_changes() {
        let mut project = Project::default();
        let cpu = project
            .edit(|theme| Ok::<_, ()>(theme.place_metric(Metric::Cpu, Point { x: 150, y: 90 })))
            .unwrap();
        let original = project.theme.rect(cpu).unwrap();
        let before = project.theme.clone();
        for x in [95, 107, 122] {
            project.theme.move_element(cpu, Rect::new(x, 100, 152, 54));
        }
        project.record(before);
        let moved = project.theme.rect(cpu).unwrap();
        project
            .change(|theme| theme.change_profile(Profile::from_display("5", "landscape").unwrap()));
        project
            .change(|theme| theme.change_profile(Profile::from_display("5", "landscape").unwrap()));
        assert_eq!(project.theme.profile.size(), Size::new(800, 480));
        assert!(project.undo());
        assert_eq!(project.theme.profile, Profile::default());
        assert_eq!(project.theme.rect(cpu), Some(moved));
        assert!(project.undo());
        assert_eq!(project.theme.rect(cpu), Some(original));
        assert!(project.undo());
        assert!(!project.can_undo());
        assert!(project.theme.is_empty());
    }

    #[test]
    fn a_concurrent_edit_is_kept_and_autosave_uses_a_copy() {
        let directory = tempfile::tempdir().unwrap();
        let mut first = Project::default();
        first.change(|theme| {
            theme.place_metric(Metric::Cpu, Point { x: 100, y: 100 });
        });
        let path = first.save(directory.path()).unwrap().unwrap().path;
        let mut second = Project::open(&path).unwrap();
        second
            .change(|theme| theme.change_profile(Profile::from_display("5", "portrait").unwrap()));
        let updated = second.save(directory.path()).unwrap().unwrap();
        assert_eq!(updated.path, path);

        first.change(|theme| {
            theme.change_profile(Profile::from_display("3.5", "landscape").unwrap())
        });
        let saved = first.save(directory.path()).unwrap().unwrap();
        assert!(saved.copied);
        assert_ne!(saved.path, path);
        assert_eq!(
            Project::open(&path).unwrap().theme.profile,
            Profile::from_display("5", "portrait").unwrap()
        );
        assert_eq!(
            Project::open(&saved.path).unwrap().theme.profile,
            Profile::from_display("3.5", "landscape").unwrap()
        );
    }
}
