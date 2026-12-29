use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use gtk::gdk_pixbuf::{Colorspace, Pixbuf};
use gtk::prelude::*;
use gtk::{gio, glib};

use crate::i18n::tr;
use crate::theme::{
    BackdropFill, Background, Content, CustomSensor, DEFAULT_SHAPE_LINE_WIDTH, HistoryStyle,
    IMAGE_SIZE, ImageAsset, ImportedStyle, Item, MAX_BLUR_RADIUS, MAX_CORNER_RADIUS,
    MAX_DIM_OPACITY, Metric, Presentation, Profile, RadialDecoration, RadialStyle, Rect, Shape,
    ShapeStyle, TextAlign, Theme, VerticalAlign, valid_label,
};

pub const EXTENSION: &str = "turing-project";
const VERSION: i32 = 1;
// Includes a 1920 × 1920 RGBA PNG background plus optional image layers encoded in base64.
const MAX_MIB: usize = 48;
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
const SHAPE_KEY: &str = "Forme";
const SHAPE_FILLED_KEY: &str = "Rempli";
const SHAPE_LINE_WIDTH_KEY: &str = "Épaisseur";
const SHAPE_ALPHA_KEY: &str = "Opacité";
const SHAPE_CORNER_RADIUS_KEY: &str = "Arrondi";
const BACKDROP_TYPE_KEY: &str = "Fond type";
const BACKDROP_COLOR1_KEY: &str = "Fond couleur 1";
const BACKDROP_COLOR2_KEY: &str = "Fond couleur 2";
const BACKDROP_ANGLE_KEY: &str = "Fond angle";
const BACKGROUND_DIM_KEY: &str = "Assombrissement";
const BACKGROUND_BLUR_KEY: &str = "Flou";
const VISIBLE_KEY: &str = "Visible";
const LOCKED_KEY: &str = "Verrouillé";
const METRIC_LABEL_TEXT_KEY: &str = "Texte libellé mesure";
const METRIC_LABEL_COLOR_KEY: &str = "Couleur libellé mesure";
const BLOCK_BG_COLOR_KEY: &str = "Couleur fond bloc";
const BAR_OUTLINE_KEY: &str = "Contour barre";
const BAR_TRACK_COLOR_KEY: &str = "Couleur piste barre";
const THEME_AUTHOR_KEY: &str = "Auteur";
const THEME_RGB_LED_KEY: &str = "LED RVB";
const MIN_SIZE_KEY: &str = "Largeur min texte";
const REVERSE_DIRECTION_KEY: &str = "Sens inversé";
const RADIAL_TEXT_OFFSET_KEY: &str = "Décalage texte radial";
const RADIAL_CUSTOM_BBOX_KEY: &str = "Recadrage radial";
const RADIAL_DECORATION_KEY: &str = "Décoration radiale";
const CLIPBOARD_PREFIX: &str = "TURING-DESIGN-CLIPBOARD-V1\n";

/// Returns the default directory where saved projects are stored.
pub fn directory() -> PathBuf {
    glib::user_data_dir()
        .join("turing-screen-design")
        .join("projects")
}

/// Reports whether `path` uses the project file extension.
/// - `path`: filesystem path to check.
pub fn is_project(path: &Path) -> bool {
    // Compare extensions case-insensitively so uppercase variants are accepted.
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
}

/// Computes the hexadecimal SHA-256 checksum of `bytes`.
/// - `bytes`: raw bytes to hash.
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
    redo_history: VecDeque<Theme>,
    location: Option<Location>,
    dirty: bool,
    encoded_background: Option<(Pixbuf, glib::GString)>,
    encoded_images: HashMap<String, glib::GString>,
}

pub struct Saved {
    pub path: PathBuf,
    pub copied: bool,
}

impl Project {
    /// Creates an empty project configured for the given screen profile.
    /// - `profile`: target screen profile for the new theme.
    pub fn new(profile: Profile) -> Self {
        let mut project = Self::default();
        project.theme.profile = profile;
        project
    }

    /// Wraps an imported `Theme` in an unsaved, dirty project.
    /// - `theme`: imported theme content to edit.
    pub fn imported(theme: Theme) -> Self {
        Self {
            theme,
            dirty: true,
            ..Self::default()
        }
    }

    /// Creates a clean project from an imported `Theme` and optional name.
    /// - `theme`: imported theme content to attach.
    /// - `name`: optional raw project name to validate and store.
    pub fn from_imported(theme: Theme, name: Option<String>) -> Self {
        let mut project = Self {
            theme,
            dirty: false,
            ..Self::default()
        };
        project.set_name(name);
        project
    }

    /// Applies a mutation to this project's theme and records it for undo.
    /// - `change`: closure that mutates the theme in place.
    pub fn change(&mut self, change: impl FnOnce(&mut Theme)) {
        let before = self.theme.clone();
        change(&mut self.theme);
        self.record(before);
    }

    /// Runs a fallible edit on this project's theme, rolling back on error.
    /// - `edit`: closure returning `Ok` to keep the change or `Err` to revert.
    pub fn edit<T, E>(&mut self, edit: impl FnOnce(&mut Theme) -> Result<T, E>) -> Result<T, E> {
        let before = self.theme.clone();
        match edit(&mut self.theme) {
            // Record the snapshot only when the edit succeeds.
            Ok(value) => {
                self.record(before);
                Ok(value)
            }
            // Restore the previous theme when the edit fails.
            Err(error) => {
                self.theme = before;
                Err(error)
            }
        }
    }

    /// Pushes `before` onto the undo stack if this project's theme changed.
    /// - `before`: theme snapshot captured before the mutation.
    pub fn record(&mut self, before: Theme) {
        // Ignore no-op edits so undo history only captures real changes.
        if self.theme != before {
            // Choice: cap undo history at `UNDO_STEPS` by dropping the oldest entry.
            if self.history.len() == UNDO_STEPS {
                self.history.pop_front();
            }
            self.history.push_back(before);
            self.redo_history.clear();
            self.dirty = true;
        }
    }

