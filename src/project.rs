use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::i18n::tr;
use crate::theme::{
    Background, Content, HistoryStyle, IMAGE_SIZE, ImportedStyle, Item, Metric, Presentation,
    Profile, RadialStyle, Rect, TextAlign, Theme, VerticalAlign, valid_label,
};

pub const EXTENSION: &str = "turing-project";
const VERSION: i32 = 1;
// Includes a 1920 × 1920 RGBA PNG encoded in base64, plus the layer data.
const MAX_MIB: usize = 24;
const MAX_BYTES: usize = MAX_MIB * 1024 * 1024;
const UNDO_STEPS: usize = 50;
const PROJECT_GROUP: &str = "Projet";
const PROJECT_NAME_KEY: &str = "Nom";
const IMAGE_GROUP: &str = "Fond";
const GROUP_NAMES_GROUP: &str = "Noms des groupes";
const ITEM_GROUP_KEY: &str = "Groupe";
const LAYER_NAME_KEY: &str = "Nom";
const ASPECT_KEY: &str = "Proportions verrouillées";
const SHOW_BACKGROUND_KEY: &str = "Fond visible";
const SHOW_LABEL_KEY: &str = "Libellé visible";
const VERTICAL_ALIGN_KEY: &str = "Alignement vertical";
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

pub fn sha256(bytes: &[u8]) -> glib::GString {
    glib::compute_checksum_for_data(glib::ChecksumType::Sha256, bytes)
        .expect("GLib supports SHA-256")
}

struct Location {
    path: PathBuf,
    etag: Option<glib::GString>,
    contents: glib::GString,
}

#[derive(Default)]
pub struct Project {
    pub theme: Theme,
    name: Option<String>,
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

    pub fn name(&self) -> Option<String> {
        self.name.clone().or_else(|| {
            self.path()
                .and_then(Path::file_stem)
                .map(|stem| stem.to_string_lossy().into_owned())
        })
    }