    /// Reports whether this project has a state available to undo.
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Reports whether this project has a state available to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo_history.is_empty()
    }

    /// Reverts this project's theme to the previous undo snapshot if available.
    pub fn undo(&mut self) -> bool {
        // Return early when there is no earlier state to restore.
        let Some(previous) = self.history.pop_back() else {
            return false;
        };
        // Choice: cap redo history at `UNDO_STEPS` by dropping the oldest entry.
        if self.redo_history.len() == UNDO_STEPS {
            self.redo_history.pop_front();
        }
        let current = std::mem::replace(&mut self.theme, previous);
        self.redo_history.push_back(current);
        self.dirty = true;
        true
    }

    /// Reapplies the next undone snapshot to this project's theme if available.
    pub fn redo(&mut self) -> bool {
        // Return early when there is no undone state to reapply.
        let Some(next) = self.redo_history.pop_back() else {
            return false;
        };
        // Choice: cap undo history at `UNDO_STEPS` by dropping the oldest entry.
        if self.history.len() == UNDO_STEPS {
            self.history.pop_front();
        }
        let current = std::mem::replace(&mut self.theme, next);
        self.history.push_back(current);
        self.dirty = true;
        true
    }

    /// Returns the saved file path of this project, if it has one.
    pub fn path(&self) -> Option<&Path> {
        self.location
            .as_ref()
            .map(|location| location.path.as_path())
    }

    /// Returns this project's explicit name, falling back to its file stem.
    pub fn name(&self) -> Option<String> {
        // Choice: derive the name from the saved file stem when no explicit name is set.
        self.name.clone().or_else(|| {
            self.path()
                .and_then(Path::file_stem)
                .map(|stem| stem.to_string_lossy().into_owned())
        })
    }

    /// Updates this project's name when the supplied value passes validation.
    /// - `name`: optional raw project name; invalid names are stored as `None`.
    pub fn set_name(&mut self, name: Option<String>) {
        self.name = name.and_then(|raw| validate_project_name(&raw).ok());
    }

    /// Reports whether this project has unsaved changes.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Reports whether this project can be saved right now.
    pub fn can_save(&self) -> bool {
        // Allow saving either dirty projects or new non-empty projects not yet on disk.
        self.dirty || (self.location.is_none() && !self.theme.is_empty())
    }

    /// Renames this project and writes it to disk under `new_name`.
    /// - `directory`: destination folder used when this project has not been saved yet.
    /// - `new_name`: requested project name before validation.
    pub fn rename(&mut self, directory: &Path, new_name: &str) -> io::Result<PathBuf> {
        let clean = validate_project_name(new_name)?;
        // Rename within the existing parent folder when already saved.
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
            // Skip disk writes when name, path, and clean state are unchanged.
            if target == old_path && !self.dirty && self.name.as_deref() == Some(clean.as_str()) {
                return Ok(target);
            }
            // Refuse to overwrite a different existing file at the target path.
            if target != old_path && fs::symlink_metadata(&target).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    tr!(ProjectNameExists),
                ));
            }
            let previous_name = self.name.replace(clean.clone());
            let contents = match self.encode() {
                // Keep the encoded payload to write to disk.
                Ok(contents) => contents,
                // Roll back the name so memory matches the last saved state.
                Err(error) => {
                    self.name = previous_name;
                    return Err(error);
                }
            };
            // Update the existing file directly when the target path did not change.
            let etag = if target == old_path {
                let location = self.location.as_ref().expect("location checked above");
                match replace_existing(location, &contents) {
                    // Keep the updated ETag reported after replacing the file.
                    Ok(etag) => etag,
                    // Roll back the name if replacing the existing file fails.
                    Err(error) => {
                        self.name = previous_name;
                        return Err(error);
                    }
                }
            // Write the renamed copy first and remove the old file if unchanged.
            } else {
                let etag = match write_atomic(&target, &contents) {
                    // Keep the ETag of the newly written file.
                    Ok(etag) => etag,
                    // Roll back the name if writing the new file fails.
                    Err(error) => {
                        self.name = previous_name;
                        return Err(error);
                    }
                };
                // Choice: delete the old file only if its bytes still match what we loaded.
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
        // Save an unsaved project into `directory` under the validated name.
        } else {
            fs::create_dir_all(directory)?;
            let target = directory.join(format!("{clean}.{EXTENSION}"));
            // Refuse to overwrite an existing file at the target path.
            if fs::symlink_metadata(&target).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    tr!(ProjectNameExists),
                ));
            }
            let previous_name = self.name.replace(clean);
            let contents = match self.encode() {
                // Keep the encoded payload to write to disk.
                Ok(contents) => contents,
                // Roll back the name when encoding fails.
                Err(error) => {
                    self.name = previous_name;
                    return Err(error);
                }
            };
            let etag = match write_atomic(&target, &contents) {
                // Keep the ETag of the newly written file.
                Ok(etag) => etag,
                // Roll back the name when writing fails.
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

    /// Saves this project as a new file in `directory` using `new_name`.
    /// - `directory`: destination folder where the new project file is created.
    /// - `new_name`: requested project name before validation.
    pub fn save_as(&mut self, directory: &Path, new_name: &str) -> io::Result<PathBuf> {
        let clean = validate_project_name(new_name)?;
        fs::create_dir_all(directory)?;
        let target = directory.join(format!("{clean}.{EXTENSION}"));
        // Refuse to overwrite an existing file at the target path.
        if fs::symlink_metadata(&target).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                tr!(ProjectNameExists),
            ));
        }
        let previous_name = self.name.replace(clean);
        let contents = match self.encode() {
            // Keep the encoded payload to write to disk.
            Ok(contents) => contents,
            // Restore the previous name when encoding fails.
            Err(error) => {
                self.name = previous_name;
                return Err(error);
            }
        };
        let etag = match write_atomic(&target, &contents) {
            // Keep the ETag of the newly created file.
            Ok(etag) => etag,
            // Restore the previous name when writing fails.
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

    /// Opens a project file from `path` without checking an expected checksum.
    /// - `path`: path to the project file on disk.
    pub fn open(path: &Path) -> io::Result<Self> {
        Self::open_with_checksum(path, None)
    }

    /// Opens a project file from `path`, optionally verifying its SHA-256 checksum.
    /// - `path`: path to the project file on disk.
    /// - `checksum`: optional expected hexadecimal SHA-256 digest.
    pub fn open_with_checksum(path: &Path, checksum: Option<&str>) -> io::Result<Self> {
        let path = path.canonicalize()?;
        // Reject directories, FIFOs, and other non-regular files.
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
        // Choice: enforce `MAX_BYTES` before allocating the read buffer.
        let size = usize::try_from(info.size())
            .ok()
            .filter(|&size| size <= MAX_BYTES)
            .ok_or_else(|| invalid(tr!(ProjectFileLimit, MAX_MIB = MAX_MIB)))?;
        // Choice: read one extra byte to detect if the file grew during reading.
        let mut bytes = vec![0; size + 1];
        let (actual, error) = stream
            .read_all(&mut bytes, gio::Cancellable::NONE)
            .map_err(io::Error::other)?;
        // Surface any GLib read error returned alongside partial byte counts.
        if let Some(error) = error {
            return Err(io::Error::other(error));
        }
        // Reject the file if its length changed while being read.
        if actual != size {
            return Err(invalid(tr!(ProjectChangedDuringRead)));
        }
        // Verify the expected SHA-256 checksum when provided.
        if checksum.is_some_and(|expected| sha256(&bytes[..actual]) != expected) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let text = std::str::from_utf8(&bytes[..actual]).map_err(io::Error::other)?;
        // Reject files containing embedded NUL bytes as invalid project data.
        if text.contains('\0') {
            return Err(invalid(tr!(InvalidProjectFile)));
        }
        let mut project = Self::decode(text)?;
        let exported = crate::export::is_exported_project(&path);
        // Infer a fallback name from the path when none is stored in the file.
        if project.name.is_none() {
            // Choice: exported projects live in named folders, so use the parent directory name.
            let inferred = if exported {
                path.parent().and_then(Path::file_name)
            // Use the file stem for regular project files.
            } else {
                path.file_stem()
            };
            project.name = inferred.and_then(|name| sanitize_name(&name.to_string_lossy()));
        }
        // Choice: do not bind exported projects to their export path so saving creates a local copy.
        project.location = (!exported).then(|| Location {
            path,
            etag: info.etag(),
            contents: text.into(),
        });
        Ok(project)
    }

    /// Saves this project to disk if needed, returning the saved path and copy status.
    /// - `directory`: destination folder used when creating a new file or fallback copy.
    pub fn save(&mut self, directory: &Path) -> io::Result<Option<Saved>> {
        // Skip writing when there are no unsaved changes or content to persist.
        if !self.can_save() {
            return Ok(None);
        }
        let mut copied = false;
        // Try overwriting the existing project file first when already saved.
        if self.location.is_some() {
            let contents = self.encode()?;
            let location = self.location.as_mut().expect("location checked above");
            // Finish immediately when the existing file is replaced cleanly.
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
        // Attempt to save an unsaved named project directly under its requested name.
        if let Some(name) = self.name.clone() {
            let contents = self.encode()?;
            fs::create_dir_all(directory)?;
            let target = directory.join(format!("{name}.{EXTENSION}"));
            // Only try the direct path if no file already exists there.
            if fs::symlink_metadata(&target).is_err() {
                match write_atomic(&target, &contents) {
                    // Record the new file location and mark the project clean.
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
                    // Fall back to a unique name if another file raced into place.
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    // Propagate unexpected write errors immediately.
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
        // Choice: allocate a unique hidden temp file to generate a collision-free name.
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
            // Keep the encoded payload to write to disk.
            Ok(contents) => contents,
            // Restore the previous name when encoding fails.
            Err(error) => {
                self.name = previous_name;
                return Err(error);
            }
        };
        // Restore the previous name if writing or syncing the temp file fails.
        if let Err(error) = temporary
            .write_all(contents.as_bytes())
            .and_then(|()| temporary.as_file().sync_all())
        {
            self.name = previous_name;
            return Err(error);
        }
        // Restore the previous name if persisting without overwrite fails.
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

    /// Serializes this project and caches encoded images into a key-file string.
    pub fn encode(&mut self) -> io::Result<glib::GString> {
        let file = glib::KeyFile::new();
        file.set_integer(PROJECT_GROUP, "Version", VERSION);
        // Store the explicit project name when present.
        if let Some(name) = &self.name {
            file.set_string(PROJECT_GROUP, PROJECT_NAME_KEY, name);
        }
        // Store the theme author metadata when present.
        if let Some(author) = &self.theme.author {
            file.set_string(PROJECT_GROUP, THEME_AUTHOR_KEY, author);
        }
        // Store the optional RGB LED color as a semicolon-separated triplet.
        if let Some([r, g, b]) = self.theme.rgb_led {
            file.set_value(PROJECT_GROUP, THEME_RGB_LED_KEY, &format!("{r};{g};{b};"));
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
        // Omit the unlocked groups key when no groups are unlocked.
        if !unlocked.is_empty() {
            file.set_value(PROJECT_GROUP, UNLOCKED_GROUPS_KEY, &unlocked);
        }
        for (group, name) in self.theme.named_groups() {
            file.set_string(GROUP_NAMES_GROUP, &group.to_string(), name);
        }
        // Omit the backdrop keys when using the default fill.
        if self.theme.backdrop != BackdropFill::default() {
            match self.theme.backdrop {
                // Serialize a solid color backdrop.
                BackdropFill::Solid([r, g, b]) => {
                    file.set_string(PROJECT_GROUP, BACKDROP_TYPE_KEY, "uni");
                    file.set_value(PROJECT_GROUP, BACKDROP_COLOR1_KEY, &format!("{r};{g};{b};"));
                }
                // Serialize a linear gradient backdrop with both endpoints and angle.
                BackdropFill::LinearGradient {
                    start: [r1, g1, b1],
                    end: [r2, g2, b2],
                    angle,
                } => {
                    file.set_string(PROJECT_GROUP, BACKDROP_TYPE_KEY, "lineaire");
                    file.set_value(
                        PROJECT_GROUP,
                        BACKDROP_COLOR1_KEY,
                        &format!("{r1};{g1};{b1};"),
                    );
                    file.set_value(
                        PROJECT_GROUP,
                        BACKDROP_COLOR2_KEY,
                        &format!("{r2};{g2};{b2};"),
                    );
                    file.set_integer(PROJECT_GROUP, BACKDROP_ANGLE_KEY, angle);
                }
                // Serialize a radial gradient backdrop with inner and outer colors.
                BackdropFill::RadialGradient {
                    inner: [r1, g1, b1],
                    outer: [r2, g2, b2],
                } => {
                    file.set_string(PROJECT_GROUP, BACKDROP_TYPE_KEY, "radial");
                    file.set_value(
                        PROJECT_GROUP,
                        BACKDROP_COLOR1_KEY,
                        &format!("{r1};{g1};{b1};"),
                    );
                    file.set_value(
                        PROJECT_GROUP,
                        BACKDROP_COLOR2_KEY,
                        &format!("{r2};{g2};{b2};"),
                    );
                }
            }
        }
        // Write background image data and properties when a background is set.
        if let Some(background) = &self.theme.background {
            // Reuse the cached base64 PNG unless the background pixbuf changed.
            if self
                .encoded_background
                .as_ref()
                .is_none_or(|(image, _)| image != &background.image)
            {
                let png = encode_image(&background.image)?;
                self.encoded_background =
                    Some((background.image.clone(), glib::base64_encode(&png)));
            }
            // Write the cached base64-encoded PNG data.
            if let Some((_, png)) = &self.encoded_background {
                file.set_string(IMAGE_GROUP, "PNG", png.as_str());
            }
            write_rect(&file, IMAGE_GROUP, background.rect);
            // Store the custom background layer name when present.
            if let Some(name) = &background.custom_name {
                file.set_string(IMAGE_GROUP, LAYER_NAME_KEY, name);
            }
            // Only persist aspect lock when disabled since `true` is the default.
            if !background.aspect_locked {
                file.set_boolean(IMAGE_GROUP, ASPECT_KEY, false);
            }
            // Only persist visibility when hidden since `true` is the default.
            if !background.visible {
                file.set_boolean(IMAGE_GROUP, VISIBLE_KEY, false);
            }
            // Only persist lock state when enabled since `false` is the default.
            if background.locked {
                file.set_boolean(IMAGE_GROUP, LOCKED_KEY, true);
            }
            // Only persist dimming opacity when non-zero.
            if background.dim_opacity > 0 {
                file.set_integer(
                    IMAGE_GROUP,
                    BACKGROUND_DIM_KEY,
                    i32::from(background.dim_opacity),
                );
            }
            // Only persist blur radius when non-zero.
            if background.blur_radius > 0 {
                file.set_integer(
                    IMAGE_GROUP,
                    BACKGROUND_BLUR_KEY,
                    i32::from(background.blur_radius),
                );
            }
        // Clear the cached background PNG when no background exists.
        } else {
            self.encoded_background = None;
        }
        for (index, item) in self.theme.items.iter().enumerate() {
            let group = format!("Calque {index}");
            write_item_group(&file, &group, item, &mut self.encoded_images)?;
        }
        let data = file.to_data();
        // Choice: reject serialized payloads larger than `MAX_BYTES`.
        if data.len() > MAX_BYTES {
            return Err(invalid(tr!(ProjectLimit, MAX_MIB = MAX_MIB)));
        }
        Ok(data)
    }

    /// Parses a key-file project string into a `Project` value.
    /// - `text`: UTF-8 contents of the project file.
    fn decode(text: &str) -> io::Result<Self> {
        let file = glib::KeyFile::new();
        file.load_from_data(text, glib::KeyFileFlags::NONE)
            .map_err(io::Error::other)?;
        // Reject project files created with an unsupported format version.
        if integer(&file, PROJECT_GROUP, "Version")? != VERSION {
            return Err(invalid(tr!(UnsupportedProjectVersion)));
        }
        // Validate the optional stored project name when the key exists.
        let name = if file
            .has_key(PROJECT_GROUP, PROJECT_NAME_KEY)
            .map_err(io::Error::other)?
        {
            let raw = file
                .string(PROJECT_GROUP, PROJECT_NAME_KEY)
                .map_err(io::Error::other)?;
            Some(validate_project_name(&raw)?)
        // Leave the name unset when the project file omits it.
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
        // Choice: ensure the declared layer count cannot exceed the available groups.
        let count = usize::try_from(integer(&file, PROJECT_GROUP, "Calques")?)
            .ok()
            .filter(|&count| count < file.groups().len())
            .ok_or_else(|| invalid(tr!(IncompleteLayers)))?;
        let mut encoded_background = None;
        // Decode the background image and properties when the image group exists.
        let background = if file.has_group(IMAGE_GROUP) {
            let encoded = file.string(IMAGE_GROUP, "PNG").map_err(io::Error::other)?;
            let image = decode_image(encoded.as_str())?;
            encoded_background = Some((image.clone(), encoded));
            let mut background = Background::new(image, read_rect(&file, IMAGE_GROUP)?);
            background.aspect_locked = read_aspect_lock(&file, IMAGE_GROUP)?.unwrap_or(true);
            background.visible = file.boolean(IMAGE_GROUP, VISIBLE_KEY).unwrap_or(true);
            background.locked = file.boolean(IMAGE_GROUP, LOCKED_KEY).unwrap_or(false);
            // Choice: default missing dimming to `0` and clamp into `0..=MAX_DIM_OPACITY`.
            background.dim_opacity = file
                .integer(IMAGE_GROUP, BACKGROUND_DIM_KEY)
                .ok()
                .map_or(0, |v| v.clamp(0, i32::from(MAX_DIM_OPACITY)) as u8);
            // Choice: default missing blur to `0` and clamp into `0..=MAX_BLUR_RADIUS`.
            background.blur_radius = file
                .integer(IMAGE_GROUP, BACKGROUND_BLUR_KEY)
                .ok()
                .map_or(0, |v| v.clamp(0, i32::from(MAX_BLUR_RADIUS)) as u8);
            background.custom_name = read_layer_name(&file, IMAGE_GROUP, LAYER_NAME_KEY)?;
            Some(background)
        // Omit the background when the image group is absent.
        } else {
            None
        };
        let mut layers = Vec::with_capacity(count);
        for index in 0..count {
            let group = format!("Calque {index}");
            layers.push(read_item_group(&file, &group)?);
        }
        let mut theme = Theme::from_project(profile, background, layers).map_err(invalid)?;
        // Restore the optional theme author when present and readable.
        if file
            .has_key(PROJECT_GROUP, THEME_AUTHOR_KEY)
            .unwrap_or(false)
            && let Ok(raw) = file.string(PROJECT_GROUP, THEME_AUTHOR_KEY)
        {
            theme.set_author(Some(raw.as_str()));
        }
        // Restore the optional RGB LED color when valid.
        if file
            .has_key(PROJECT_GROUP, THEME_RGB_LED_KEY)
            .unwrap_or(false)
            && let Ok(color) = read_color(&file, PROJECT_GROUP, THEME_RGB_LED_KEY)
        {
            theme.set_rgb_led(Some(color));
        }
        // Restore the backdrop fill when its type key is present.
        if file
            .has_key(PROJECT_GROUP, BACKDROP_TYPE_KEY)
            .unwrap_or(false)
            && let Ok(kind) = file.string(PROJECT_GROUP, BACKDROP_TYPE_KEY)
        {
            theme.backdrop = match kind.as_str() {
                // Decode a solid backdrop, falling back to default on missing color.
                "uni" => read_color(&file, PROJECT_GROUP, BACKDROP_COLOR1_KEY)
                    .map(BackdropFill::Solid)
                    .unwrap_or_default(),
                // Decode a linear gradient, defaulting angle to 90 degrees wrapped to `0..360`.
                "lineaire" => {
                    let start = read_color(&file, PROJECT_GROUP, BACKDROP_COLOR1_KEY)?;
                    let end = read_color(&file, PROJECT_GROUP, BACKDROP_COLOR2_KEY)?;
                    let angle = file
                        .integer(PROJECT_GROUP, BACKDROP_ANGLE_KEY)
                        .unwrap_or(90)
                        .rem_euclid(360);
                    BackdropFill::LinearGradient { start, end, angle }
                }
                // Decode a radial gradient from inner and outer colors.
                "radial" => {
                    let inner = read_color(&file, PROJECT_GROUP, BACKDROP_COLOR1_KEY)?;
                    let outer = read_color(&file, PROJECT_GROUP, BACKDROP_COLOR2_KEY)?;
                    BackdropFill::RadialGradient { inner, outer }
                }
                // Choice: fall back to the default backdrop for unrecognized type strings.
                _ => BackdropFill::default(),
            };
        }
        // Restore groups whose aspect ratio lock was disabled.
        if file
            .has_key(PROJECT_GROUP, UNLOCKED_GROUPS_KEY)
            .map_err(io::Error::other)?
        {
            let groups = file
                .integer_list(PROJECT_GROUP, UNLOCKED_GROUPS_KEY)
                .map_err(io::Error::other)?;
            theme.restore_unlocked_groups(groups);
        }
        // Restore custom names for groups with positive integer IDs.
        if file.has_group(GROUP_NAMES_GROUP) {
            let mut names = BTreeMap::new();
            for key in file.keys(GROUP_NAMES_GROUP).map_err(io::Error::other)? {
                let id = key
                    .parse::<i32>()
                    .ok()
                    // Reject non-positive group IDs as invalid.
                    .filter(|&id| id > 0)
                    .ok_or_else(|| invalid(tr!(InvalidGroupId)))?;
                // Store only non-empty validated group names.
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

/// Encodes a slice of canvas items into a prefixed key-file clipboard payload.
/// - `items`: items to serialize into the clipboard string.
pub fn encode_clipboard_items(items: &[Item]) -> io::Result<String> {
    let file = glib::KeyFile::new();
    // Reject item counts that do not fit in `i32` for the key-file integer field.
    let count = i32::try_from(items.len()).map_err(|_| invalid(tr!(TooManyLayers)))?;
    file.set_integer(PROJECT_GROUP, "Calques", count);
    // Choice: cache base64-encoded PNG data per image hash to avoid re-encoding shared assets.
    let mut cache = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        write_item_group(&file, &format!("Calque {index}"), item, &mut cache)?;
    }
    Ok(format!("{CLIPBOARD_PREFIX}{}", file.to_data()))
}

/// Decodes a prefixed key-file clipboard payload back into canvas items.
/// - `raw`: clipboard text starting with `CLIPBOARD_PREFIX`.
pub fn decode_clipboard_items(raw: &str) -> io::Result<Vec<Item>> {
    // Reject payloads missing the expected clipboard header prefix.
    let body = raw
        .strip_prefix(CLIPBOARD_PREFIX)
        .ok_or_else(|| invalid(tr!(InvalidProjectFile)))?;
    // Guard against oversized payloads and embedded NUL bytes before parsing.
    if body.len() > MAX_BYTES || body.contains('\0') {
        return Err(invalid(tr!(InvalidProjectFile)));
    }
    let file = glib::KeyFile::new();
    file.load_from_data(body, glib::KeyFileFlags::NONE)
        .map_err(io::Error::other)?;
    // Choice: require `count < file.groups().len()` so every declared layer fits beside the project group.
    let count = usize::try_from(integer(&file, PROJECT_GROUP, "Calques")?)
        .ok()
        .filter(|&count| count < file.groups().len())
        .ok_or_else(|| invalid(tr!(IncompleteLayers)))?;
    let mut items = Vec::with_capacity(count);
    for index in 0..count {
        items.push(read_item_group(&file, &format!("Calque {index}"))?);
    }
    Ok(items)
}

/// Writes a single canvas item and its style, options, and content to a key-file group.
/// - `file`: destination key file.
/// - `group`: INI group name for this item.
/// - `item`: canvas item to serialize.
/// - `encoded_images`: cache mapping image asset hashes to base64-encoded PNG strings.
fn write_item_group(
    file: &glib::KeyFile,
    group: &str,
    item: &Item,
    encoded_images: &mut HashMap<String, glib::GString>,
) -> io::Result<()> {
    write_rect(file, group, item.rect);
    // Persist optional custom layer name only when set.
    if let Some(name) = &item.custom_name {
        file.set_string(group, LAYER_NAME_KEY, name);
    }
    // Persist group identifier only when the item belongs to a group.
    if let Some(id) = item.group {
        file.set_integer(group, ITEM_GROUP_KEY, id);
    }
    // Choice: omit default boolean flags to keep serialized project files compact.
    if item.aspect_locked {
        file.set_boolean(group, ASPECT_KEY, true);
    }
    // Write visibility only when hidden because visible is the default.
    if !item.visible {
        file.set_boolean(group, VISIBLE_KEY, false);
    }
    // Write lock state only when locked because unlocked is the default.
    if item.locked {
        file.set_boolean(group, LOCKED_KEY, true);
    }
    // Write background flag only when disabled because showing it is the default.
    if !item.show_background {
        file.set_boolean(group, SHOW_BACKGROUND_KEY, false);
    }
    // Write metric label flag only when disabled because showing it is the default.
    if !item.show_metric_label {
        file.set_boolean(group, SHOW_LABEL_KEY, false);
    }
    let [r, g, b] = item.color;
    file.set_value(group, "Couleur", &format!("{r};{g};{b};"));
    // Persist optional metric label text override.
    if let Some(text) = &item.options.metric_label_text {
        file.set_string(group, METRIC_LABEL_TEXT_KEY, text);
    }
    // Persist optional metric label color override.
    if let Some([r, g, b]) = item.options.metric_label_color {
        file.set_value(group, METRIC_LABEL_COLOR_KEY, &format!("{r};{g};{b};"));
    }
    // Persist optional block background color override.
    if let Some([r, g, b]) = item.options.block_background_color {
        file.set_value(group, BLOCK_BG_COLOR_KEY, &format!("{r};{g};{b};"));
    }
    // Write bar outline flag only when enabled because off is the default.
    if item.options.bar_outline {
        file.set_boolean(group, BAR_OUTLINE_KEY, true);
    }
    // Persist optional bar track color override.
    if let Some([r, g, b]) = item.options.bar_track_color {
        file.set_value(group, BAR_TRACK_COLOR_KEY, &format!("{r};{g};{b};"));
    }
    // Choice: for imported layers, prefer explicit item overrides over imported style defaults.
    if let Some(style) = &item.imported {
        file.set_boolean(group, "Importé", true);
        // Write font size from item override or imported style.
        if let Some(font) = item.font_size.or(style.font_size) {
            file.set_integer(group, "Police", font);
        }
        // Write value range from item override or imported style.
        if let Some((min, max)) = item.options.range.or(style.range) {
            file.set_double(group, "Minimum", min);
            file.set_double(group, "Maximum", max);
        }
        // Write imported background color when present.
        if let Some([r, g, b]) = style.background {
            file.set_value(group, "Fond importé", &format!("{r};{g};{b};"));
        }
        file.set_string(group, "Alignement", item.alignment().name());
        let vertical = item.vertical_alignment();
        // Choice: omit vertical alignment when it matches the `Middle` default.
        if vertical != VerticalAlign::Middle {
            file.set_string(group, VERTICAL_ALIGN_KEY, vertical.name());
        }
        // Write polling interval from item override or imported style.
        if let Some(interval) = item.options.interval.or(style.interval) {
            file.set_integer(group, "Intervalle", interval);
        }
        // Write display format string from item override or imported style.
        if let Some(format) = item.options.format.as_ref().or(style.format.as_ref()) {
            file.set_string(group, "Format", format);
        }
        // Write unit visibility flag from item override or imported style.
        if let Some(show_unit) = item.options.show_unit.or(style.show_unit) {
            file.set_boolean(group, "Unité visible", show_unit);
        }
        // Write minimum size from item override or imported style.
        if let Some(min_size) = item.options.min_size.or(style.min_size) {
            file.set_integer(group, MIN_SIZE_KEY, min_size);
        }
        // Write reverse-direction flag from item override or imported style.
        if let Some(reverse) = item.options.reverse_direction.or(style.reverse_direction) {
            file.set_boolean(group, REVERSE_DIRECTION_KEY, reverse);
        }
        // Write resolved font family/file when available.
        if let Some(font) = item.font() {
            file.set_string(group, "Police fichier", font);
        }
        // Write imported history axis font when present.
        if let Some(axis_font) = &style.axis_font {
            file.set_string(group, "Police des axes fichier", axis_font);
        }
        // Write radial gauge style from item override or imported style.
        if let Some(radial) = item.options.radial.or(style.radial) {
            file.set_integer(group, "Angle début", radial.angle_start);
            file.set_integer(group, "Angle fin", radial.angle_end);
            file.set_integer(group, "Séparation radiale", radial.angle_sep);
            file.set_integer(group, "Étapes radiales", radial.angle_steps);
            file.set_boolean(group, "Sens horaire", radial.clockwise);
            file.set_boolean(group, "Texte radial", radial.show_text);
            // Write optional radial bar thickness.
            if let Some(width) = radial.width {
                file.set_integer(group, "Épaisseur radiale", width);
            }
            // Write optional radial bar background color.
            if let Some([r, g, b]) = radial.bar_background {
                file.set_value(group, "Fond radial", &format!("{r};{g};{b};"));
            }
            // Write optional radial label font color.
            if let Some([r, g, b]) = radial.font_color {
                file.set_value(group, "Couleur texte radial", &format!("{r};{g};{b};"));
            }
            // Choice: omit zero text offset because `[0, 0]` is the default.
            if radial.text_offset != [0, 0] {
                file.set_value(
                    group,
                    RADIAL_TEXT_OFFSET_KEY,
                    &format!("{};{};", radial.text_offset[0], radial.text_offset[1]),
                );
            }
            // Write optional custom radial bounding box.
            if let Some([x1, y1, x2, y2]) = radial.custom_bbox {
                file.set_value(
                    group,
                    RADIAL_CUSTOM_BBOX_KEY,
                    &format!("{x1};{y1};{x2};{y2};"),
                );
            }
            // Choice: omit default `RadialDecoration::None`.
            if radial.bar_decoration != RadialDecoration::None {
                file.set_string(group, RADIAL_DECORATION_KEY, radial.bar_decoration.yaml_name());
            }
        }
        // Write history chart style from item override or imported style.
        if let Some(history) = item.options.history.or(style.history) {
            file.set_integer(group, "Historique", history.length);
            file.set_boolean(group, "Échelle automatique", history.autoscale);
            file.set_integer(group, "Police des axes", history.axis_font_size);
            file.set_integer(group, "Épaisseur du tracé", history.line_width);
            // Write optional axis color.
            if let Some([r, g, b]) = history.axis_color {
                file.set_value(group, "Axes", &format!("{r};{g};{b};"));
            }
        }
    } else {
        // For native layers, write only explicit item overrides without imported fallbacks.
        if let Some(font) = &item.font {
            file.set_string(group, "Police fichier", font);
        }
        // Write optional font size override.
        if let Some(size) = item.font_size {
            file.set_integer(group, "Police", size);
        }
        // Write optional horizontal alignment override.
        if let Some(alignment) = item.alignment {
            file.set_string(group, "Alignement", alignment.name());
        }
        // Write optional vertical alignment override.
        if let Some(vertical) = item.vertical_alignment {
            file.set_string(group, VERTICAL_ALIGN_KEY, vertical.name());
        }
        // Write optional value range override.
        if let Some((min, max)) = item.options.range {
            file.set_double(group, "Minimum", min);
            file.set_double(group, "Maximum", max);
        }
        // Write optional polling interval override.
        if let Some(interval) = item.options.interval {
            file.set_integer(group, "Intervalle", interval);
        }
        // Write optional display format override.
        if let Some(format) = &item.options.format {
            file.set_string(group, "Format", format);
        }
        // Write optional unit visibility override.
        if let Some(show_unit) = item.options.show_unit {
            file.set_boolean(group, "Unité visible", show_unit);
        }
        // Write optional minimum size override.
        if let Some(min_size) = item.options.min_size {
            file.set_integer(group, MIN_SIZE_KEY, min_size);
        }
        // Write optional reverse-direction override.
        if let Some(reverse) = item.options.reverse_direction {
            file.set_boolean(group, REVERSE_DIRECTION_KEY, reverse);
        }
        // Write optional radial gauge style override.
        if let Some(radial) = item.options.radial {
            file.set_integer(group, "Angle début", radial.angle_start);
            file.set_integer(group, "Angle fin", radial.angle_end);
            file.set_integer(group, "Séparation radiale", radial.angle_sep);
            file.set_integer(group, "Étapes radiales", radial.angle_steps);
            file.set_boolean(group, "Sens horaire", radial.clockwise);
            file.set_boolean(group, "Texte radial", radial.show_text);
            // Write optional radial bar thickness.
            if let Some(width) = radial.width {
                file.set_integer(group, "Épaisseur radiale", width);
            }
            // Write optional radial bar background color.
            if let Some([r, g, b]) = radial.bar_background {
                file.set_value(group, "Fond radial", &format!("{r};{g};{b};"));
            }
            // Write optional radial label font color.
            if let Some([r, g, b]) = radial.font_color {
                file.set_value(group, "Couleur texte radial", &format!("{r};{g};{b};"));
            }
            // Choice: omit zero text offset because `[0, 0]` is the default.
            if radial.text_offset != [0, 0] {
                file.set_value(
                    group,
                    RADIAL_TEXT_OFFSET_KEY,
                    &format!("{};{};", radial.text_offset[0], radial.text_offset[1]),
                );
            }
            // Write optional custom radial bounding box.
            if let Some([x1, y1, x2, y2]) = radial.custom_bbox {
                file.set_value(
                    group,
                    RADIAL_CUSTOM_BBOX_KEY,
                    &format!("{x1};{y1};{x2};{y2};"),
                );
            }
            // Choice: omit default `RadialDecoration::None`.
            if radial.bar_decoration != RadialDecoration::None {
                file.set_string(group, RADIAL_DECORATION_KEY, radial.bar_decoration.yaml_name());
            }
        }
        // Write optional history chart style override.
        if let Some(history) = item.options.history {
            file.set_integer(group, "Historique", history.length);
            file.set_boolean(group, "Échelle automatique", history.autoscale);
            file.set_integer(group, "Police des axes", history.axis_font_size);
            file.set_integer(group, "Épaisseur du tracé", history.line_width);
            // Write optional axis color.
            if let Some([r, g, b]) = history.axis_color {
                file.set_value(group, "Axes", &format!("{r};{g};{b};"));
            }
        }
    }
    // Serialize the layer payload according to its content variant.
    match &item.content {
        // Static text label.
        Content::Label(text) => {
            file.set_string(group, "Type", "texte");
            file.set_string(group, "Texte", text);
        }
        // Built-in metric rendered with its chosen presentation.
        Content::Metric(metric, presentation) => {
            file.set_string(group, "Type", "mesure");
            file.set_string(group, "Mesure", metric.project_key());
            file.set_string(
                group,
                "Style",
                match presentation {
                    // Numeric readout.
                    Presentation::Value => "valeur",
                    // Horizontal or vertical progress bar.
                    Presentation::Bar => "barre",
                    // Circular radial gauge.
                    Presentation::Radial => "cercle",
                    // Time-series graph.
                    Presentation::History => "courbe",
                },
            );
        }
        // Custom sensor metric with preview text and presentation.
        Content::CustomMetric(sensor) => {
            file.set_string(group, "Type", "capteur_personnalise");
            file.set_string(group, "Capteur", &sensor.name);
            file.set_string(group, "Aperçu", &sensor.sample);
            file.set_string(
                group,
                "Style",
                match sensor.presentation {
                    // Numeric readout.
                    Presentation::Value => "valeur",
                    // Horizontal or vertical progress bar.
                    Presentation::Bar => "barre",
                    // Circular radial gauge.
                    Presentation::Radial => "cercle",
                    // Time-series graph.
                    Presentation::History => "courbe",
                },
            );
        }
        // Geometric shape with stroke, fill, opacity, and corner radius.
        Content::Shape(shape, style) => {
            file.set_string(group, "Type", "forme");
            file.set_string(
                group,
                SHAPE_KEY,
                match shape {
                    // Rectangle or rounded rectangle.
                    Shape::Square => "carre",
                    // Ellipse or circle.
                    Shape::Circle => "rond",
                    // Straight line segment.
                    Shape::Line => "ligne",
                },
            );
            // Persist fill state only for shapes that support interior fill.
            if shape.supports_fill() {
                file.set_boolean(group, SHAPE_FILLED_KEY, style.filled);
            }
            file.set_integer(group, SHAPE_LINE_WIDTH_KEY, style.line_width);
            // Choice: omit full opacity (`255`) because it is the default.
            if style.alpha < 255 {
                file.set_integer(group, SHAPE_ALPHA_KEY, i32::from(style.alpha));
            }
            // Choice: omit zero corner radius because sharp corners are the default.
            if style.corner_radius > 0 {
                file.set_integer(group, SHAPE_CORNER_RADIUS_KEY, style.corner_radius);
            }
        }
        // Embedded raster image with optional opacity.
        Content::Image { asset, opacity } => {
            file.set_string(group, "Type", "image");
            // Choice: reuse cached base64 PNG data when multiple items share the same image hash.
            let encoded = if let Some(cached) = encoded_images.get(asset.hash()) {
                cached.clone()
            } else {
                // Encode and cache the image on first encounter.
                let png = encode_image(asset.pixbuf())?;
                let b64 = glib::base64_encode(&png);
                encoded_images.insert(asset.hash().to_owned(), b64.clone());
                b64
            };
            file.set_string(group, "PNG", encoded.as_str());
            // Choice: omit full opacity (`255`) because it is the default.
            if *opacity < 255 {
                file.set_integer(group, SHAPE_ALPHA_KEY, i32::from(*opacity));
            }
        }
    }
    Ok(())
}

/// Reads a canvas item and its style, options, and content from a key-file group.
/// - `file`: source key file.
/// - `group`: INI group name to read.
fn read_item_group(file: &glib::KeyFile, group: &str) -> io::Result<Item> {
    let kind = file.string(group, "Type").map_err(io::Error::other)?;
    // Parse the layer content variant according to its serialized type string.
    let content = match kind.as_str() {
        // Static text label layer.
        "texte" => Content::Label(
            file.string(group, "Texte")
                .map_err(io::Error::other)?
                .into(),
        ),
        // Built-in metric layer with its presentation style.
        "mesure" => {
            let label = file.string(group, "Mesure").map_err(io::Error::other)?;
            // Reject unknown metric keys that do not match any built-in metric.
            let metric = Metric::ALL
                .into_iter()
                .find(|metric| metric.project_key() == label.as_str())
                .ok_or_else(|| invalid(tr!(UnknownMetric)))?;
            // Map the serialized style string to a presentation variant.
            let style = match file
                .string(group, "Style")
                .map_err(io::Error::other)?
                .as_str()
            {
                // Numeric readout.
                "valeur" => Presentation::Value,
                // Progress bar.
                "barre" => Presentation::Bar,
                // Circular radial gauge.
                "cercle" => Presentation::Radial,
                // Time-series graph.
                "courbe" => Presentation::History,
                // Reject unrecognized presentation names.
                _ => return Err(invalid(tr!(UnknownMetricStyle))),
            };
            Content::Metric(metric, style)
        }
        // Custom sensor metric layer.
        "capteur_personnalise" => {
            let name = file.string(group, "Capteur").map_err(io::Error::other)?;
            // Choice: default the preview sample to `"42"` when omitted.
            let sample = file
                .string(group, "Aperçu")
                .unwrap_or_else(|_| "42".into());
            // Map the serialized style string to a presentation variant.
            let presentation = match file
                .string(group, "Style")
                .map_err(io::Error::other)?
                .as_str()
            {
                // Numeric readout.
                "valeur" => Presentation::Value,
                // Progress bar.
                "barre" => Presentation::Bar,
                // Circular radial gauge.
                "cercle" => Presentation::Radial,
                // Time-series graph.
                "courbe" => Presentation::History,
                // Reject unrecognized presentation names.
                _ => return Err(invalid(tr!(UnknownMetricStyle))),
            };
            Content::CustomMetric(CustomSensor {
                name: name.into(),
                presentation,
                sample: sample.into(),
            })
        }
        // Geometric shape layer.
        "forme" => {
            // Map the serialized shape string to a `Shape` variant.
            let shape = match file
                .string(group, SHAPE_KEY)
                .map_err(io::Error::other)?
                .as_str()
            {
                // Rectangle or rounded rectangle.
                "carre" => Shape::Square,
                // Ellipse or circle.
                "rond" => Shape::Circle,
                // Straight line segment.
                "ligne" => Shape::Line,
                // Reject unrecognized shape names.
                _ => return Err(invalid(tr!(UnknownShape))),
            };
            // Choice: default fillable shapes to filled when the key is absent; lines are never filled.
            let filled = if shape.supports_fill() {
                file.boolean(group, SHAPE_FILLED_KEY).unwrap_or(true)
            } else {
                false
            };
            // Fall back to `DEFAULT_SHAPE_LINE_WIDTH` when older files omit line width.
            let line_width = if file
                .has_key(group, SHAPE_LINE_WIDTH_KEY)
                .map_err(io::Error::other)?
            {
                integer(file, group, SHAPE_LINE_WIDTH_KEY)?
            } else {
                DEFAULT_SHAPE_LINE_WIDTH
            };
            // Choice: default opacity to `255` and clamp out-of-range values to `0..=255`.
            let alpha = file
                .integer(group, SHAPE_ALPHA_KEY)
                .ok()
                .map_or(255, |v| v.clamp(0, 255) as u8);
            // Choice: default corner radius to `0` and clamp to `0..=MAX_CORNER_RADIUS`.
            let corner_radius = file
                .integer(group, SHAPE_CORNER_RADIUS_KEY)
                .ok()
                .map_or(0, |v| v.clamp(0, MAX_CORNER_RADIUS));
            Content::Shape(
                shape,
                ShapeStyle {
                    filled,
                    line_width,
                    alpha,
                    corner_radius,
                },
            )
        }
        // Embedded raster image layer.
        "image" => {
            let encoded = file.string(group, "PNG").map_err(io::Error::other)?;
            let pixbuf = decode_image(encoded.as_str())?;
            // Choice: default opacity to `255` and clamp out-of-range values to `0..=255`.
            let opacity = file
                .integer(group, SHAPE_ALPHA_KEY)
                .ok()
                .map_or(255, |v| v.clamp(0, 255) as u8);
            Content::Image {
                asset: ImageAsset::from_pixbuf(pixbuf),
                opacity,
            }
        }
        // Reject unrecognized layer type names.
        _ => return Err(invalid(tr!(UnknownLayerType))),
    };
    let color = read_color(file, group, "Couleur")?;
    // Parse imported style fields only when the `Importé` flag is present and true.
    let imported = if file.has_key(group, "Importé").map_err(io::Error::other)?
        && file.boolean(group, "Importé").map_err(io::Error::other)?
    {
        // Read optional font size.
        let font_size = if file.has_key(group, "Police").map_err(io::Error::other)? {
            Some(integer(file, group, "Police")?)
        } else {
            None
        };
        // Read optional minimum/maximum value range when `Minimum` is present.
        let range = if file.has_key(group, "Minimum").map_err(io::Error::other)? {
            Some((
                file.double(group, "Minimum").map_err(io::Error::other)?,
                file.double(group, "Maximum").map_err(io::Error::other)?,
            ))
        } else {
            None
        };
        // Read optional imported background color.
        let background = if file
            .has_key(group, "Fond importé")
            .map_err(io::Error::other)?
        {
            Some(read_color(file, group, "Fond importé")?)
        } else {
            None
        };
        // Choice: ignore non-positive polling intervals.
        let interval = file
            .integer(group, "Intervalle")
            .ok()
            .filter(|&value| value > 0);
        let format = file.string(group, "Format").ok().map(String::from);
        // Read optional unit visibility flag.
        let show_unit = file
            .has_key(group, "Unité visible")
            .map_err(io::Error::other)?
            .then(|| file.boolean(group, "Unité visible").map_err(io::Error::other))
            .transpose()?;
        // Read optional font file or family name.
        let font = file
            .has_key(group, "Police fichier")
            .map_err(io::Error::other)?
            .then(|| {
                file.string(group, "Police fichier")
                    .map_err(io::Error::other)
                    .map(String::from)
            })
            .transpose()?;
        // Read optional history axis font file or family name.
        let axis_font = file
            .has_key(group, "Police des axes fichier")
            .map_err(io::Error::other)?
            .then(|| {
                file.string(group, "Police des axes fichier")
                    .map_err(io::Error::other)
                    .map(String::from)
            })
            .transpose()?;
        // Read optional radial gauge settings when `Angle début` is present.
        let radial = if file.has_key(group, "Angle début").map_err(io::Error::other)? {
            // Read optional radial bar thickness.
            let width = file
                .has_key(group, "Épaisseur radiale")
                .map_err(io::Error::other)?
                .then(|| integer(file, group, "Épaisseur radiale"))
                .transpose()?;
            // Read optional radial bar background color.
            let bar_background = file
                .has_key(group, "Fond radial")
                .map_err(io::Error::other)?
                .then(|| read_color(file, group, "Fond radial"))
                .transpose()?;
            // Read optional radial label font color.
            let font_color = file
                .has_key(group, "Couleur texte radial")
                .map_err(io::Error::other)?
                .then(|| read_color(file, group, "Couleur texte radial"))
                .transpose()?;
            // Choice: default radial steps to `10` and clamp to at least `1`.
            let angle_steps = file
                .has_key(group, "Étapes radiales")
                .map_err(io::Error::other)?
                .then(|| integer(file, group, "Étapes radiales"))
                .transpose()?
                .unwrap_or(10)
                .max(1);
            // Choice: accept only 2-element offsets, clamp coordinates to `-500..=500`, and default to `[0, 0]`.
            let text_offset = file
                .has_key(group, RADIAL_TEXT_OFFSET_KEY)
                .unwrap_or(false)
                .then(|| file.integer_list(group, RADIAL_TEXT_OFFSET_KEY).ok())
                .flatten()
                .filter(|v| v.len() == 2)
                .map_or([0, 0], |v| [v[0].clamp(-500, 500), v[1].clamp(-500, 500)]);
            // Choice: accept only 4-element non-negative boxes with positive width and height.
            let custom_bbox = file
                .has_key(group, RADIAL_CUSTOM_BBOX_KEY)
                .unwrap_or(false)
                .then(|| file.integer_list(group, RADIAL_CUSTOM_BBOX_KEY).ok())
                .flatten()
                .filter(|v| v.len() == 4 && v[0] >= 0 && v[1] >= 0 && v[2] > v[0] && v[3] > v[1])
                .map(|v| [v[0], v[1], v[2], v[3]]);
            // Default missing or unrecognized decoration names via `RadialDecoration::default`.
            let bar_decoration = file
                .string(group, RADIAL_DECORATION_KEY)
                .ok()
                .map(|s| RadialDecoration::from_name(&s))
                .unwrap_or_default();
            Some(RadialStyle {
                width,
                angle_start: integer(file, group, "Angle début")?,
                angle_end: integer(file, group, "Angle fin")?,
                angle_sep: integer(file, group, "Séparation radiale")?,
                angle_steps,
                // Default direction to clockwise when omitted.
                clockwise: file.boolean(group, "Sens horaire").unwrap_or(true),
                bar_background,
                // Default radial text visibility to true when omitted.
                show_text: file.boolean(group, "Texte radial").unwrap_or(true),
                font_color,
                custom_bbox,
                text_offset,
                bar_decoration,
            })
        } else {
            None
        };
        // Choice: default horizontal alignment to `Center` for imported layers.
        let alignment = file
            .string(group, "Alignement")
            .ok()
            .map_or(TextAlign::Center, |name| TextAlign::from_name(&name));
        // Choice: default vertical alignment to `Middle` for imported layers.
        let vertical_alignment = file
            .string(group, VERTICAL_ALIGN_KEY)
            .ok()
            .map_or(VerticalAlign::Middle, |name| VerticalAlign::from_name(&name));
        // Read optional history chart settings when `Historique` is present.
        let history = if file.has_key(group, "Historique").map_err(io::Error::other)? {
            // Read optional axis color.
            let axis_color = if file.has_key(group, "Axes").map_err(io::Error::other)? {
                Some(read_color(file, group, "Axes")?)
            } else {
                None
            };
            Some(HistoryStyle {
                // Choice: clamp history length to `2..=10_000`.
                length: integer(file, group, "Historique")?.clamp(2, 10_000),
                // Default autoscaling to false when omitted.
                autoscale: file.boolean(group, "Échelle automatique").unwrap_or(false),
                axis_color,
                // Choice: clamp axis font size to `1..=128`.
                axis_font_size: integer(file, group, "Police des axes")?.clamp(1, 128),
                // Choice: clamp line width to `1..=128`.
                line_width: integer(file, group, "Épaisseur du tracé")?.clamp(1, 128),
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
            // Choice: accept only minimum sizes within `0..=64`.
            min_size: file
                .has_key(group, MIN_SIZE_KEY)
                .unwrap_or(false)
                .then(|| {
                    integer(file, group, MIN_SIZE_KEY)
                        .ok()
                        .filter(|&v| (0..=64).contains(&v))
                })
                .flatten(),
            // Read optional reverse-direction flag.
            reverse_direction: file
                .has_key(group, REVERSE_DIRECTION_KEY)
                .unwrap_or(false)
                .then(|| file.boolean(group, REVERSE_DIRECTION_KEY).ok())
                .flatten(),
            font,
            axis_font,
            radial,
        })
    } else {
        None
    };
    // Read native typography and alignment overrides only when the layer is not imported.
    let (font, font_size, alignment, vertical_alignment) = if imported.is_none() {
        // Read optional font file or family name.
        let font = file
            .has_key(group, "Police fichier")
            .map_err(io::Error::other)?
            .then(|| {
                file.string(group, "Police fichier")
                    .map_err(io::Error::other)
                    .map(String::from)
            })
            .transpose()?;
        // Read optional font size.
        let font_size = if file.has_key(group, "Police").map_err(io::Error::other)? {
            Some(integer(file, group, "Police")?)
        } else {
            None
        };
        let alignment = file
            .string(group, "Alignement")
            .ok()
            .map(|name| TextAlign::from_name(&name));
        let vertical_alignment = file
            .string(group, VERTICAL_ALIGN_KEY)
            .ok()
            .map(|name| VerticalAlign::from_name(&name));
        (font, font_size, alignment, vertical_alignment)
    } else {
        // Leave top-level overrides unset because imported layers store them in `ImportedStyle`.
        (None, None, None, None)
    };
    let mut item = Item::from_layer(content, read_rect(file, group)?, color, imported);
    item.font = font;
    item.font_size = font_size;
    item.alignment = alignment;
    item.vertical_alignment = vertical_alignment;
    item.custom_name = read_layer_name(file, group, LAYER_NAME_KEY)?;
    // Apply default boolean flags when optional keys are omitted.
    item.aspect_locked = read_aspect_lock(file, group)?.unwrap_or(false);
    item.visible = file.boolean(group, VISIBLE_KEY).unwrap_or(true);
    item.locked = file.boolean(group, LOCKED_KEY).unwrap_or(false);
    item.show_background = file.boolean(group, SHOW_BACKGROUND_KEY).unwrap_or(true);
    item.show_metric_label = file.boolean(group, SHOW_LABEL_KEY).unwrap_or(true);
    // Read optional metric label text override.
    item.options.metric_label_text = file
        .has_key(group, METRIC_LABEL_TEXT_KEY)
        .unwrap_or(false)
        .then(|| file.string(group, METRIC_LABEL_TEXT_KEY).ok().map(String::from))
        .flatten();
    // Read optional metric label color override.
    item.options.metric_label_color = file
        .has_key(group, METRIC_LABEL_COLOR_KEY)
        .unwrap_or(false)
        .then(|| read_color(file, group, METRIC_LABEL_COLOR_KEY))
        .transpose()?;
    // Read optional block background color override.
    item.options.block_background_color = file
        .has_key(group, BLOCK_BG_COLOR_KEY)
        .unwrap_or(false)
        .then(|| read_color(file, group, BLOCK_BG_COLOR_KEY))
        .transpose()?;
    // Default bar outline to false when omitted.
    item.options.bar_outline = file.boolean(group, BAR_OUTLINE_KEY).unwrap_or(false);
    // Read optional bar track color override.
    item.options.bar_track_color = file
        .has_key(group, BAR_TRACK_COLOR_KEY)
        .unwrap_or(false)
        .then(|| read_color(file, group, BAR_TRACK_COLOR_KEY))
        .transpose()?;
    // Load native layer options only when there is no imported style holding them.
    if item.imported.is_none() {
        // Choice: accept native value ranges only when finite and strictly increasing (`max > min`).
        if file.has_key(group, "Minimum").unwrap_or(false)
            && let (Ok(min), Ok(max)) = (
                file.double(group, "Minimum"),
                file.double(group, "Maximum"),
            )
            && max > min
            && (max - min).is_finite()
        {
            item.options.range = Some((min, max));
        }
        // Choice: ignore non-positive polling intervals.
        item.options.interval = file
            .integer(group, "Intervalle")
            .ok()
            .filter(|&value| value > 0);
        item.options.format = file.string(group, "Format").ok().map(String::from);
        // Read optional unit visibility flag when present.
        if file.has_key(group, "Unité visible").unwrap_or(false) {
            item.options.show_unit = file.boolean(group, "Unité visible").ok();
        }
        // Choice: accept only minimum sizes within `0..=64`.
        item.options.min_size = file
            .has_key(group, MIN_SIZE_KEY)
            .unwrap_or(false)
            .then(|| {
                integer(file, group, MIN_SIZE_KEY)
                    .ok()
                    .filter(|&v| (0..=64).contains(&v))
            })
            .flatten();
        // Read optional reverse-direction flag.
        item.options.reverse_direction = file
            .has_key(group, REVERSE_DIRECTION_KEY)
            .unwrap_or(false)
            .then(|| file.boolean(group, REVERSE_DIRECTION_KEY).ok())
            .flatten();
        // Read optional radial gauge settings when `Angle début` is present.
        if file.has_key(group, "Angle début").unwrap_or(false) {
            // Read optional radial bar thickness.
            let width = file
                .has_key(group, "Épaisseur radiale")
                .unwrap_or(false)
                .then(|| integer(file, group, "Épaisseur radiale"))
                .transpose()?;
            // Read optional radial bar background color.
            let bar_background = file
                .has_key(group, "Fond radial")
                .unwrap_or(false)
                .then(|| read_color(file, group, "Fond radial"))
                .transpose()?;
            // Read optional radial label font color.
            let font_color = file
                .has_key(group, "Couleur texte radial")
                .unwrap_or(false)
                .then(|| read_color(file, group, "Couleur texte radial"))
                .transpose()?;
            // Choice: default radial steps to `10` and clamp to at least `1`.
            let angle_steps = file
                .has_key(group, "Étapes radiales")
                .unwrap_or(false)
                .then(|| integer(file, group, "Étapes radiales"))
                .transpose()?
                .unwrap_or(10)
                .max(1);
            // Choice: accept only 2-element offsets, clamp coordinates to `-500..=500`, and default to `[0, 0]`.
            let text_offset = file
                .has_key(group, RADIAL_TEXT_OFFSET_KEY)
                .unwrap_or(false)
                .then(|| file.integer_list(group, RADIAL_TEXT_OFFSET_KEY).ok())
                .flatten()
                .filter(|v| v.len() == 2)
                .map_or([0, 0], |v| [v[0].clamp(-500, 500), v[1].clamp(-500, 500)]);
            // Choice: accept only 4-element non-negative boxes with positive width and height.
            let custom_bbox = file
                .has_key(group, RADIAL_CUSTOM_BBOX_KEY)
                .unwrap_or(false)
                .then(|| file.integer_list(group, RADIAL_CUSTOM_BBOX_KEY).ok())
                .flatten()
                .filter(|v| v.len() == 4 && v[0] >= 0 && v[1] >= 0 && v[2] > v[0] && v[3] > v[1])
                .map(|v| [v[0], v[1], v[2], v[3]]);
            // Default missing or unrecognized decoration names via `RadialDecoration::default`.
            let bar_decoration = file
                .string(group, RADIAL_DECORATION_KEY)
                .ok()
                .map(|s| RadialDecoration::from_name(&s))
                .unwrap_or_default();
            item.options.radial = Some(RadialStyle {
                width,
                angle_start: integer(file, group, "Angle début")?,
                angle_end: integer(file, group, "Angle fin")?,
                angle_sep: integer(file, group, "Séparation radiale")?,
                angle_steps,
                // Default direction to clockwise when omitted.
                clockwise: file.boolean(group, "Sens horaire").unwrap_or(true),
                bar_background,
                // Default radial text visibility to true when omitted.
                show_text: file.boolean(group, "Texte radial").unwrap_or(true),
                font_color,
                custom_bbox,
                text_offset,
                bar_decoration,
            });
        }
        // Read optional history chart settings when `Historique` is present.
        if file.has_key(group, "Historique").unwrap_or(false) {
            // Read optional axis color.
            let axis_color = file
                .has_key(group, "Axes")
                .unwrap_or(false)
                .then(|| read_color(file, group, "Axes"))
                .transpose()?;
            item.options.history = Some(HistoryStyle {
                // Choice: clamp history length to `2..=10_000`.
                length: integer(file, group, "Historique")?.clamp(2, 10_000),
                // Default autoscaling to false when omitted.
                autoscale: file.boolean(group, "Échelle automatique").unwrap_or(false),
                axis_color,
                // Choice: clamp axis font size to `1..=128`.
                axis_font_size: integer(file, group, "Police des axes")?.clamp(1, 128),
                // Choice: clamp line width to `1..=128`.
                line_width: integer(file, group, "Épaisseur du tracé")?.clamp(1, 128),
            });
        }
    }
    // Read and validate the optional item group identifier.
    if file.has_key(group, ITEM_GROUP_KEY).map_err(io::Error::other)? {
        let id = integer(file, group, ITEM_GROUP_KEY)?;
        // Reject non-positive group identifiers as invalid.
        if id < 1 {
            return Err(invalid(tr!(InvalidGroupId)));
        }
        item.group = Some(id);
    }
    Ok(item)
}

/// Reads and validates an optional layer name string from a key file entry.
/// - `file`: key file to read from.
/// - `group`: INI group containing the entry.
/// - `key`: key storing the layer name.
fn read_layer_name(file: &glib::KeyFile, group: &str, key: &str) -> io::Result<Option<String>> {
    // Return `None` when the optional layer name key is absent.
    if !file.has_key(group, key).map_err(io::Error::other)? {
        return Ok(None);
    }
    let name = file.string(group, key).map_err(io::Error::other)?;
    // Reject names that fail label validation rules.
    if !valid_label(&name) {
        return Err(invalid(tr!(LayerNameLength)));
    }
    Ok(Some(name.into()))
}

/// Reads an optional aspect-ratio lock flag from a key file group.
/// - `file`: key file to read from.
/// - `group`: INI group containing the aspect lock key.
fn read_aspect_lock(file: &glib::KeyFile, group: &str) -> io::Result<Option<bool>> {
    // Choice: return `None` when `ASPECT_KEY` is omitted so older project files keep their default.
    file.has_key(group, ASPECT_KEY)
        .map_err(io::Error::other)?
        .then(|| file.boolean(group, ASPECT_KEY).map_err(io::Error::other))
        .transpose()
}

/// Checks whether the file on disk has the exact byte contents of `expected`.
/// - `path`: filesystem path to read and compare.
/// - `expected`: expected byte sequence.
fn file_matches(path: &Path, expected: &[u8]) -> bool {
    let mut current = Vec::new();
    // Choice: read at most one byte past `expected.len()` to detect trailing data without loading large files.
    File::open(path)
        .and_then(|file| file.take(expected.len() as u64 + 1).read_to_end(&mut current))
        .is_ok()
        && current == expected
}

/// Writes `contents` atomically to a new file at `target` without overwriting an existing file.
/// - `target`: destination path for the new project file.
/// - `contents`: serialized project contents to write.
fn write_atomic(target: &Path, contents: &str) -> io::Result<Option<glib::GString>> {
    let parent = target
        .parent()
        .ok_or_else(|| invalid(tr!(ProjectFolderMissing)))?;
    // Choice: create a hidden temporary file in the same directory so persistence stays atomic on one filesystem.
    let mut temporary = tempfile::Builder::new()
        .prefix(".projet-")
        .tempfile_in(parent)?;
    temporary.write_all(contents.as_bytes())?;
    // Flush written data to disk before persisting the target path.
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(target).map_err(|error| {
        // Map `AlreadyExists` to a localized project-name conflict error.
        if error.error.kind() == io::ErrorKind::AlreadyExists {
            io::Error::new(io::ErrorKind::AlreadyExists, tr!(ProjectNameExists))
        } else {
            // Preserve all other filesystem errors unchanged.
            error.error
        }
    })?;
    Ok(query_etag(target))
}

/// Safely replaces an existing project file after checking its lock, version tag, and current contents.
/// - `location`: previously loaded or saved file metadata used for conflict detection.
/// - `contents`: new serialized project contents to write.
fn replace_existing(location: &Location, contents: &str) -> io::Result<Option<glib::GString>> {
    let parent = location
        .path
        .parent()
        .ok_or_else(|| invalid(tr!(ProjectFolderMissing)))?;
    // Choice: lock the parent directory to prevent concurrent replacements in the same folder.
    let lock = File::open(parent)?;
    lock.try_lock().map_err(io::Error::other)?;
    let etag = location
        .etag
        .as_ref()
        .ok_or_else(|| invalid(tr!(UnknownFileVersion)))?;
    // Choice: compare raw file bytes because some local filesystems give consecutive writes the same modification time.
    // Abort if the file changed on disk since it was loaded or last saved.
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

/// Returns a validated project name derived from `raw`, or `None` if it is invalid.
/// - `raw`: candidate project name or filename entered by the user.
pub(crate) fn sanitize_name(raw: &str) -> Option<String> {
    validate_project_name(raw).ok()
}

/// Trims, optionally strips the project extension from, and validates a project name.
/// - `raw`: candidate project name or filename to validate.
fn validate_project_name(raw: &str) -> io::Result<String> {
    let mut name = raw.trim();
    // Strip a trailing project extension case-insensitively before validating the stem.
    if let Some((stem, ext)) = name.rsplit_once('.')
        && ext.eq_ignore_ascii_case(EXTENSION)
    {
        name = stem.trim();
    }
    // Reject empty names after trimming and extension removal.
    if name.is_empty() {
        return Err(invalid(tr!(ProjectNameEmpty)));
    }
    // Choice: cap project names at 100 Unicode scalar values.
    if name.chars().count() > 100 {
        return Err(invalid(tr!(ProjectNameTooLong)));
    }
    // Reject leading dots, path separators, and control characters.
    if name.starts_with('.')
        || name
            .chars()
            .any(|ch| matches!(ch, '/' | '\\') || ch.is_control())
    {
        return Err(invalid(tr!(ProjectNameInvalid)));
    }
    Ok(name.to_owned())
}

/// Queries the GIO entity tag (`etag::value`) for the file at `path`, if available.
/// - `path`: path whose entity tag should be fetched.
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

/// Creates `directory` if needed and saves `contents` into a newly generated project file.
/// - `directory`: folder where the new project file will be created.
/// - `contents`: serialized project contents to persist.
fn save_new(directory: &Path, contents: glib::GString) -> io::Result<Location> {
    fs::create_dir_all(directory)?;
    // Choice: use a temporary file prefix so the OS chooses a unique filename before stripping the leading dot for the final extension.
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
    // Flush contents to disk before moving the temporary file into place.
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

/// Writes the position and size fields of `rect` into a key file group.
/// - `file`: key file to update.
/// - `group`: INI group receiving the geometry keys.
/// - `rect`: rectangle coordinates and dimensions to store.
fn write_rect(file: &glib::KeyFile, group: &str, rect: Rect) {
    file.set_integer(group, "X", rect.position.x);
    file.set_integer(group, "Y", rect.position.y);
    file.set_integer(group, "Largeur", rect.size.width);
    file.set_integer(group, "Hauteur", rect.size.height);
}

/// Reads a rectangle's position and size fields from a key file group.
/// - `file`: key file to read from.
/// - `group`: INI group containing the geometry keys.
fn read_rect(file: &glib::KeyFile, group: &str) -> io::Result<Rect> {
    Ok(Rect::new(
        integer(file, group, "X")?,
        integer(file, group, "Y")?,
        integer(file, group, "Largeur")?,
        integer(file, group, "Hauteur")?,
    ))
}

/// Reads an RGB color triplet of `u8` values from a key file integer list.
/// - `file`: key file to read from.
/// - `group`: INI group containing the color entry.
/// - `key`: key storing the three RGB integer values.
fn read_color(file: &glib::KeyFile, group: &str, key: &str) -> io::Result<[u8; 3]> {
    let components = file.integer_list(group, key).map_err(io::Error::other)?;
    // Require exactly three integer components for an RGB color.
    let [r, g, b] = components.as_slice() else {
        return Err(invalid(tr!(InvalidColor)));
    };
    // Reject color components outside the `0..=255` byte range.
    let [Ok(r), Ok(g), Ok(b)] = [*r, *g, *b].map(u8::try_from) else {
        return Err(invalid(tr!(InvalidColor)));
    };
    Ok([r, g, b])
}

/// Reads a signed 32-bit integer value from a key file entry.
/// - `file`: key file to read from.
/// - `group`: INI group containing the key.
/// - `key`: key storing the integer value.
fn integer(file: &glib::KeyFile, group: &str, key: &str) -> io::Result<i32> {
    file.integer(group, key).map_err(io::Error::other)
}

/// Encodes a `Pixbuf` image into PNG bytes.
/// - `image`: source pixel buffer to encode.
fn encode_image(image: &Pixbuf) -> io::Result<Vec<u8>> {
    let width = image.width() as usize;
    let height = image.height() as usize;
    let channels = image.n_channels() as usize;
    let stride = image.rowstride() as usize;
    let source = image.read_pixel_bytes();
    let mut pixels = Vec::with_capacity(width * height * channels);
    // Choice: strip rowstride padding so the PNG encoder receives tightly packed pixel rows.
    for row in source.as_ref().chunks(stride) {
        pixels.extend_from_slice(&row[..width * channels]);
    }
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width as u32, height as u32);
    // Match the PNG color type to whether the source image includes an alpha channel.
    encoder.set_color(if image.has_alpha() {
        png::ColorType::Rgba
    } else {
        // Fall back to opaque RGB when no alpha channel is present.
        png::ColorType::Rgb
    });
    encoder
        .write_header()
        .map_err(io::Error::other)?
        .write_image_data(&pixels)
        .map_err(io::Error::other)?;
    Ok(png)
}

/// Decodes a base64-encoded PNG string into a validated `Pixbuf` image.
/// - `encoded`: base64 text containing an embedded PNG image.
fn decode_image(encoded: &str) -> io::Result<Pixbuf> {
    let bytes = glib::base64_decode(encoded);
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    // Choice: enforce `MAX_BYTES` during PNG decoding to bound memory usage.
    decoder.set_limits(png::Limits { bytes: MAX_BYTES });
    let mut reader = decoder.read_info().map_err(io::Error::other)?;
    let info = reader.info();
    // Reject embedded images whose dimensions fall outside `1..=IMAGE_SIZE`.
    if !(1..=IMAGE_SIZE as u32).contains(&info.width)
        || !(1..=IMAGE_SIZE as u32).contains(&info.height)
    {
        return Err(invalid(tr!(InvalidEmbeddedImageDimensions)));
    }
    // Accept only 8-bit RGB or RGBA PNG images.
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

/// Builds an `io::Error` with `io::ErrorKind::InvalidData` and the given message.
/// - `message`: error description converted into a `String`.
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

    #[test]
    fn opening_exported_project_without_internal_name_recovers_folder_name() {
        let directory = tempfile::tempdir().unwrap();
        let projects_dir = tempfile::tempdir().unwrap();
        let mut theme = Theme::default();
        theme.place_label("Exported".into(), Point { x: 100, y: 100 });
        let exported = crate::export::export(&theme, directory.path(), None).unwrap();
        let folder = directory.path().join("Mon Écran");
        fs::rename(&exported, &folder).unwrap();

        let snapshot = folder.join("theme.turing-project");
        assert!(!fs::read_to_string(&snapshot).unwrap().contains("Nom="));

        let opened = Project::open(&snapshot).unwrap();
        assert_eq!(opened.name().as_deref(), Some("Mon Écran"));
        assert!(opened.path().is_none());
        assert!(!opened.is_dirty());
        assert!(opened.can_save());

        let mut opened = opened;
        let saved = opened.save(projects_dir.path()).unwrap().unwrap();
        assert_eq!(saved.path, projects_dir.path().join("Mon Écran.turing-project"));
        assert!(!opened.is_dirty());
        assert!(!opened.can_save());
    }

    #[test]
    fn imported_project_starts_clean_can_save_and_delays_writes_until_save() {
        let directory = tempfile::tempdir().unwrap();
        let mut theme = Theme::default();
        let label = theme.place_label("Initial".into(), Point { x: 50, y: 60 });

        let mut project = Project::from_imported(theme, Some("ImportedTheme".into()));
        assert_eq!(project.name().as_deref(), Some("ImportedTheme"));
        assert!(!project.is_dirty());
        assert!(project.can_save());

        let saved = project.save(directory.path()).unwrap().unwrap();
        assert_eq!(
            saved.path,
            directory.path().join("ImportedTheme.turing-project")
        );
        assert!(!project.is_dirty());
        assert!(!project.can_save());
        let on_disk_before = fs::read_to_string(&saved.path).unwrap();

        project
            .edit(|theme| theme.set_label_text(label, "Edited"))
            .unwrap();
        assert!(project.is_dirty());
        assert!(project.can_save());
        assert_eq!(fs::read_to_string(&saved.path).unwrap(), on_disk_before);

        let resaved = project.save(directory.path()).unwrap().unwrap();
        assert_eq!(resaved.path, saved.path);
        assert!(!project.is_dirty());
        assert!(!project.can_save());
        assert_eq!(Project::open(&saved.path).unwrap().theme.items[0].name(), "Edited");
    }

    #[test]
    fn shapes_round_trip_and_reject_invalid_values() {
        let directory = tempfile::tempdir().unwrap();
        let mut project = Project::default();
        project.change(|theme| {
            theme.place_shape(
                Shape::Square,
                Point { x: 80, y: 80 },
                [255, 0, 128],
                ShapeStyle {
                    filled: true,
                    line_width: 4,
                    ..ShapeStyle::default()
                },
            );
            theme.place_shape(
                Shape::Square,
                Point { x: 180, y: 80 },
                [0, 255, 128],
                ShapeStyle {
                    filled: false,
                    line_width: 5,
                    ..ShapeStyle::default()
                },
            );
            theme.place_shape(
                Shape::Circle,
                Point { x: 80, y: 200 },
                [128, 200, 255],
                ShapeStyle {
                    filled: false,
                    line_width: 3,
                    ..ShapeStyle::default()
                },
            );
            theme.place_shape(
                Shape::Line,
                Point { x: 160, y: 260 },
                [255, 255, 0],
                ShapeStyle {
                    filled: false,
                    line_width: 6,
                    ..ShapeStyle::default()
                },
            );
        });

        let saved = project.save(directory.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap().theme;
        assert_eq!(reopened.items.len(), 4);
        assert_eq!(
            reopened.items[0].content,
            Content::Shape(
                Shape::Square,
                ShapeStyle {
                    filled: true,
                    line_width: 4,
                    ..ShapeStyle::default()
                }
            )
        );
        assert_eq!(
            reopened.items[1].content,
            Content::Shape(
                Shape::Square,
                ShapeStyle {
                    filled: false,
                    line_width: 5,
                    ..ShapeStyle::default()
                }
            )
        );
        assert_eq!(
            reopened.items[2].content,
            Content::Shape(
                Shape::Circle,
                ShapeStyle {
                    filled: false,
                    line_width: 3,
                    ..ShapeStyle::default()
                }
            )
        );
        assert_eq!(
            reopened.items[3].content,
            Content::Shape(
                Shape::Line,
                ShapeStyle {
                    filled: false,
                    line_width: 6,
                    ..ShapeStyle::default()
                }
            )
        );

        let raw = fs::read_to_string(&saved.path).unwrap();
        let bad_shape = directory.path().join("bad-shape.turing-project");
        fs::write(&bad_shape, raw.replace("Forme=carre", "Forme=triangle")).unwrap();
        assert!(Project::open(&bad_shape).is_err());

        let bad_width = directory.path().join("bad-width.turing-project");
        fs::write(&bad_width, raw.replace("Épaisseur=4", "Épaisseur=99")).unwrap();
        assert!(Project::open(&bad_width).is_err());
    }

    #[test]
    fn undo_redo_clipboard_and_layer_flags_round_trip() {
        let mut project = Project::new(Profile::default());
        let label = project
            .edit(|theme| Ok::<_, ()>(theme.place_label("Hello".into(), crate::theme::Point { x: 60, y: 60 })))
            .unwrap();
        assert!(project.can_undo());
        assert!(!project.can_redo());
        assert!(project.undo());
        assert!(project.can_redo());
        assert!(project.theme.items.is_empty());
        assert!(project.redo());
        assert_eq!(project.theme.items.len(), 1);

        project.change(|theme| {
            theme.set_layer_visible(crate::theme::Layer::Item(label), false);
            theme.set_layer_locked(crate::theme::Layer::Item(label), true);
        });
        assert!(!project.can_redo());

        let encoded = encode_clipboard_items(&project.theme.extract_items(&[label])).unwrap();
        let decoded = decode_clipboard_items(&encoded).unwrap();
        assert_eq!(decoded.len(), 1);
        assert!(!decoded[0].visible);
        assert!(decoded[0].locked);

        let dir = tempfile::tempdir().unwrap();
        let saved = project.save(dir.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap();
        assert!(!reopened.theme.items[0].visible);
        assert!(reopened.theme.items[0].locked);
    }

    #[test]
    fn item_options_round_trip_for_native_and_imported_items() {
        use crate::theme::{Point, RadialStyle};

        let mut project = Project::new(Profile::default());
        project.change(|theme| {
            let cpu = theme.place_metric(Metric::Cpu, Point { x: 80, y: 60 });
            theme.apply_presentation(cpu, Presentation::Radial).unwrap();
            let item = theme.item_mut(cpu).unwrap();
            item.options.show_unit = Some(false);
            item.options.metric_label_text = Some("PROC".into());
            item.options.metric_label_color = Some([200, 180, 160]);
            item.options.radial = Some(RadialStyle {
                angle_start: 180,
                angle_end: 0,
                clockwise: true,
                width: Some(8),
                bar_background: Some([30, 40, 50]),
                show_text: true,
                font_color: Some([255, 255, 255]),
                angle_sep: 0,
                angle_steps: 10,
                ..RadialStyle::default()
            });
            let bar = theme.place_metric(Metric::Ram, Point { x: 80, y: 150 });
            theme.apply_presentation(bar, Presentation::Bar).unwrap();
            let bar_item = theme.item_mut(bar).unwrap();
            bar_item.options.bar_outline = true;
            bar_item.options.bar_track_color = Some([15, 25, 35]);

            let clock = theme.place_metric(Metric::Time, Point { x: 80, y: 240 });
            theme.item_mut(clock).unwrap().options.format = Some("HH:mm".into());
        });

        let dir = tempfile::tempdir().unwrap();
        let saved = project.save(dir.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap();
        let cpu = &reopened.theme.items[0];
        assert!(!cpu.show_unit());
        assert_eq!(cpu.metric_label_text(), Some("PROC"));
        assert_eq!(cpu.metric_label_color(), Some([200, 180, 160]));
        assert_eq!(cpu.radial_style().angle_start, 180);
        assert_eq!(cpu.radial_style().angle_end, 0);
        let ram = &reopened.theme.items[1];
        assert!(ram.bar_outline());
        assert_eq!(ram.bar_track_color(), [15, 25, 35]);
        let clock = &reopened.theme.items[2];
        assert_eq!(clock.format(), Some("HH:mm"));
        let yaml = crate::export::yaml(&reopened.theme);
        assert!(yaml.contains("TEXT: 'PROC'"));
        assert!(yaml.contains("BAR_OUTLINE: true"));
        assert!(yaml.contains("FORMAT: 'HH:mm'"));
        assert!(yaml.contains("ANGLE_START: 180"));
    }

    #[test]
    fn phase3_backdrop_shapes_and_image_layer_round_trip() {
        use crate::theme::Point;

        let mut project = Project::new(Profile::default());
        project.change(|theme| {
            theme.set_backdrop_fill(BackdropFill::LinearGradient {
                start: [10, 20, 30],
                end: [200, 100, 50],
                angle: 45,
            });
            let bg_img = Pixbuf::new(Colorspace::Rgb, false, 8, 16, 16).unwrap();
            bg_img.fill(0x3366_99ff);
            let mut bg = Background::new(bg_img, Rect::new(0, 0, 320, 480));
            bg.dim_opacity = 80;
            bg.blur_radius = 2;
            theme.background = Some(bg);
            theme.place_shape(
                Shape::Square,
                Point { x: 100, y: 100 },
                [255, 128, 0],
                ShapeStyle {
                    filled: true,
                    line_width: 3,
                    alpha: 150,
                    corner_radius: 18,
                },
            );
            let layer_img = Pixbuf::new(Colorspace::Rgb, true, 8, 20, 20).unwrap();
            layer_img.fill(0x00cc_88ff);
            let el = theme.place_image(
                ImageAsset::from_pixbuf(layer_img),
                Point { x: 160, y: 200 },
                Some("Logo".into()),
            );
            theme.set_image_opacity(el, 180).unwrap();
        });

        let dir = tempfile::tempdir().unwrap();
        let saved = project.save(dir.path()).unwrap().unwrap();
        let reopened = Project::open(&saved.path).unwrap();
        assert_eq!(
            reopened.theme.backdrop,
            BackdropFill::LinearGradient {
                start: [10, 20, 30],
                end: [200, 100, 50],
                angle: 45,
            }
        );
        let bg = reopened.theme.background.as_ref().unwrap();
        assert_eq!(bg.dim_opacity, 80);
        assert_eq!(bg.blur_radius, 2);
        assert_eq!(
            reopened.theme.items[0].content,
            Content::Shape(
                Shape::Square,
                ShapeStyle {
                    filled: true,
                    line_width: 3,
                    alpha: 150,
                    corner_radius: 18,
                }
            )
        );
        assert!(matches!(
            reopened.theme.items[1].content,
            Content::Image { opacity: 180, .. }
        ));
    }

    #[test]
    fn save_as_creates_new_file_and_refuses_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let mut project = Project::new(Profile::default());
        project.change(|theme| {
            theme.place_label("Hello".into(), crate::theme::Point { x: 40, y: 40 });
        });
        let first = project.save_as(dir.path(), "Alpha").unwrap();
        assert!(first.is_file());
        assert!(!project.is_dirty());
        assert_eq!(project.name().as_deref(), Some("Alpha"));
        assert!(project.save_as(dir.path(), "Alpha").is_err());
        let second = project.save_as(dir.path(), "Beta").unwrap();
        assert!(second.is_file());
        assert_ne!(first, second);
    }

    #[test]
    fn metadata_and_advanced_widget_options_round_trip() {
        let mut project = Project::default();
        project.change(|theme| {
            theme.set_author(Some("@tester"));
            theme.set_rgb_led(Some([12, 34, 56]));
            let cpu = theme.place_metric(Metric::Cpu, Point { x: 80, y: 60 });
            theme.item_mut(cpu).unwrap().options.min_size = Some(4);
            let bar = theme.place_metric(Metric::Ram, Point { x: 80, y: 120 });
            theme.apply_presentation(bar, Presentation::Bar).unwrap();
            theme.item_mut(bar).unwrap().options.reverse_direction = Some(true);
            let radial = theme.place_metric(Metric::Gpu, Point { x: 180, y: 180 });
            theme
                .apply_presentation(radial, Presentation::Radial)
                .unwrap();
            theme.item_mut(radial).unwrap().options.radial = Some(RadialStyle {
                angle_steps: 16,
                angle_sep: 4,
                text_offset: [3, -2],
                custom_bbox: Some([4, 6, 90, 92]),
                bar_decoration: RadialDecoration::Ellipse,
                ..RadialStyle::default()
            });
        });

        let encoded = project.encode().unwrap();
        let reopened = Project::decode(&encoded).unwrap();
        assert_eq!(reopened.theme.author.as_deref(), Some("@tester"));
        assert_eq!(reopened.theme.rgb_led, Some([12, 34, 56]));
        assert_eq!(reopened.theme.items[0].min_size(), Some(4));
        assert!(reopened.theme.items[1].reverse_direction());
        let r = reopened.theme.items[2].radial_style();
        assert_eq!(r.angle_steps, 16);
        assert_eq!(r.angle_sep, 4);
        assert_eq!(r.text_offset, [3, -2]);
        assert_eq!(r.custom_bbox, Some([4, 6, 90, 92]));
        assert_eq!(r.bar_decoration, RadialDecoration::Ellipse);
    }
}