    pub fn set_name(&mut self, name: Option<String>) {
        self.name = name.and_then(|raw| validate_project_name(&raw).ok());
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn rename(&mut self, directory: &Path, new_name: &str) -> io::Result<PathBuf> {
        let clean = validate_project_name(new_name)?;
        if self.location.is_some() {
            let (old_path, old_contents, target) = {
                let location = self.location.as_ref().expect("location checked above");
                let parent = location
                    .path
                    .parent()
                    .ok_or_else(|| invalid(tr!(ProjectFolderMissing)))?;
                (
                    location.path.clone(),
                    location.contents.clone(),
                    parent.join(format!("{clean}.{EXTENSION}")),
                )
            };
            if target == old_path && !self.dirty && self.name.as_deref() == Some(clean.as_str()) {
                return Ok(target);
            }
            if target != old_path && fs::symlink_metadata(&target).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    tr!(ProjectNameExists),
                ));
            }
            let previous_name = self.name.replace(clean.clone());
            let contents = match self.encode() {
                Ok(contents) => contents,
                Err(error) => {
                    self.name = previous_name;
                    return Err(error);
                }
            };
            let etag = if target == old_path {
                let location = self.location.as_ref().expect("location checked above");
                match replace_existing(location, &contents) {
                    Ok(etag) => etag,
                    Err(error) => {
                        self.name = previous_name;
                        return Err(error);
                    }
                }
            } else {
                let etag = match write_atomic(&target, &contents) {
                    Ok(etag) => etag,
                    Err(error) => {
                        self.name = previous_name;
                        return Err(error);
                    }
                };
                if file_matches(&old_path, old_contents.as_bytes()) {
                    let _ = fs::remove_file(&old_path);
                }
                etag
            };
            let location = self.location.as_mut().expect("location checked above");
            location.path = target.clone();
            location.etag = etag;
            location.contents = contents;
            self.dirty = false;
            Ok(target)
        } else {
            fs::create_dir_all(directory)?;
            let target = directory.join(format!("{clean}.{EXTENSION}"));
            if fs::symlink_metadata(&target).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    tr!(ProjectNameExists),
                ));
            }
            let previous_name = self.name.replace(clean);
            let contents = match self.encode() {
                Ok(contents) => contents,
                Err(error) => {
                    self.name = previous_name;
                    return Err(error);
                }
            };
            let etag = match write_atomic(&target, &contents) {
                Ok(etag) => etag,
                Err(error) => {
                    self.name = previous_name;
                    return Err(error);
                }
            };
            self.location = Some(Location {
                path: target.clone(),
                etag,
                contents,
            });
            self.dirty = false;
            Ok(target)
        }
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        Self::open_with_checksum(path, None)
    }

    pub fn open_with_checksum(path: &Path, checksum: Option<&str>) -> io::Result<Self> {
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
        if checksum.is_some_and(|expected| sha256(&bytes[..actual]) != expected) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let text = std::str::from_utf8(&bytes[..actual]).map_err(io::Error::other)?;
        if text.contains('\0') {
            return Err(invalid(tr!(InvalidProjectFile)));
        }
        let mut project = Self::decode(text)?;
        let exported = crate::export::is_exported_project(&path);
        if project.name.is_none() && !exported {
            project.name = path
                .file_stem()
                .and_then(|stem| validate_project_name(&stem.to_string_lossy()).ok());
        }
        project.location = (!exported).then(|| Location {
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
        let mut copied = false;
        if self.location.is_some() {
            let contents = self.encode()?;
            let location = self.location.as_mut().expect("location checked above");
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
            let location = save_new(directory, contents)?;
            let path = location.path.clone();
            self.location = Some(location);
            self.dirty = false;
            return Ok(Some(Saved { path, copied }));
        }
        if let Some(name) = self.name.clone() {
            let contents = self.encode()?;
            fs::create_dir_all(directory)?;
            let target = directory.join(format!("{name}.{EXTENSION}"));
            if fs::symlink_metadata(&target).is_err() {
                match write_atomic(&target, &contents) {
                    Ok(etag) => {
                        self.location = Some(Location {
                            path: target.clone(),
                            etag,
                            contents,
                        });
                        self.dirty = false;
                        return Ok(Some(Saved {
                            path: target,
                            copied: false,
                        }));
                    }
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error),
                }
            }
            let location = save_new(directory, contents)?;
            let path = location.path.clone();
            self.location = Some(location);
            self.dirty = false;
            return Ok(Some(Saved { path, copied }));
        }
        fs::create_dir_all(directory)?;
        let mut temporary = tempfile::Builder::new()
            .prefix(".projet-")
            .tempfile_in(directory)?;
        let stem = temporary
            .path()
            .file_name()
            .expect("temporary project name")
            .to_string_lossy()
            .trim_start_matches('.')
            .to_owned();
        let target = directory.join(format!("{stem}.{EXTENSION}"));
        let previous_name = self.name.replace(stem);
        let contents = match self.encode() {
            Ok(contents) => contents,
            Err(error) => {
                self.name = previous_name;
                return Err(error);
            }
        };
        if let Err(error) = temporary
            .write_all(contents.as_bytes())
            .and_then(|()| temporary.as_file().sync_all())
        {
            self.name = previous_name;
            return Err(error);
        }
        if let Err(error) = temporary.persist_noclobber(&target) {
            self.name = previous_name;
            return Err(error.error);
        }
        let etag = query_etag(&target);
        self.location = Some(Location {
            path: target.clone(),
            etag,
            contents,
        });
        self.dirty = false;
        Ok(Some(Saved {
            path: target,
            copied: false,
        }))
    }

    pub fn encode(&mut self) -> io::Result<glib::GString> {
        let file = glib::KeyFile::new();
        file.set_integer(PROJECT_GROUP, "Version", VERSION);
        if let Some(name) = &self.name {
            file.set_string(PROJECT_GROUP, PROJECT_NAME_KEY, name);
        }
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
        for (group, name) in self.theme.named_groups() {
            file.set_string(GROUP_NAMES_GROUP, &group.to_string(), name);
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
            if let Some(name) = &background.custom_name {
                file.set_string(IMAGE_GROUP, LAYER_NAME_KEY, name);
            }
            if !background.aspect_locked {
                file.set_boolean(IMAGE_GROUP, ASPECT_KEY, false);
            }
        } else {
            self.encoded_background = None;
        }
        for (index, item) in self.theme.items.iter().enumerate() {
            let group = format!("Calque {index}");
            write_rect(&file, &group, item.rect);
            if let Some(name) = &item.custom_name {
                file.set_string(&group, LAYER_NAME_KEY, name);
            }
            if let Some(id) = item.group {
                file.set_integer(&group, ITEM_GROUP_KEY, id);
            }
            if item.aspect_locked {
                file.set_boolean(&group, ASPECT_KEY, true);
            }
            if !item.show_background {
                file.set_boolean(&group, SHOW_BACKGROUND_KEY, false);
            }
            if !item.show_metric_label {
                file.set_boolean(&group, SHOW_LABEL_KEY, false);
            }
            let [r, g, b] = item.color;
            file.set_value(&group, "Couleur", &format!("{r};{g};{b};"));
            if let Some(style) = &item.imported {
                file.set_boolean(&group, "Importé", true);
                if let Some(font) = item.font_size.or(style.font_size) {
                    file.set_integer(&group, "Police", font);
                }
                if let Some((min, max)) = style.range {
                    file.set_double(&group, "Minimum", min);
                    file.set_double(&group, "Maximum", max);
                }
                if let Some([r, g, b]) = style.background {
                    file.set_value(&group, "Fond importé", &format!("{r};{g};{b};"));
                }
                file.set_string(&group, "Alignement", item.alignment().name());
                let vertical = item.vertical_alignment();
                if vertical != VerticalAlign::Middle {
                    file.set_string(&group, VERTICAL_ALIGN_KEY, vertical.name());
                }
                if let Some(interval) = style.interval {
                    file.set_integer(&group, "Intervalle", interval);
                }
                if let Some(format) = &style.format {
                    file.set_string(&group, "Format", format);
                }
                if let Some(show_unit) = style.show_unit {
                    file.set_boolean(&group, "Unité visible", show_unit);
                }
                if let Some(font) = item.font() {
                    file.set_string(&group, "Police fichier", font);
                }
                if let Some(axis_font) = &style.axis_font {
                    file.set_string(&group, "Police des axes fichier", axis_font);
                }
                if let Some(radial) = style.radial {
                    file.set_integer(&group, "Angle début", radial.angle_start);
                    file.set_integer(&group, "Angle fin", radial.angle_end);
                    file.set_integer(&group, "Séparation radiale", radial.angle_sep);
                    file.set_boolean(&group, "Sens horaire", radial.clockwise);
                    file.set_boolean(&group, "Texte radial", radial.show_text);
                    if let Some(width) = radial.width {
                        file.set_integer(&group, "Épaisseur radiale", width);
                    }
                    if let Some([r, g, b]) = radial.bar_background {
                        file.set_value(&group, "Fond radial", &format!("{r};{g};{b};"));
                    }
                    if let Some([r, g, b]) = radial.font_color {
                        file.set_value(&group, "Couleur texte radial", &format!("{r};{g};{b};"));
                    }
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
            } else {
                if let Some(font) = &item.font {
                    file.set_string(&group, "Police fichier", font);
                }
                if let Some(size) = item.font_size {
                    file.set_integer(&group, "Police", size);
                }
                if let Some(alignment) = item.alignment {
                    file.set_string(&group, "Alignement", alignment.name());
                }
                if let Some(vertical) = item.vertical_alignment {
                    file.set_string(&group, VERTICAL_ALIGN_KEY, vertical.name());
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
        let name = if file
            .has_key(PROJECT_GROUP, PROJECT_NAME_KEY)
            .map_err(io::Error::other)?
        {
            let raw = file
                .string(PROJECT_GROUP, PROJECT_NAME_KEY)
                .map_err(io::Error::other)?;
            Some(validate_project_name(&raw)?)
        } else {
            None
        };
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
            background.custom_name = read_layer_name(&file, IMAGE_GROUP, LAYER_NAME_KEY)?;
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
                let show_unit = file.has_key(&group, "Unité visible").map_err(io::Error::other)?
                    .then(|| file.boolean(&group, "Unité visible").map_err(io::Error::other))
                    .transpose()?;
                let font = file.has_key(&group, "Police fichier").map_err(io::Error::other)?
                    .then(|| file.string(&group, "Police fichier").map_err(io::Error::other).map(String::from))
                    .transpose()?;
                let axis_font = file.has_key(&group, "Police des axes fichier").map_err(io::Error::other)?
                    .then(|| file.string(&group, "Police des axes fichier").map_err(io::Error::other).map(String::from))
                    .transpose()?;
                let radial = if file.has_key(&group, "Angle début").map_err(io::Error::other)? {
                    let width = file.has_key(&group, "Épaisseur radiale").map_err(io::Error::other)?
                        .then(|| integer(&file, &group, "Épaisseur radiale"))
                        .transpose()?;
                    let bar_background = file.has_key(&group, "Fond radial").map_err(io::Error::other)?
                        .then(|| read_color(&file, &group, "Fond radial"))
                        .transpose()?;
                    let font_color = file.has_key(&group, "Couleur texte radial").map_err(io::Error::other)?
                        .then(|| read_color(&file, &group, "Couleur texte radial"))
                        .transpose()?;
                    Some(RadialStyle {
                        width,
                        angle_start: integer(&file, &group, "Angle début")?,
                        angle_end: integer(&file, &group, "Angle fin")?,
                        angle_sep: integer(&file, &group, "Séparation radiale")?,
                        clockwise: file.boolean(&group, "Sens horaire").unwrap_or(true),
                        bar_background,
                        show_text: file.boolean(&group, "Texte radial").unwrap_or(true),
                        font_color,
                    })
                } else {
                    None
                };
                let alignment = file
                    .string(&group, "Alignement")
                    .ok()
                    .map_or(TextAlign::Center, |name| TextAlign::from_name(&name));
                let vertical_alignment = file
                    .string(&group, VERTICAL_ALIGN_KEY)
                    .ok()
                    .map_or(VerticalAlign::Middle, |name| VerticalAlign::from_name(&name));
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
                    vertical_alignment,
                    show_unit,
                    font,
                    axis_font,
                    radial,
                })
            } else {
                None
            };
            let (font, font_size, alignment, vertical_alignment) = if imported.is_none() {
                let font = file
                    .has_key(&group, "Police fichier")
                    .map_err(io::Error::other)?
                    .then(|| {
                        file.string(&group, "Police fichier")
                            .map_err(io::Error::other)
                            .map(String::from)
                    })
                    .transpose()?;
                let font_size = if file.has_key(&group, "Police").map_err(io::Error::other)? {
                    Some(integer(&file, &group, "Police")?)
                } else {
                    None
                };
                let alignment = file
                    .string(&group, "Alignement")
                    .ok()
                    .map(|name| TextAlign::from_name(&name));
                let vertical_alignment = file
                    .string(&group, VERTICAL_ALIGN_KEY)
                    .ok()
                    .map(|name| VerticalAlign::from_name(&name));
                (font, font_size, alignment, vertical_alignment)
            } else {
                (None, None, None, None)
            };
            let mut item = Item::from_layer(content, read_rect(&file, &group)?, color, imported);
            item.font = font;
            item.font_size = font_size;
            item.alignment = alignment;
            item.vertical_alignment = vertical_alignment;
            item.custom_name = read_layer_name(&file, &group, LAYER_NAME_KEY)?;
            item.aspect_locked = read_aspect_lock(&file, &group)?.unwrap_or(false);
            item.show_background = file.boolean(&group, SHOW_BACKGROUND_KEY).unwrap_or(true);
            item.show_metric_label = file.boolean(&group, SHOW_LABEL_KEY).unwrap_or(true);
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
        if file.has_group(GROUP_NAMES_GROUP) {
            let mut names = BTreeMap::new();
            for key in file.keys(GROUP_NAMES_GROUP).map_err(io::Error::other)? {
                let id = key
                    .parse::<i32>()
                    .ok()
                    .filter(|&id| id > 0)
                    .ok_or_else(|| invalid(tr!(InvalidGroupId)))?;
                if let Some(name) = read_layer_name(&file, GROUP_NAMES_GROUP, &key)? {
                    names.insert(id, name);
                }
            }
            theme.restore_group_names(names);
        }
        Ok(Self {
            theme,
            name,
            encoded_background,
            ..Self::default()
        })
    }
}

fn read_layer_name(file: &glib::KeyFile, group: &str, key: &str) -> io::Result<Option<String>> {
    if !file.has_key(group, key).map_err(io::Error::other)? {
        return Ok(None);
    }
    let name = file.string(group, key).map_err(io::Error::other)?;
    if !valid_label(&name) {
        return Err(invalid(tr!(LayerNameLength)));
    }
    Ok(Some(name.into()))
}

fn read_aspect_lock(file: &glib::KeyFile, group: &str) -> io::Result<Option<bool>> {
    file.has_key(group, ASPECT_KEY)
        .map_err(io::Error::other)?
        .then(|| file.boolean(group, ASPECT_KEY).map_err(io::Error::other))
        .transpose()
}

fn file_matches(path: &Path, expected: &[u8]) -> bool {
    let mut current = Vec::new();
    File::open(path)
        .and_then(|file| file.take(expected.len() as u64 + 1).read_to_end(&mut current))
        .is_ok()
        && current == expected
}

fn write_atomic(target: &Path, contents: &str) -> io::Result<Option<glib::GString>> {
    let parent = target
        .parent()
        .ok_or_else(|| invalid(tr!(ProjectFolderMissing)))?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".projet-")
        .tempfile_in(parent)?;
    temporary.write_all(contents.as_bytes())?;
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(target).map_err(|error| {
        if error.error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(io::ErrorKind::AlreadyExists, tr!(ProjectNameExists))
        } else {
            error.error
        }
    })?;
    Ok(query_etag(target))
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
    if !file_matches(&location.path, location.contents.as_bytes()) {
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

fn validate_project_name(raw: &str) -> io::Result<String> {
    let mut name = raw.trim();
    if let Some((stem, ext)) = name.rsplit_once('.')
        && ext.eq_ignore_ascii_case(EXTENSION)
    {
        name = stem.trim();
    }
    if name.is_empty() {
        return Err(invalid(tr!(ProjectNameEmpty)));
    }
    if name.chars().count() > 100 {
        return Err(invalid(tr!(ProjectNameTooLong)));
    }
    if name.starts_with('.')
        || name
            .chars()
            .any(|ch| matches!(ch, '/' | '\\') || ch.is_control())
    {
        return Err(invalid(tr!(ProjectNameInvalid)));
    }
    Ok(name.to_owned())
}

fn query_etag(path: &Path) -> Option<glib::GString> {
    gio::File::for_path(path)
        .query_info(
            "etag::value",
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        )
        .ok()
        .and_then(|info| info.etag())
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
    let etag = query_etag(&path);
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
        use crate::theme::{Layer, LayerDrop};

        let directory = tempfile::tempdir().unwrap();
        let mut project = Project::default();
        let [first, second, unrelated] = project
            .edit(|theme| {
                let [a, b, c] =
                    ["A", "B", "C"].map(|name| theme.place_label(name.into(), Point::default()));
                theme.group_selection(&[a, b])?;
                let group = theme.group_of(a).unwrap();
                assert!(theme.move_layer(Layer::Group(group), LayerDrop::Above(Layer::Item(c))));
                Ok::<_, &str>([theme.rect(a), theme.rect(b), theme.rect(c)])
            })
            .unwrap();
        let path = project.save(directory.path()).unwrap().unwrap().path;
        let mut loaded = Project::open(&path).unwrap();
        let [c, a, b] = loaded.theme.items.as_slice() else {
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
    fn custom_layer_names_survive_saving_without_changing_content() {
        use crate::theme::Layer;

        let directory = tempfile::tempdir().unwrap();
        let mut project = Project::default();
        let image = Pixbuf::new(Colorspace::Rgb, true, 8, 24, 24).unwrap();
        image.fill(0x465678ff);
        let screen = project.theme.profile.size();
        let rect = Rect::centered(
            Point {
                x: screen.width / 2,
                y: screen.height / 2,
            },
            Size::new(24, 24),
        );
        project.theme.background = Some(Background::new(image, rect));
        let label = project
            .theme
            .place_label("Texte affiché".into(), Point::default());
        let metric = project
            .theme
            .place_metric(Metric::Gpu, Point { x: 150, y: 120 });
        project.theme.group_selection(&[label, metric]).unwrap();
        let group = project.theme.group_of(metric).unwrap();
        for (layer, name) in [
            (Layer::Group(group), "Suivi système"),
            (Layer::Item(Element::Background), "Image d’origine"),
            (Layer::Item(label), "Titre Ω"),
            (Layer::Item(metric), "Carte graphique"),
        ] {
            project
                .edit(|theme| theme.rename_layer(layer, name))
                .unwrap();
        }
        assert!(project.undo());
        assert_eq!(project.theme.item(metric).unwrap().custom_name, None);
        project
            .edit(|theme| theme.rename_layer(Layer::Item(metric), "Carte graphique"))
            .unwrap();

        let saved = project.save(directory.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap().theme;
        assert_eq!(reopened.group_name(group), "Suivi système");
        let background = reopened.background.as_ref().unwrap();
        assert_eq!(background.layer_name(), "Image d’origine");
        assert_eq!(background.rect, rect);
        assert_eq!(reopened.items[0].name(), "Texte affiché");
        assert_eq!(reopened.items[0].layer_name(), "Titre Ω");
        assert_eq!(reopened.items[1].layer_name(), "Carte graphique");
        assert_eq!(
            reopened.items[1].content,
            Content::Metric(Metric::Gpu, Presentation::Value)
        );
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

    #[test]
    fn renaming_unsaved_and_saved_projects_updates_file_and_prevents_overwrite() {
        let directory = tempfile::tempdir().unwrap();
        let mut project = Project::default();
        assert_eq!(project.name(), None);

        let first = project
            .rename(directory.path(), "  Mon thème.turing-project  ")
            .unwrap();
        assert_eq!(first, directory.path().join("Mon thème.turing-project"));
        assert_eq!(project.name().as_deref(), Some("Mon thème"));
        assert!(
            fs::read_to_string(&first)
                .unwrap()
                .contains("Nom=Mon thème")
        );
        assert!(!project.is_dirty());
        assert!(first.is_file());

        // Same-name rename is a no-op.
        assert_eq!(project.rename(directory.path(), "Mon thème").unwrap(), first);

        // Editing then renaming flushes the edit, moves the file, and removes the old file.
        project.change(|theme| {
            theme.place_label("Atelier".into(), Point { x: 100, y: 120 });
        });
        let renamed = project.rename(directory.path(), "Tableau PC").unwrap();
        assert_eq!(renamed, directory.path().join("Tableau PC.turing-project"));
        assert_eq!(project.name().as_deref(), Some("Tableau PC"));
        assert!(
            fs::read_to_string(&renamed)
                .unwrap()
                .contains("Nom=Tableau PC")
        );
        assert!(!project.is_dirty());
        assert!(!first.exists());
        assert!(renamed.is_file());
        let reopened = Project::open(&renamed).unwrap();
        assert_eq!(reopened.name().as_deref(), Some("Tableau PC"));
        assert_eq!(reopened.theme.items.len(), 1);
        assert_eq!(reopened.theme.items[0].name(), "Atelier");

        // Copying the file under a different filename preserves the saved internal name.
        let copied_path = directory.path().join("copie.turing-project");
        fs::copy(&renamed, &copied_path).unwrap();
        let copied = Project::open(&copied_path).unwrap();
        assert_eq!(copied.name().as_deref(), Some("Tableau PC"));

        // Autosaving a fresh project writes its generated name inside [Projet].
        let mut fresh = Project::default();
        fresh.change(|theme| {
            theme.place_label("Auto".into(), Point { x: 80, y: 80 });
        });
        let auto_saved = fresh.save(directory.path()).unwrap().unwrap();
        let auto_name = fresh.name().unwrap();
        assert!(
            fs::read_to_string(&auto_saved.path)
                .unwrap()
                .contains(&format!("Nom={auto_name}"))
        );

        // Renaming over an existing project fails without clobbering either file.
        let mut other = Project::default();
        let existing = other.rename(directory.path(), "Autre").unwrap();
        let err = project.rename(directory.path(), "Autre").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(project.path(), Some(renamed.as_path()));
        assert!(renamed.is_file());
        assert!(existing.is_file());
        assert_eq!(Project::open(&renamed).unwrap().theme.items.len(), 1);
        assert!(Project::open(&existing).unwrap().theme.items.is_empty());

        // Invalid names are rejected without changing project path.
        let too_long = "a".repeat(101);
        for bad in [
            "",
            "   ",
            ".hidden",
            "a/b",
            "a\\b",
            "bad\nname",
            ".turing-project",
            too_long.as_str(),
        ] {
            let err = project.rename(directory.path(), bad).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData, "should reject {bad:?}");
            assert_eq!(project.path(), Some(renamed.as_path()));
        }
    }

    #[test]
    fn native_font_and_font_size_survive_saving_and_reopening() {
        let directory = tempfile::tempdir().unwrap();
        let mut project = Project::default();
        let (label, cpu) = project
            .edit(|theme| {
                let label = theme.place_label("Bonjour".into(), Point { x: 100, y: 80 });
                theme.set_font(label, Some("roboto/Roboto-Bold.ttf"))?;
                theme.set_font_size(label, Some(26))?;
                let cpu = theme.place_metric(Metric::Cpu, Point { x: 160, y: 200 });
                theme.set_font(cpu, Some("jetbrains-mono/JetBrainsMono-Italic.ttf"))?;
                theme.set_font_size(cpu, Some(20))?;
                Ok::<_, String>((label, cpu))
            })
            .unwrap();
        let saved = project.save(directory.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap();
        let rlabel = reopened.theme.item(label).unwrap();
        let rcpu = reopened.theme.item(cpu).unwrap();
        assert!(rlabel.imported.is_none());
        assert_eq!(rlabel.font(), Some("roboto/Roboto-Bold.ttf"));
        assert_eq!(rlabel.explicit_font_size(), Some(26));
        assert!(rcpu.imported.is_none());
        assert_eq!(rcpu.font(), Some("jetbrains-mono/JetBrainsMono-Italic.ttf"));
        assert_eq!(rcpu.explicit_font_size(), Some(20));
    }

    #[test]
    fn native_text_anchors_survive_saving_and_reopening() {
        let directory = tempfile::tempdir().unwrap();
        let mut project = Project::default();
        let label = project
            .edit(|theme| {
                let label = theme.place_label("Coin".into(), Point { x: 100, y: 80 });
                theme.set_alignment(label, TextAlign::Right)?;
                theme.set_vertical_alignment(label, VerticalAlign::Bottom)?;
                Ok::<_, String>(label)
            })
            .unwrap();
        let saved = project.save(directory.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap();
        let item = reopened.theme.item(label).unwrap();
        assert!(item.imported.is_none());
        assert_eq!(item.alignment(), TextAlign::Right);
        assert_eq!(item.vertical_alignment(), VerticalAlign::Bottom);
    }
}
