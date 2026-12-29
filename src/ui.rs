use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::appearance::Palette;
use crate::export;
use crate::i18n::{self, Message, tr};
use crate::metric::Scenario;
use crate::palette;
use crate::project::{self, Project};
use crate::python_bridge::{self, InstallRequest, LaunchError};
use crate::render::{
    CanvasMode, CanvasZoom, Viewport, draw_editor_with_live, draw_font_sample,
    draw_preview_surface, item_font_size, sample_theme_pixel,
};
use crate::sensors::{LiveCollector, LiveSnapshot};
use crate::settings::{LanguageChoice, Preferences};
use crate::templates;
use crate::theme::{
    self, Axis, BackdropFill, BlockStyleSnapshot, Color, Content, CustomSensor,
    DEFAULT_BACKDROP_COLOR, DEFAULT_SHAPE_LINE_WIDTH, Edge, Element, GeometryField, GridSettings,
    Guides, HistoryStyle, Item, Layer, LayerDrop, MAX_BLUR_RADIUS, MAX_CORNER_RADIUS,
    MAX_DIM_OPACITY, MAX_SHAPE_LINE_WIDTH, Metric, ObjectOperation, Point, Presentation, Profile,
    RadialDecoration, RadialStyle, Rect, ScreenFormat, Shape, ShapeStyle, Size, TextAlign, Theme,
    VerticalAlign, radial_text_rect,
};
use crate::theme_import;

mod about;
mod icons;
mod layers;
mod ribbon;

use self::icons::Icon;
use self::layers::LayerTree;

const GEOMETRY_FIELDS: [(GeometryField, Option<&str>, Message); 4] = [
    (GeometryField::X, Some("X"), Message::HorizontalPosition),
    (GeometryField::Y, Some("Y"), Message::VerticalPosition),
    (GeometryField::Width, None, Message::Width),
    (GeometryField::Height, None, Message::Height),
];

#[derive(Clone, Copy, glib::Boxed)]
#[boxed_type(name = "TuringDesignEditorTile")]
enum Tile {
    Metric(Metric),
    CustomMetric,
    Label,
    Shape(Shape),
    Color(Color),
    Layer(Layer),
}

#[derive(Clone, Copy)]
enum ObjectCommand {
    Arrange(ObjectOperation),
    Distribute(Axis),
    Group,
    Ungroup,
}

const ALIGN_COMMANDS: &[(Message, ObjectCommand)] = &[
    (
        Message::AlignLeft,
        ObjectCommand::Arrange(ObjectOperation::Horizontal(Edge::Start)),
    ),
    (
        Message::CenterHorizontally,
        ObjectCommand::Arrange(ObjectOperation::Horizontal(Edge::Center)),
    ),
    (
        Message::AlignRight,
        ObjectCommand::Arrange(ObjectOperation::Horizontal(Edge::End)),
    ),
    (
        Message::AlignTop,
        ObjectCommand::Arrange(ObjectOperation::Vertical(Edge::Start)),
    ),
    (
        Message::CenterVertically,
        ObjectCommand::Arrange(ObjectOperation::Vertical(Edge::Center)),
    ),
    (
        Message::AlignBottom,
        ObjectCommand::Arrange(ObjectOperation::Vertical(Edge::End)),
    ),
];

const SIZE_COMMANDS: &[(Message, ObjectCommand)] = &[
    (
        Message::CopyWidth,
        ObjectCommand::Arrange(ObjectOperation::SameWidth),
    ),
    (
        Message::CopyHeight,
        ObjectCommand::Arrange(ObjectOperation::SameHeight),
    ),
    (
        Message::CopySize,
        ObjectCommand::Arrange(ObjectOperation::SameSize),
    ),
];

const DISTRIBUTE_COMMANDS: &[(Message, ObjectCommand)] = &[
    (
        Message::DistributeHorizontally,
        ObjectCommand::Distribute(Axis::Horizontal),
    ),
    (
        Message::DistributeVertically,
        ObjectCommand::Distribute(Axis::Vertical),
    ),
];

struct Editor {
    window: glib::WeakRef<gtk::ApplicationWindow>,
    style: RefCell<gtk::CssProvider>,
    workspace: glib::WeakRef<gtk::Box>,
    project: RefCell<Project>,
    preferences: RefCell<Preferences>,
    live_collector: RefCell<LiveCollector>,
    live_snapshot: RefCell<Option<LiveSnapshot>>,
    live_timer: RefCell<Option<glib::SourceId>>,
    drag: RefCell<Option<Drag>>,
    save_action: gio::SimpleAction,
    undo_action: gio::SimpleAction,
    redo_action: gio::SimpleAction,
    clipboard_items: RefCell<Vec<Item>>,
    clipboard_style: RefCell<Option<BlockStyleSnapshot>>,
    marquee: Cell<Option<Rect>>,
    eyedropper_active: Cell<bool>,
    align_action: gio::SimpleAction,
    size_action: gio::SimpleAction,
    distribute_action: gio::SimpleAction,
    group_action: gio::SimpleAction,
    ungroup_action: gio::SimpleAction,
    selection: RefCell<Vec<Element>>,
    selection_hint: glib::WeakRef<gtk::Label>,
    geometry: [glib::WeakRef<gtk::Entry>; 4],
    aspect_lock: glib::WeakRef<gtk::ToggleButton>,
    temporary_aspect_lock: Cell<bool>,
    syncing_geometry: Cell<bool>,
    blocks: BlockControls,
    checks: ThemeChecks,
    preview: Cell<Option<Scenario>>,
    preview_button: glib::WeakRef<gtk::ToggleButton>,
    show_outlines: Cell<bool>,
    draw_color: Cell<Color>,
    draw_filled: Cell<bool>,
    draw_line_width: Cell<i32>,
    draw_alpha: Cell<u8>,
    draw_corner_radius: Cell<i32>,
    guides: Cell<Guides>,
    zoom: Cell<CanvasZoom>,
    zoom_level: glib::WeakRef<gtk::Label>,
    space_held: Cell<bool>,
    pan: Cell<Option<CanvasZoom>>,
    area: glib::WeakRef<gtk::DrawingArea>,
    empty: glib::WeakRef<gtk::Box>,
    profile: glib::WeakRef<gtk::Label>,
    profile_menu: glib::WeakRef<gtk::DropDown>,
    orientation_action: gio::SimpleAction,
    project_name: glib::WeakRef<gtk::Label>,
    modified_indicator: glib::WeakRef<gtk::Label>,
    layers: LayerTree,
    status: glib::WeakRef<gtk::Label>,
}

impl Editor {
    /// Persists `preferences` and refreshes the application palette when it changes.
    /// - `preferences`: updated preferences to save and store on `self`.
    fn save_preferences(&self, preferences: Preferences) -> std::io::Result<()> {
        preferences.save()?;
        let previous = self.preferences.replace(preferences.clone()).palette;
        // Rebuild and swap the CSS provider only when the palette actually changed.
        if previous != preferences.palette {
            let next = gtk::CssProvider::new();
            preferences.palette.apply(&next);
            // Attach the new provider to the active display before removing the old one.
            if let Some(display) = gdk::Display::default() {
                gtk::style_context_add_provider_for_display(
                    &display,
                    &next,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
                let old = self.style.replace(next);
                gtk::style_context_remove_provider_for_display(&display, &old);
            } else {
                // Keep the provider stored even when no display is available yet.
                *self.style.borrow_mut() = next;
            }
            // Update the window palette CSS class so theme styles refresh.
            if let Some(window) = self.window.upgrade() {
                window.remove_css_class(&format!("palette-{}", previous.key()));
                window.add_css_class(&format!("palette-{}", preferences.palette.key()));
                window.queue_draw();
            }
            // Redraw the workspace background to match the new palette.
            if let Some(workspace) = self.workspace.upgrade() {
                workspace.queue_draw();
            }
            self.draw();
        }
        Ok(())
    }

    /// Appends `path` to the recent-files list in `self` and saves preferences.
    /// - `path`: file path to record in recent history.
    fn record_recent_path(&self, path: &Path) {
        let mut prefs = self.preferences.borrow().clone();
        prefs.record_recent(path);
        // Choice: ignore persistence errors when updating recent history opportunistically.
        let _ = self.save_preferences(prefs);
    }

    /// Starts or stops the live preview polling timer on `self` based on the active scenario.
    fn sync_live_timer(self: &Rc<Self>) {
        let want_live = self.preview.get() == Some(Scenario::Live);
        // Stop polling when live preview is no longer active.
        if !want_live {
            self.stop_live_timer();
            return;
        }
        // Keep the existing timer running if it is already scheduled.
        if self.live_timer.borrow().is_some() {
            return;
        }
        let first = self.live_collector.borrow_mut().sample();
        *self.live_snapshot.borrow_mut() = Some(first);
        self.draw();
        let edit = Rc::downgrade(self);
        // Choice: poll live system metrics once per second to balance freshness and overhead.
        let id = glib::timeout_add_seconds_local(1, move || {
            // Stop the timer once the editor has been dropped.
            let Some(edit) = edit.upgrade() else {
                return glib::ControlFlow::Break;
            };
            // Clear the timer handle and exit if preview mode changed.
            if edit.preview.get() != Some(Scenario::Live) {
                edit.live_timer.borrow_mut().take();
                return glib::ControlFlow::Break;
            }
            let snap = edit.live_collector.borrow_mut().sample();
            *edit.live_snapshot.borrow_mut() = Some(snap);
            edit.draw();
            glib::ControlFlow::Continue
        });
        *self.live_timer.borrow_mut() = Some(id);
    }

    /// Cancels the active live preview timer on `self` if one is scheduled.
    fn stop_live_timer(&self) {
        // Remove the GLib timeout source when a live timer is registered.
        if let Some(id) = self.live_timer.borrow_mut().take() {
            id.remove();
        }
    }

    /// Saves the current project on `self` under `new_name` and returns a status message.
    /// - `new_name`: target project name for the new file.
    fn save_as_project(&self, new_name: &str) -> Result<String, String> {
        self.cancel_drag();
        let result = self
            .project
            .borrow_mut()
            .save_as(&project::directory(), new_name);
        // Report the saved name on success or propagate the I/O error message.
        match result {
            // Record the new path and refresh save-related UI state.
            Ok(path) => {
                self.record_recent_path(&path);
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.update_save_state();
                Ok(tr!(ProjectSavedAs, name = name))
            }
            // Convert save failures into a displayable error string.
            Err(error) => Err(error.to_string()),
        }
    }

    /// Exports the current theme on `self` and runs the Python install-and-test bridge.
    fn install_and_test_python(self: &Rc<Self>) {
        // Abort when no Turing Python installation directory is configured.
        let Some(root) = self.preferences.borrow().turing_python_path.clone() else {
            self.message(tr!(PythonMissingPath), true);
            return;
        };
        // Reject configured paths that do not exist on disk.
        if matches!(
            std::fs::metadata(&root),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound
        ) {
            self.message(tr!(PythonMissingPath), true);
            return;
        }
        self.cancel_drag();
        let (theme, name) = {
            let project = self.project.borrow();
            (project.theme.clone(), project.name())
        };
        // Abort and show an error if creating the staging directory fails.
        let staging = match tempfile::Builder::new()
            .prefix("turing-install-")
            .tempdir()
        {
            // Use the freshly created temporary directory for staging.
            Ok(dir) => dir,
            // Surface directory creation failures in the status bar.
            Err(error) => {
                self.message(&tr!(ExportError, error = error), true);
                return;
            }
        };
        // Export the theme into the staging directory before elevation.
        let staged_dir = match export::export(&theme, staging.path(), name.as_deref()) {
            // Keep the exported theme folder path for the install request.
            Ok(dir) => dir,
            // Surface export failures in the status bar.
            Err(error) => {
                self.message(&tr!(ExportError, error = error), true);
                return;
            }
        };
        let folder_name = staged_dir
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Notify the user before requesting elevated privileges.
        if !python_bridge::is_running_as_root() {
            self.message(tr!(PythonElevating), false);
        }
        let request = InstallRequest {
            root,
            staged_dir,
            folder_name,
        };
        let editor = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            // Choice: run blocking installation and privilege elevation off the GTK main thread.
            let result = gio::spawn_blocking(move || {
                python_bridge::run_install_and_test(request, staging)
            })
            .await
            // Fallback: treat join failures as a cancelled elevation request.
            .unwrap_or_else(|_| Err(LaunchError::simple(tr!(PythonElevationCancelled))));
            // Update status UI only if the editor is still alive.
            if let Some(editor) = editor.upgrade() {
                // Display either the success notice or the detailed error message.
                match result {
                    // Show the bridge completion message as a normal status notice.
                    Ok(msg) => editor.message(&msg, false),
                    // Show the failure message along with optional diagnostic details.
                    Err(err) => {
                        editor.message_with_details(&err.message, err.details.as_deref(), true)
                    }
                }
            }
        });
    }

    /// Computes the current canvas `Viewport` for `self` inside `widget`.
    /// - `widget`: widget whose dimensions define the drawable canvas area.
    fn viewport(&self, widget: &impl IsA<gtk::Widget>) -> Viewport {
        self.zoom.get().viewport(
            Size::new(widget.width(), widget.height()),
            self.project.borrow().theme.profile.size(),
        )
    }

    /// Shows a status `message` on `self` without tooltip details.
    /// - `message`: text to display in the status label.
    /// - `error`: whether to style the message as an error.
    fn message(&self, message: &str, error: bool) {
        self.message_with_details(message, None, error);
    }

    /// Shows a status `message` on `self` with optional tooltip `details`.
    /// - `message`: text to display in the status label.
    /// - `details`: optional extra detail text for the tooltip.
    /// - `error`: whether to style the message as an error.
    fn message_with_details(&self, message: &str, details: Option<&str>, error: bool) {
        // Update the status label only while it is still attached.
        if let Some(status) = self.status.upgrade() {
            set_status_with_tooltip(&status, message, details, error);
        }
    }

    /// Schedules a redraw of the canvas drawing area on `self`.
    fn draw(&self) {
        // Queue a redraw when the drawing area is still alive.
        if let Some(area) = self.area.upgrade() {
            area.queue_draw();
        }
    }

    /// Updates the zoom percentage label on `self` from the current viewport scale.
    fn update_zoom_level(&self) {
        // Skip updating until both widgets exist and have a valid layout size.
        if let (Some(area), Some(label)) = (self.area.upgrade(), self.zoom_level.upgrade())
            && area.width() > 0
            && area.height() > 0
        {
            let percent = (self.viewport(&area).scale * 100.0).round() as u32;
            label.set_label(&tr!(ZoomPercent, percent = percent));
        }
    }

    /// Sets the canvas `zoom` mode on `self`, updates the zoom label, and redraws.
    /// - `zoom`: new zoom state to apply.
    fn set_zoom(&self, zoom: CanvasZoom) {
        self.zoom.set(zoom);
        self.update_zoom_level();
        self.draw();
    }

    /// Adjusts canvas zoom on `self` from a scroll `delta` around `cursor`.
    /// - `area`: current canvas widget size in pixels.
    /// - `cursor`: optional pointer position used as the zoom anchor.
    /// - `delta`: scroll step used to zoom in or out.
    fn scroll_zoom(&self, area: Size, cursor: Option<(f64, f64)>, delta: f64) {
        // Choice: fall back to the canvas center when no cursor coordinate is provided.
        let center = (f64::from(area.width) / 2.0, f64::from(area.height) / 2.0);
        let screen = self.project.borrow().theme.profile.size();
        self.set_zoom(
            self.zoom
                .get()
                .scrolled(area, screen, cursor.unwrap_or(center), delta),
        );
    }

    /// Tracks whether the space key is `held` on `self` and updates the pan cursor.
    /// - `held`: whether the spacebar is currently pressed.
    fn set_space_held(&self, held: bool) {
        // Update the cursor only when state changed and no drag is active.
        if self.space_held.replace(held) != held
            && self.drag.borrow().is_none()
            && let Some(area) = self.area.upgrade()
        {
            area.set_cursor_from_name((held && self.zoom.get().is_zoomed_in()).then_some("grab"));
        }
    }

    /// Synchronizes undo, redo, save actions, project labels, and window title on `self`.
    pub(super) fn update_save_state(&self) {
        let project = self.project.borrow();
        let dirty = project.is_dirty();
        let can_save = project.can_save();
        // Choice: disable undo and redo while preview mode is active.
        let can_undo = self.preview.get().is_none() && project.can_undo();
        let can_redo = self.preview.get().is_none() && project.can_redo();
        let raw_name = project.name();
        let has_name = raw_name.is_some();
        let display_name = raw_name
            .clone()
            .unwrap_or_else(|| tr!(NewProject).to_owned());
        let tooltip = project
            .path()
            .map(|path| path.to_string_lossy().into_owned())
            .or(raw_name);
        drop(project);

        self.undo_action.set_enabled(can_undo);
        self.redo_action.set_enabled(can_redo);
        self.save_action.set_enabled(can_save);
        // Reflect the active project name and path tooltip in the header.
        if let Some(label) = self.project_name.upgrade() {
            label.set_label(&display_name);
            label.set_tooltip_text(tooltip.as_deref());
        }
        // Show the unsaved marker only when the project has pending changes.
        if let Some(indicator) = self.modified_indicator.upgrade() {
            indicator.set_visible(dirty);
        }
        // Build the window title from dirty state and whether the project is named.
        if let Some(window) = self.window.upgrade() {
            // Append the localized modified marker for unsaved projects.
            let window_title = if dirty {
                format!(
                    "{display_name} {} — Turing Screen Design",
                    tr!(ModifiedSuffix)
                )
            } else if has_name {
                // Display the saved project name without a modified marker.
                format!("{display_name} — Turing Screen Design")
            } else {
                // Show only the application name for an unnamed clean project.
                String::from("Turing Screen Design")
            };
            window.set_title(Some(&window_title));
        }
    }

    /// Cancels any active drag and saves the current project on `self`, returning `true` on success.
    fn save_now(&self) -> bool {
        self.cancel_drag();
        let result = self.project.borrow_mut().save(&project::directory());
        // Update recent files, UI state, and status feedback from the save outcome.
        match result {
            // Handle a save that wrote a file to disk.
            Ok(Some(saved)) => {
                let name = self.project.borrow().name().unwrap_or_else(|| {
                    saved
                        .path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
                // Distinguish copied saves from in-place saves in the status message.
                let verb = if saved.copied {
                    tr!(CopySaved)
                } else {
                    // Report standard in-place saves.
                    tr!(Saved)
                };
                self.record_recent_path(&saved.path);
                self.update_save_state();
                self.message(&format!("{verb} · {name}"), false);
                true
            }
            // Treat a no-op save as successful after refreshing UI state.
            Ok(None) => {
                self.update_save_state();
                true
            }
            // Report save errors and return failure.
            Err(error) => {
                self.update_save_state();
                self.message(&tr!(SaveError, error = error), true);
                false
            }
        }
    }

    /// Renames the current project on `self` to `new_name` and returns the resulting stem.
    /// - `new_name`: requested new project name.
    fn rename_project(&self, new_name: &str) -> Result<String, String> {
        self.cancel_drag();
        let result = self
            .project
            .borrow_mut()
            .rename(&project::directory(), new_name);
        // Update history and UI on rename success or map errors to user text.
        match result {
            // Record the renamed file path and refresh save state.
            Ok(path) => {
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                self.record_recent_path(&path);
                self.update_save_state();
                Ok(name)
            }
            // Preserve validation error messages verbatim and wrap other I/O errors.
            Err(error) => Err(
                // Surface invalid names and collisions directly without extra wrapping.
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::InvalidData | std::io::ErrorKind::AlreadyExists
                ) {
                    error.to_string()
                } else {
                    // Wrap unexpected filesystem errors in the localized rename template.
                    tr!(RenameError, error = error)
                },
            ),
        }
    }

    /// Stops live preview polling on `self` and deactivates the preview toggle button.
    fn exit_preview(&self) {
        self.stop_live_timer();
        // Deactivate the button only when it is still alive and toggled on.
        if let Some(button) = self.preview_button.upgrade()
            && button.is_active()
        {
            button.set_active(false);
        }
    }

    /// Opens a project file or imports a theme at `path` into `self`.
    /// - `path`: file or directory path to open or import.
    fn open_path(self: &Rc<Self>, path: &Path) -> Result<String, String> {
        // Route project files to project loading and other paths to theme import.
        if project::is_project(path) {
            self.switch_project(Some(path))
        } else {
            // Fall back to importing external theme formats.
            self.import_theme(path)
        }
    }

    /// Replaces the active project on `self` with `path`, or creates a new project when `None`.
    /// - `path`: optional path to an existing project to open.
    fn switch_project(self: &Rc<Self>, path: Option<&Path>) -> Result<String, String> {
        self.cancel_drag();
        // Load the requested project or initialize a blank one with the preferred profile.
        let project = match path {
            // Open the project file and localize any read error.
            Some(path) => Project::open(path).map_err(|error| tr!(OpenError, error = error))?,
            // Create a new empty project using the saved default profile.
            None => Project::new(self.preferences.borrow().profile),
        };
        let detached = path.is_some() && project.path().is_none();
        // Remember only projects that have an associated saved path.
        if let Some(saved_path) = project.path() {
            self.record_recent_path(saved_path);
        }
        // Pick status text for detached imports, opened projects, or new blanks.
        let message = if detached {
            tr!(ThemeImported)
        } else if path.is_some() {
            // Report that an existing project file was opened.
            tr!(ProjectOpened)
        } else {
            // Keep the status bar quiet when starting a fresh blank project.
            ""
        };
        self.show_project(project);
        Ok(message.into())
    }

    /// Imports an external theme from `path` into a new project on `self`.
    /// - `path`: path to the theme archive or directory to import.
    fn import_theme(self: &Rc<Self>, path: &Path) -> Result<String, String> {
        let imported = theme_import::load(path)?;
        self.cancel_drag();
        let project = Project::from_imported(imported.theme, imported.name);
        self.show_project(project);
        // Report skipped item count only when parts of the theme could not be imported.
        Ok(if imported.skipped == 0 {
            tr!(ThemeImported).into()
        } else {
            // Warn the user when some imported items were skipped.
            tr!(ThemeImportedSkipped, count = imported.skipped)
        })
    }

    /// Exports the current project theme on `self` into the directory `path`.
    /// - `path`: destination directory for the exported theme.
    fn export_to(self: &Rc<Self>, path: &Path) -> Result<String, String> {
        // Reject non-directory paths before starting export.
        if !path.is_dir() {
            return Err(tr!(ChooseExportFolder).into());
        }
        self.cancel_drag();
        let project = self.project.borrow();
        let name = project.name();
        let directory = export::export(&project.theme, path, name.as_deref())
            .map_err(|error| tr!(ExportError, error = error))?;
        Ok(tr!(ThemeCreated, path = directory.display()))
    }

    /// Loads a background image from `path` into the active theme on `self`.
    /// - `path`: path to the image file to use as background.
    fn load_background(self: &Rc<Self>, path: &Path) -> Result<String, String> {
        self.cancel_drag();
        self.project
            .borrow_mut()
            .edit(|theme| theme.load_background(path))?;
        self.select(Some(Element::Background));
        self.refresh();
        self.update_save_state();
        Ok(tr!(BackgroundLoaded).into())
    }

    /// Loads an image layer from `path` into the active theme on `self` at `center`.
    /// - `path`: path to the image file to insert.
    /// - `center`: optional placement center; defaults to the screen midpoint.
    fn load_image_layer(self: &Rc<Self>, path: &Path, center: Option<Point>) -> Result<String, String> {
        self.cancel_drag();
        // Choice: center newly added image layers when no drop position is given.
        let point = center.unwrap_or_else(|| {
            let s = self.project.borrow().theme.profile.size();
            Point {
                x: s.width / 2,
                y: s.height / 2,
            }
        });
        let element = self
            .project
            .borrow_mut()
            .edit(|theme| theme.load_image_layer(path, point))?;
        self.select(Some(element));
        self.refresh();
        self.update_save_state();
        Ok(tr!(ImageLayer).into())
    }

    /// Installs `project` as the active project on `self` and resets editor view state.
    /// - `project`: project instance to display in the editor.
    fn show_project(self: &Rc<Self>, project: Project) {
        *self.project.borrow_mut() = project;
        self.selection.borrow_mut().clear();
        self.layers.reset_collapsed();
        self.temporary_aspect_lock.set(true);
        self.zoom.set(CanvasZoom::default());
        self.exit_preview();
        self.refresh();
    }

    /// Undoes the most recent edit on `self`.
    fn undo(self: &Rc<Self>) {
        self.apply_history_step(true);
    }

    /// Redoes the most recently undone edit on `self`.
    fn redo(self: &Rc<Self>) {
        self.apply_history_step(false);
    }

    /// Applies an undo or redo step on `self` and reconciles the selection.
    /// - `is_undo`: `true` to undo the last change, or `false` to redo.
    fn apply_history_step(self: &Rc<Self>, is_undo: bool) {
        self.cancel_drag();
        let mut project = self.project.borrow_mut();
        let profile = project.theme.profile;
        // Execute the requested history direction on the project.
        let changed = if is_undo {
            project.undo()
        } else {
            // Step forward in history when redoing.
            project.redo()
        };
        // Return early when history had no step to apply.
        if !changed {
            return;
        }
        // Reset zoom if stepping history changed the screen profile.
        if project.theme.profile != profile {
            self.zoom.set(CanvasZoom::default());
        }
        let mut selected = self.selection.borrow_mut();
        let mut restored = Vec::new();
        let mut seen = HashSet::new();
        for &element in selected.iter().rev() {
            // Keep surviving elements and expand each to its full selection unit.
            if !seen.contains(&element) && project.theme.rect(element).is_some() {
                restored.extend(
                    project
                        .theme
                        .selection_unit(element)
                        .into_iter()
                        .rev()
                        .filter(|&member| seen.insert(member)),
                );
            }
        }
        restored.reverse();
        // Re-enable aspect locking when the restored selection changed.
        if *selected != restored {
            self.temporary_aspect_lock.set(true);
        }
        *selected = restored;
        drop(selected);
        drop(project);
        self.refresh();
        self.update_save_state();
        // Show localized feedback matching the history direction.
        self.message(if is_undo { tr!(ChangeUndone) } else { tr!(Redo) }, false);
    }

    /// Copies the currently selected elements on `self` to the internal and system clipboards.
    fn copy_selection(&self) {
        let selected = self.selection.borrow();
        let items = self.project.borrow().theme.extract_items(&selected);
        // Ignore copy when nothing eligible is selected.
        if items.is_empty() {
            return;
        }
        // Mirror encoded items to the system clipboard when available.
        if let Ok(encoded) = project::encode_clipboard_items(&items)
            && let Some(display) = gdk::Display::default()
        {
            display.clipboard().set_text(&encoded);
        }
        *self.clipboard_items.borrow_mut() = items;
        self.message(tr!(CopiedSelection), false);
    }

    /// Copies the selected elements on `self` and removes them from the theme.
    fn cut_selection(self: &Rc<Self>) {
        self.copy_selection();
        let selected = self.selection.borrow().clone();
        // Remove only when the selection is non-empty.
        if !selected.is_empty() {
            self.remove_elements(&selected);
        }
    }

    /// Pastes items from the system or internal clipboard into the active theme on `self`.
    fn paste_clipboard(self: &Rc<Self>) {
        // Ignore paste while preview mode is active.
        if self.preview.get().is_some() {
            return;
        }
        let editor = Rc::clone(self);
        // Read the system clipboard asynchronously when a display is present.
        if let Some(display) = gdk::Display::default() {
            display.clipboard().read_text_async(
                gio::Cancellable::NONE,
                move |result| {
                    // Fall back to the in-memory clipboard if system text is empty or invalid.
                    let items = result
                        .ok()
                        .flatten()
                        .and_then(|text| project::decode_clipboard_items(text.as_str()).ok())
                        .filter(|items| !items.is_empty())
                        .unwrap_or_else(|| editor.clipboard_items.borrow().clone());
                    // Do nothing when neither clipboard contains valid items.
                    if items.is_empty() {
                        return;
                    }
                    let mut pasted = Vec::new();
                    editor.project.borrow_mut().change(|theme| {
                        // Choice: offset pasted items by 12 pixels so duplicates remain visible.
                        pasted = theme.paste_items(&items, Point { x: 12, y: 12 });
                    });
                    // Select newly pasted items and refresh the UI.
                    if !pasted.is_empty() {
                        *editor.selection.borrow_mut() = pasted;
                        editor.refresh();
                        editor.update_save_state();
                        editor.message(tr!(PastedSelection), false);
                    }
                },
            );
        }
    }

    /// Stores the style snapshot of the last inspected selected block on `self`.
    fn copy_style(&self) {
        let selected = self.selection.borrow();
        let project = self.project.borrow();
        let snapshot = inspected_blocks(&project.theme, &selected)
            .last()
            .and_then(|&element| project.theme.item(element))
            .map(Item::style_snapshot);
        // Save the snapshot and notify only when a styleable item is selected.
        if let Some(snapshot) = snapshot {
            *self.clipboard_style.borrow_mut() = Some(snapshot);
            self.message(tr!(CopiedStyle), false);
        }
    }

    /// Applies the copied style snapshot on `self` to the current selection.
    fn paste_style(self: &Rc<Self>) {
        // Ignore style paste while preview mode is active.
        if self.preview.get().is_some() {
            return;
        }
        // Warn when no style snapshot has been copied yet.
        let Some(snapshot) = self.clipboard_style.borrow().clone() else {
            self.message(tr!(NoStyleCopied), true);
            return;
        };
        let selected = self.selection.borrow().clone();
        // Return early when there are no selected elements to update.
        if selected.is_empty() {
            return;
        }
        self.project.borrow_mut().change(|theme| {
            theme.apply_style_snapshot(&selected, &snapshot);
        });
        self.refresh();
        self.update_save_state();
        self.message(tr!(PastedStyle), false);
    }

    /// Toggles the visibility flag of `layer` in the active theme on `self`.
    /// - `layer`: layer whose visibility should be inverted.
    fn toggle_layer_visible(self: &Rc<Self>, layer: Layer) {
        // Ignore layer edits while preview mode is active.
        if self.preview.get().is_some() {
            return;
        }
        self.cancel_drag();
        let target = !self.project.borrow().theme.is_layer_visible(layer);
        self.project.borrow_mut().change(|theme| {
            theme.set_layer_visible(layer, target);
        });
        self.refresh();
        self.update_save_state();
    }

    /// Toggles the lock flag of `layer` on `self` and deselects newly locked elements.
    /// - `layer`: layer whose lock state should be inverted.
    fn toggle_layer_locked(self: &Rc<Self>, layer: Layer) {
        // Ignore layer edits while preview mode is active.
        if self.preview.get().is_some() {
            return;
        }
        self.cancel_drag();
        let target = !self.project.borrow().theme.is_layer_locked(layer);
        self.project.borrow_mut().change(|theme| {
            theme.set_layer_locked(layer, target);
        });
        // Drop locked elements from the active selection when locking a layer.
        if target {
            let mut selected = self.selection.borrow_mut();
            let theme = &self.project.borrow().theme;
            selected.retain(|&el| !theme.is_element_locked(el));
        }
        self.refresh();
        self.update_save_state();
    }

    /// Aborts any active marquee, pan, or element drag operation on `self` and restores state.
    fn cancel_drag(&self) {
        self.marquee.set(None);
        // Clear any pan cursor override when cancelling an active pan.
        if self.pan.take().is_some()
            && let Some(area) = self.area.upgrade()
        {
            area.set_cursor_from_name(None);
        }
        // Revert in-progress transforms and reset drag UI state.
        if let Some(drag) = self.drag.borrow_mut().take() {
            // Restore the pre-drag theme snapshot when cancelling a move or resize.
            if let DragKind::MoveResize { before, .. } = drag.kind {
                self.project.borrow_mut().theme = *before;
            }
            self.guides.set(Guides::default());
            // Clear any drag cursor override once the drag is cancelled.
            if let Some(area) = self.area.upgrade() {
                area.set_cursor_from_name(None);
            }
            self.update_selection();
        }
    }

    /// Switches the active theme on `self` to `profile` and resets the zoom level.
    /// - `profile`: target screen profile to apply.
    fn change_profile(self: &Rc<Self>, profile: Profile) {
        // Skip redundant work when the requested profile is already active.
        if self.project.borrow().theme.profile == profile {
            return;
        }
        self.cancel_drag();
        self.project
            .borrow_mut()
            .change(|theme| theme.change_profile(profile));
        // Choice: reset zoom when the canvas dimensions or orientation change.
        self.zoom.set(CanvasZoom::default());
        self.refresh();
        self.update_save_state();
    }

    /// Synchronizes profile labels, empty state, panels, menus, zoom, selection, and save state on `self`.
    fn refresh(self: &Rc<Self>) {
        let project = self.project.borrow();
        let theme = &project.theme;
        let current = theme.profile;
        let size = current.size();
        // Update the profile dimension button and visible-area tooltip if still alive.
        if let Some(profile) = self.profile.upgrade() {
            profile.set_label(&format!("{} × {} px", size.width, size.height));
            let visible = theme.profile.visible_size();
            // Choice: only show the visible-area tooltip when part of the screen is clipped.
            let detail = (visible != size)
                .then(|| tr!(VisibleArea, width = visible.width, height = visible.height));
            profile.set_tooltip_text(detail.as_deref());
        }
        // Show the empty-canvas overlay only while editing an empty theme.
        if let Some(empty) = self.empty.upgrade() {
            empty.set_visible(self.preview.get().is_none() && theme.is_empty());
        }
        self.layers.refresh(self, theme);
        self.blocks.update_palette(theme, self);
        drop(project);
        let screen_index = current.screen().index();
        // Sync the screen dropdown only when its selection differs to avoid feedback loops.
        if let Some(menu) = self.profile_menu.upgrade()
            && menu.selected() != screen_index
        {
            menu.set_selected(screen_index);
        }
        self.orientation_action
            .set_state(&current.orientation().to_variant());
        self.update_zoom_level();
        self.update_selection();
        self.update_save_state();
    }

    /// Replaces the current selection on `self` with the full selection unit for `selection`.
    /// - `selection`: element to select, or `None` to clear the selection.
    fn select(&self, selection: Option<Element>) {
        // Choice: default transient aspect-ratio lock to enabled on each new selection.
        self.temporary_aspect_lock.set(true);
        *self.selection.borrow_mut() = selection.map_or_else(Vec::new, |element| {
            self.project.borrow().theme.selection_unit(element)
        });
        self.update_selection();
    }

    /// Toggles `element` and its selection unit in the current selection on `self`.
    /// - `element`: element whose selection unit should be added or removed.
    fn toggle_selection(&self, element: Element) {
        // Keep the background mutually exclusive with foreground items.
        if element == Element::Background {
            self.select(Some(element));
            return;
        }
        let unit = self.project.borrow().theme.selection_unit(element);
        let mut selected = self.selection.borrow_mut();
        // Choice: drop any existing background selection before toggling foreground items.
        selected.retain(|&selected| selected != Element::Background);
        // Remove the full unit when already selected, otherwise add it.
        if selected.contains(&element) {
            selected.retain(|member| !unit.contains(member));
        } else {
            // Add every member of the toggled element's selection unit.
            selected.extend(unit);
        }
        // Choice: default transient aspect-ratio lock to enabled when the selection changes.
        self.temporary_aspect_lock.set(true);
        drop(selected);
        self.update_selection();
    }

    /// Updates action availability, layers, selection hint, geometry, inspector blocks, checks, and canvas for `self`.
    fn update_selection(&self) {
        let selected = self.selection.borrow();
        let project = self.project.borrow();
        let theme = &project.theme;
        let editing = self.preview.get().is_none();
        self.undo_action.set_enabled(editing && project.can_undo());
        self.redo_action.set_enabled(editing && project.can_redo());
        self.layers.update_selection(theme, &selected);
        let multiple = selected.len() > 1;
        let single_group = multiple && theme.is_single_group(&selected);
        self.align_action.set_enabled(editing && multiple);
        self.size_action.set_enabled(editing && multiple);
        // Choice: require at least three selected items for even distribution.
        self.distribute_action
            .set_enabled(editing && selected.len() >= 3);
        // Choice: allow grouping only when multiple items are not already one group.
        self.group_action
            .set_enabled(editing && multiple && !single_group);
        self.ungroup_action.set_enabled(
            editing
                && selected
                    .iter()
                    .any(|&element| theme.group_of(element).is_some()),
        );
        // Refresh the footer selection summary label when the widget is still alive.
        if let Some(hint) = self.selection_hint.upgrade() {
            let reference = selected
                .last()
                .and_then(|element| theme.items.iter().find(|item| item.element() == *element));
            // Show a group or multi-selection summary when more than one item is selected.
            if multiple && let Some(reference) = reference {
                // Pick group wording when the selection matches a single group.
                let text = if single_group {
                    tr!(
                        GroupStatus,
                        count = selected.len(),
                        item = reference.layer_name()
                    )
                } else {
                    // Use generic multi-selection wording for mixed or ungrouped items.
                    tr!(
                        SelectionStatus,
                        count = selected.len(),
                        item = reference.layer_name()
                    )
                };
                hint.set_label(&text);
                hint.set_tooltip_text(Some(&text));
            } else {
                // Fall back to the default multi-selection hint for zero or one item.
                hint.set_label(tr!(MultiSelection));
                hint.set_tooltip_text(None);
            }
        }
        self.update_geometry(theme, &selected);
        self.blocks.update(theme, &inspected_blocks(theme, &selected));
        self.checks.update(theme);
        self.draw();
    }

    /// Stores `color` as the active draw color on `self` and applies it to selected items when editing.
    /// - `color`: new foreground color to store and apply.
    fn set_draw_color(self: &Rc<Self>, color: Color) {
        self.draw_color.set(color);
        // Do not mutate the theme while preview mode is active.
        if self.preview.get().is_some() {
            return;
        }
        let selected: Vec<Element> = self
            .selection
            .borrow()
            .iter()
            .copied()
            // Apply color changes only to foreground items, skipping the background.
            .filter(|element| matches!(element, Element::Item(_)))
            .collect();
        // Keep only the stored draw color when no foreground items are selected.
        if selected.is_empty() {
            return;
        }
        self.cancel_drag();
        let result = self.project.borrow_mut().edit(|theme| {
            for element in selected {
                theme.apply_color(element, color)?;
            }
            Ok::<(), String>(())
        });
        match result {
            // Refresh UI and clear the status message after a successful color edit.
            Ok(()) => {
                self.refresh();
                self.update_save_state();
                self.message("", false);
            }
            // Restore selection display and report the error on failure.
            Err(error) => {
                self.update_selection();
                self.message(&error, true);
            }
        }
    }

    /// Stores `filled` as the active shape fill mode on `self` and applies it to selected fillable shapes.
    /// - `filled`: whether shapes should be drawn filled instead of outlined.
    fn set_draw_filled(self: &Rc<Self>, filled: bool) {
        self.draw_filled.set(filled);
        // Do not mutate the theme while preview mode is active.
        if self.preview.get().is_some() {
            return;
        }
        let selected: Vec<Element> = {
            let project = self.project.borrow();
            self.selection
                .borrow()
                .iter()
                .copied()
                // Restrict updates to selected items that support a shape fill flag.
                .filter(|&element| {
                    project
                        .theme
                        .item(element)
                        .is_some_and(Item::has_shape_fill)
                })
                .collect()
        };
        // Return early when no fillable shapes are selected.
        if selected.is_empty() {
            return;
        }
        self.cancel_drag();
        let result = self.project.borrow_mut().edit(|theme| {
            for element in selected {
                theme.set_shape_filled(element, filled)?;
            }
            Ok::<(), String>(())
        });
        match result {
            // Refresh UI and clear the status message after updating fill state.
            Ok(()) => {
                self.refresh();
                self.update_save_state();
                self.message("", false);
            }
            // Restore selection display and report the error on failure.
            Err(error) => {
                self.update_selection();
                self.message(&error, true);
            }
        }
    }

    /// Clamps and stores `width` as the active shape stroke width on `self` and applies it to selected shapes.
    /// - `width`: requested stroke width in pixels.
    fn set_draw_line_width(self: &Rc<Self>, width: i32) {
        // Choice: clamp stroke width to supported bounds before storing or applying.
        let width = width.clamp(1, MAX_SHAPE_LINE_WIDTH);
        self.draw_line_width.set(width);
        // Do not mutate the theme while preview mode is active.
        if self.preview.get().is_some() {
            return;
        }
        let selected: Vec<Element> = {
            let project = self.project.borrow();
            self.selection
                .borrow()
                .iter()
                .copied()
                // Restrict stroke-width edits to selected shape items.
                .filter(|&element| {
                    project
                        .theme
                        .item(element)
                        .is_some_and(|item| matches!(item.content, Content::Shape(..)))
                })
                .collect()
        };
        // Return early when no shapes are selected.
        if selected.is_empty() {
            return;
        }
        self.cancel_drag();
        let result = self.project.borrow_mut().edit(|theme| {
            for element in selected {
                theme.set_shape_line_width(element, width)?;
            }
            Ok::<(), String>(())
        });
        match result {
            // Refresh UI and clear the status message after updating stroke width.
            Ok(()) => {
                self.refresh();
                self.update_save_state();
                self.message("", false);
            }
            // Restore selection display and report the error on failure.
            Err(error) => {
                self.update_selection();
                self.message(&error, true);
            }
        }
    }

    /// Stores `alpha` as the active shape opacity on `self` and applies it to inspected blocks when editing.
    /// - `alpha`: opacity value in the `0..=255` range.
    fn set_draw_alpha(self: &Rc<Self>, alpha: u8) {
        self.draw_alpha.set(alpha);
        // Do not mutate the theme while preview mode is active.
        if self.preview.get().is_some() {
            return;
        }
        self.edit_blocks(|theme, element| theme.set_shape_alpha(element, alpha));
    }

    /// Clamps and stores `radius` as the active shape corner radius on `self` and applies it to inspected blocks.
    /// - `radius`: requested corner radius in pixels.
    fn set_draw_corner_radius(self: &Rc<Self>, radius: i32) {
        // Choice: clamp corner radius to valid non-negative bounds.
        let radius = radius.clamp(0, MAX_CORNER_RADIUS);
        self.draw_corner_radius.set(radius);
        // Do not mutate the theme while preview mode is active.
        if self.preview.get().is_some() {
            return;
        }
        self.edit_blocks(|theme, element| theme.set_shape_corner_radius(element, radius));
    }

    /// Applies `change` to every unlocked inspected block in the active theme on `self` as a single edit.
    /// - `change`: closure mutating one `Element` inside `&mut Theme` and returning `Result<(), String>`.
    fn edit_blocks(
        self: &Rc<Self>,
        mut change: impl FnMut(&mut Theme, Element) -> Result<(), String>,
    ) {
        // Ignore programmatic inspector updates and edits during preview mode.
        if self.blocks.syncing.get() || self.preview.get().is_some() {
            return;
        }
        self.cancel_drag();
        let result = {
            let mut project = self.project.borrow_mut();
            let elements: Vec<_> = inspected_blocks(&project.theme, &self.selection.borrow())
                .into_iter()
                // Skip locked elements so batch edits never modify locked layers.
                .filter(|&el| !project.theme.is_element_locked(el))
                .collect();
            // Avoid recording an empty undo step when nothing is editable.
            if elements.is_empty() {
                return;
            }
            project.edit(|theme| {
                for element in elements {
                    change(theme, element)?;
                }
                Ok::<(), String>(())
            })
        };
        match result {
            // Refresh UI and clear the status message after a successful batch edit.
            Ok(()) => {
                self.refresh();
                self.update_save_state();
                self.message("", false);
            }
            // Restore selection display and report the error on failure.
            Err(error) => {
                self.update_selection();
                self.message(&error, true);
            }
        }
    }

    /// Selects the elements referenced by check issue `index` on `self` and frames them in the canvas view.
    /// - `index`: zero-based index into the current list of check issues.
    fn select_issue(&self, index: usize) {
        // Ignore out-of-range issue indices.
        let Some(elements) = self
            .checks
            .issues
            .borrow()
            .get(index)
            .map(|issue| issue.elements.clone())
        else {
            return;
        };
        // Skip issues that do not reference any canvas element.
        if elements.is_empty() {
            return;
        }
        self.cancel_drag();
        let (screen, bounds) = {
            let project = self.project.borrow();
            (
                project.theme.profile.size(),
                project.theme.selection_bounds(&elements),
            )
        };
        // Choice: default transient aspect-ratio lock to enabled on each new selection.
        self.temporary_aspect_lock.set(true);
        *self.selection.borrow_mut() = elements;
        self.checks.button.popdown();
        // Adjust zoom and pan so the selected issue fits comfortably in view.
        if let (Some(bounds), Some(area)) = (bounds, self.area.upgrade()) {
            let viewport = self.viewport(&area);
            let (width, height) = (f64::from(area.width()), f64::from(area.height()));
            let (left, top) = (
                viewport.x + f64::from(bounds.position.x) * viewport.scale,
                viewport.y + f64::from(bounds.position.y) * viewport.scale,
            );
            let (span_x, span_y) = (
                f64::from(bounds.size.width) * viewport.scale,
                f64::from(bounds.size.height) * viewport.scale,
            );
            // Choice: reset zoom to fit when the target bounds exceed the viewport.
            if span_x > width || span_y > height {
                self.set_zoom(CanvasZoom::default());
            // Center the viewport on the bounds when they sit partly outside the view.
            } else if left < 0.0 || top < 0.0 || left + span_x > width || top + span_y > height {
                self.set_zoom(self.zoom.get().centered(screen, bounds.center()));
            }
            area.grab_focus();
        }
        self.update_selection();
    }

    /// Refreshes the geometry entry fields and aspect-lock toggle on `self` for `selected` in `theme`.
    /// - `theme`: theme used to compute selection bounds and aspect-lock state.
    /// - `selected`: currently selected elements whose geometry is displayed.
    fn update_geometry(&self, theme: &Theme, selected: &[Element]) {
        let bounds = theme.selection_bounds(selected);
        // Choice: guard programmatic widget updates so they do not trigger commit callbacks.
        self.syncing_geometry.set(true);
        for ((field, _, _), reference) in GEOMETRY_FIELDS.into_iter().zip(&self.geometry) {
            // Populate each geometry entry that is still alive.
            if let Some(entry) = reference.upgrade() {
                let text = bounds.map_or_else(String::new, |rect| field.value(rect).to_string());
                // Update text only when changed to preserve cursor position and avoid noise.
                if entry.text() != text {
                    entry.set_text(&text);
                }
                entry.set_sensitive(bounds.is_some());
            }
        }
        // Sync the aspect-lock button state, sensitivity, and tooltip if alive.
        if let Some(toggle) = self.aspect_lock.upgrade() {
            let locked = bounds.is_some() && self.aspect_locked(theme, selected);
            toggle.set_active(locked);
            toggle.set_sensitive(bounds.is_some());
            // Show the unlock tooltip when locked, and the lock tooltip otherwise.
            toggle.set_tooltip_text(Some(if locked {
                tr!(UnlockAspect)
            } else {
                // Prompt to lock the aspect ratio when currently unlocked.
                tr!(LockAspect)
            }));
        }
        self.syncing_geometry.set(false);
    }

    /// Returns whether aspect-ratio locking is active on `self` for `selection` in `theme`.
    /// - `theme`: theme providing any persisted aspect-lock flag.
    /// - `selection`: currently selected elements being queried.
    fn aspect_locked(&self, theme: &Theme, selection: &[Element]) -> bool {
        // Choice: fall back to the transient lock toggle when the selection stores no flag.
        theme
            .aspect_lock(selection)
            .unwrap_or_else(|| self.temporary_aspect_lock.get())
    }

    /// Updates the aspect-ratio lock for the current selection on `self` to `locked`.
    /// - `locked`: desired aspect-ratio lock state.
    fn set_aspect_lock(self: &Rc<Self>, locked: bool) {
        // Ignore toggle notifications triggered while syncing the UI.
        if self.syncing_geometry.get() {
            return;
        }
        self.cancel_drag();
        let selection = self.selection.borrow();
        let mut project = self.project.borrow_mut();
        let saved_in_project = project.theme.aspect_lock(&selection).is_some();
        // Persist the lock flag in the project when the selection supports it.
        if saved_in_project {
            project.change(|theme| theme.set_aspect_lock(&selection, locked));
        } else {
            // Otherwise keep the lock flag only as transient UI state.
            self.temporary_aspect_lock.set(locked);
        }
        drop(project);
        drop(selection);
        self.update_selection();
        // Refresh save state only when the project itself was modified.
        if saved_in_project {
            self.update_save_state();
        }
    }

    /// Parses `entry` and applies the updated `field` value to the current selection on `self`.
    /// - `entry`: text entry containing the user-entered integer value.
    /// - `field`: geometry component represented by `entry`.
    fn commit_geometry(self: &Rc<Self>, entry: &gtk::Entry, field: GeometryField) {
        // Ignore programmatic updates and disabled geometry entries.
        if self.syncing_geometry.get() || !entry.is_sensitive() {
            return;
        }
        let bounds = self
            .project
            .borrow()
            .theme
            .selection_bounds(&self.selection.borrow());
        // Return early when the current selection has no bounding rectangle.
        let Some(bounds) = bounds else {
            return;
        };
        let text = entry.text();
        // Restore displayed values and show an error when the input is not an integer.
        let Ok(value) = text.trim().parse::<i32>() else {
            self.update_selection();
            self.message(tr!(EnterPixelInteger), true);
            return;
        };
        // Skip editing when the parsed value matches the current geometry.
        if value == field.value(bounds) {
            let canonical = value.to_string();
            // Normalize whitespace or leading zeros without recording a history step.
            if text != canonical {
                entry.set_text(&canonical);
            }
            return;
        }
        self.cancel_drag();
        let result = self.project.borrow_mut().edit(|theme| {
            let selection = self.selection.borrow();
            let locked = self.aspect_locked(theme, &selection);
            theme.edit_geometry(&selection, field, value, locked)
        });
        self.update_selection();
        match result {
            // Update save state and clear the status message after a valid geometry edit.
            Ok(()) => {
                self.update_save_state();
                self.message("", false);
            }
            // Show the validation or geometry error message on failure.
            Err(error) => self.message(error, true),
        }
    }

    /// Executes `command` on the current selection on `self` and updates the interface and status message.
    /// - `command`: arrangement, distribution, grouping, or ungrouping action to run.
    fn apply_object_command(self: &Rc<Self>, command: ObjectCommand) {
        self.cancel_drag();
        let result = self.project.borrow_mut().edit(|theme| {
            let selected = self.selection.borrow();
            match command {
                // Align or resize the selected elements.
                ObjectCommand::Arrange(operation) => theme.arrange(&selected, operation),
                // Evenly space the selected elements along the requested axis.
                ObjectCommand::Distribute(axis) => theme.distribute(&selected, axis),
                // Combine the selected elements into a new group.
                ObjectCommand::Group => theme.group_selection(&selected),
                // Dissolve any groups in the selection and always succeed.
                ObjectCommand::Ungroup => {
                    theme.ungroup_selection(&selected);
                    Ok(())
                }
            }
        });
        match result {
            // Update panels, save state, and focus after the command succeeds.
            Ok(()) => {
                // Refresh layers and restore canvas focus after changing group hierarchy.
                if matches!(command, ObjectCommand::Group | ObjectCommand::Ungroup) {
                    self.refresh();
                    // Return keyboard focus to the drawing area when it is still alive.
                    if let Some(area) = self.area.upgrade() {
                        area.grab_focus();
                    }
                } else {
                    // For arrange and distribute, refreshing selection state is sufficient.
                    self.update_selection();
                }
                self.update_save_state();
                self.message("", false);
            }
            // Display the command error in the status bar on failure.
            Err(error) => self.message(error, true),
        }
    }

    /// Removes `elements` from the theme on `self`, prunes them from the selection, and updates status feedback.
    /// - `elements`: slice of elements to delete from the project.
    fn remove_elements(self: &Rc<Self>, elements: &[Element]) {
        self.cancel_drag();
        self.project.borrow_mut().change(|theme| {
            for &element in elements {
                theme.remove(element);
            }
        });
        self.selection
            .borrow_mut()
            .retain(|element| !elements.contains(element));
        // Choice: reset the transient aspect lock after changing the selection.
        self.temporary_aspect_lock.set(true);
        self.refresh();
        self.update_save_state();
        self.message(
            // Choose singular deletion feedback when removing one element.
            if elements.len() == 1 {
                tr!(LayerDeleted)
            } else {
                // Report multi-element deletion when more than one element is removed.
                tr!(SelectionDeleted)
            },
            false,
        );
    }

    /// Moves `source` to `destination` on `self`, returning `true` when the layer order changed.
    /// - `source`: layer or group being moved.
    /// - `destination`: target drop location in the layer stack.
    fn move_layer(self: &Rc<Self>, source: Layer, destination: LayerDrop) -> bool {
        self.cancel_drag();
        let selection = self.project.borrow_mut().edit(|theme| {
            // Signal no-op moves with `Err(())` so the edit history stays untouched.
            if !theme.move_layer(source, destination) {
                return Err(());
            }
            let reference = theme.layer_reference(source).ok_or(())?;
            Ok((theme.selection_unit(reference), theme.group_of(reference)))
        });
        // Return `false` when the move could not be applied.
        let Ok((selection, group)) = selection else {
            return false;
        };
        // Expand the destination group so the moved item remains visible.
        if matches!(source, Layer::Item(_))
            && let Some(group) = group
        {
            self.layers.set_collapsed(group, false);
        }
        // Choice: reset transient aspect lock when selection updates to the moved unit.
        self.temporary_aspect_lock.set(true);
        *self.selection.borrow_mut() = selection;
        self.refresh();
        self.update_save_state();
        self.message("", false);
        true
    }

    /// Duplicates the current selection on `self` and selects the newly created copies.
    fn duplicate_selection(self: &Rc<Self>) {
        let result = self
            .project
            .borrow_mut()
            .edit(|theme| theme.duplicate_selection(&self.selection.borrow()));
        match result {
            // Switch selection to the duplicates and refresh the UI on success.
            Ok(copies) => {
                *self.selection.borrow_mut() = copies;
                self.refresh();
                self.update_save_state();
                self.message(tr!(SelectionDuplicated), false);
            }
            // Show the duplication error in the status bar on failure.
            Err(error) => self.message(error, true),
        }
    }

    /// Places `tile` at `point` on `self` when editing, returning `true` if insertion succeeded.
    /// - `tile`: palette tile or layer payload to insert.
    /// - `point`: canvas coordinate where the tile was dropped.
    /// - `inside`: whether the drop landed within the canvas bounds.
    fn insert_tile(self: &Rc<Self>, tile: Tile, point: Point, inside: bool) -> bool {
        // Reject palette drops while preview mode is active.
        if self.preview.get().is_some() {
            return false;
        }
        match self.place_tile(tile, point, inside) {
            // Select the placed element, refresh panels, and return keyboard focus to the canvas.
            Ok(selection) => {
                self.select(selection);
                self.refresh();
                // Focus the canvas after inserting so keyboard shortcuts apply immediately.
                if let Some(area) = self.area.upgrade() {
                    area.grab_focus();
                }
                self.update_save_state();
                self.message("", false);
                true
            }
            // Report the placement error and signal failure to the drag-and-drop source.
            Err(error) => {
                self.message(&error, true);
                false
            }
        }
    }

    /// Applies `tile` at `point` in the theme on `self` and returns the affected element if any.
    /// - `tile`: palette tile or layer payload to apply.
    /// - `point`: canvas coordinate where the tile was dropped.
    /// - `inside`: whether the drop landed within the canvas bounds.
    fn place_tile(
        &self,
        tile: Tile,
        point: Point,
        inside: bool,
    ) -> Result<Option<Element>, String> {
        // Reject drops that land outside the screen canvas.
        if !inside {
            return Err(tr!(DropInside).into());
        }
        self.cancel_drag();
        let prefs = self.preferences.borrow().clone();
        let placed = self.project.borrow_mut().edit(|theme| match tile {
            // Place a standard metric and apply user defaults only for newly added items.
            Tile::Metric(metric) => {
                let count = theme.items.len();
                let element = theme.place_metric(metric, point);
                // Apply user defaults only when a new metric item was actually inserted.
                if theme.items.len() > count {
                    theme.apply_defaults(element, prefs.font, prefs.font_size, prefs.color);
                }
                Ok(element)
            }
            // Place a custom sensor metric initialized with default settings and user preferences.
            Tile::CustomMetric => {
                let element = theme.place_custom_metric(CustomSensor::default(), point);
                theme.apply_defaults(element, prefs.font, prefs.font_size, prefs.color);
                Ok(element)
            }
            // Place a localized text label using user font and color defaults.
            Tile::Label => {
                let element = theme.place_label(tr!(Label).into(), point);
                theme.apply_defaults(element, prefs.font, prefs.font_size, prefs.color);
                Ok(element)
            }
            // Place a shape styled with the current draw toolbar settings.
            Tile::Shape(shape) => Ok(theme.place_shape(
                shape,
                point,
                self.draw_color.get(),
                ShapeStyle {
                    filled: self.draw_filled.get(),
                    line_width: self.draw_line_width.get(),
                    alpha: self.draw_alpha.get(),
                    corner_radius: self.draw_corner_radius.get(),
                },
            )),
            // Apply the dropped color swatch to whichever element sits under the drop point.
            Tile::Color(color) => {
                let selected = theme.element_at(point).ok_or(tr!(DropColor))?;
                theme.apply_color(selected, color)?;
                Ok(selected)
            }
            // Reject layer drags dropped onto the canvas instead of the layer list.
            Tile::Layer(_) => Err(tr!(DropLayerInList).to_owned()),
        })?;
        Ok(Some(placed))
    }
}

/// Filters `selected` down to the placed item blocks for inspector controls.
/// - `_theme`: unused theme reference kept for call-site symmetry.
/// - `selected`: currently selected elements to inspect.
fn inspected_blocks(_theme: &Theme, selected: &[Element]) -> Vec<Element> {
    selected
        .iter()
        .copied()
        // Keep only item elements, ignoring other selection variants.
        .filter(|el| matches!(el, Element::Item(_)))
        .collect()
}

struct ThemeChecks {
    button: gtk::MenuButton,
    list: gtk::ListBox,
    issues: RefCell<Vec<export::Issue>>,
    affected: RefCell<HashSet<Element>>,
}

impl ThemeChecks {
    /// Creates the theme-checks popover button and empty issue list.
    fn new() -> Self {
        let button = gtk::MenuButton::new();
        button.add_css_class("theme-checks");
        button.set_tooltip_text(Some(tr!(ThemeChecks)));
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .build();
        list.add_css_class("theme-check-list");
        // Choice: cap list height at 270px so long issue lists scroll without crowding the window.
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .max_content_height(270)
            .propagate_natural_height(true)
            .child(&list)
            .build();
        let contents = gtk::Box::new(gtk::Orientation::Vertical, 6);
        // Choice: fix popover width to 320px for readable wrapped issue descriptions.
        contents.set_width_request(320);
        contents.append(&section_heading(Icon::Info, tr!(ThemeChecks)));
        contents.append(&scroll);
        let popover = gtk::Popover::builder().child(&contents).build();
        button.set_popover(Some(&popover));
        Self {
            button,
            list,
            issues: RefCell::default(),
            affected: RefCell::default(),
        }
    }

    /// Refreshes `&self` with export validation issues for `theme` when they change.
    /// - `theme`: active theme to validate for export issues.
    fn update(&self, theme: &Theme) {
        let issues: Vec<_> = export::issues(theme).collect();
        // Skip rebuilding the button and list when the issue set is unchanged and already rendered.
        if self.button.child().is_some() && *self.issues.borrow() == issues {
            return;
        }

        // Choose status icon and summary label from issue count and whether the theme is empty.
        let (glyph, caption) = match issues.len() {
            // Show the ready state when validation reports no issues.
            0 => (Icon::Check, tr!(ChecksReady).to_owned()),
            // Highlight an empty theme separately from other multi-issue warnings.
            _ if theme.is_empty() => (Icon::Warning, tr!(ChecksEmpty).to_owned()),
            // Use singular phrasing for a single reported issue.
            1 => (Icon::Warning, tr!(ChecksOne).to_owned()),
            // Use plural phrasing with the exact count for multiple issues.
            count => (Icon::Warning, tr!(ChecksCount, count = count)),
        };
        let content = graphic_label(glyph, &caption, true);
        // Apply error styling whenever at least one issue is present.
        if !issues.is_empty() {
            content.add_css_class("status-error");
        }
        self.button.set_child(Some(&content));

        // Remove all previous rows before repopulating the list box.
        while let Some(row) = self.list.row_at_index(0) {
            self.list.remove(&row);
        }
        // Display a confirmation row when there are no issues to list.
        if issues.is_empty() {
            self.add_message(tr!(ChecksReadyDetail), false);
        }
        for issue in &issues {
            self.add_message(&issue.message, !issue.elements.is_empty());
        }
        // Choice: flatten affected elements into a `HashSet` for fast highlight lookups.
        self.affected.replace(
            issues
                .iter()
                .flat_map(|issue| issue.elements.iter().copied())
                .collect(),
        );
        self.issues.replace(issues);
    }

    /// Appends one wrapped status row to the issue list owned by `&self`.
    /// - `message`: text shown inside the row.
    /// - `selectable`: whether the row can be focused and activated to jump to affected blocks.
    fn add_message(&self, message: &str, selectable: bool) {
        let text = wrapping_label(message, "check-message");
        // Choice: wrap on character boundaries when needed and cap width at 40 chars to fit the popover.
        text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        text.set_max_width_chars(40);
        let row = gtk::ListBoxRow::builder()
            .activatable(selectable)
            .focusable(selectable)
            .selectable(false)
            .child(&text)
            .build();
        // Style interactive rows differently so users can tell they trigger selection.
        if selectable {
            row.add_css_class("check-action");
        }
        self.list.append(&row);
    }
}

struct BlockControls {
    panel: gtk::Box,
    hint: gtk::Label,
    name: gtk::Label,
    text_row: gtk::Box,
    entry: gtk::Entry,
    apply: gtk::Button,
    custom_row: gtk::Box,
    custom_name: gtk::Entry,
    custom_sample: gtk::Entry,
    custom_style: gtk::DropDown,
    style_row: gtk::Box,
    styles: gtk::DropDown,
    font_row: gtk::Box,
    fonts: gtk::DropDown,
    font_paths: RefCell<Vec<String>>,
    font_size_row: gtk::Box,
    font_size: gtk::SpinButton,
    anchor_row: gtk::Box,
    horizontal_anchor: gtk::DropDown,
    vertical_anchor: gtk::DropDown,
    color_row: gtk::Box,
    color: gtk::ColorButton,
    eyedropper: gtk::ToggleButton,
    palette_row: gtk::Box,
    palette_swatches: gtk::Box,
    palette_key: RefCell<Option<usize>>,
    shape_filled: gtk::CheckButton,
    line_width_row: gtk::Box,
    line_width: gtk::SpinButton,
    opacity_row: gtk::Box,
    opacity: gtk::SpinButton,
    corner_radius_row: gtk::Box,
    corner_radius: gtk::SpinButton,
    show_background: gtk::CheckButton,
    show_metric_label: gtk::CheckButton,
    advanced: gtk::Expander,
    show_unit: gtk::CheckButton,
    min_size_row: gtk::Box,
    min_size: gtk::SpinButton,
    interval_row: gtk::Box,
    interval: gtk::SpinButton,
    range_row: gtk::Box,
    range_min: gtk::SpinButton,
    range_max: gtk::SpinButton,
    metric_label_row: gtk::Box,
    metric_label_entry: gtk::Entry,
    metric_label_color: gtk::ColorButton,
    block_bg_row: gtk::Box,
    block_bg_color: gtk::ColorButton,
    format_row: gtk::Box,
    format_entry: gtk::Entry,
    bar_box: gtk::Box,
    bar_outline: gtk::CheckButton,
    bar_reverse: gtk::CheckButton,
    bar_track_color: gtk::ColorButton,
    radial_box: gtk::Box,
    radial_preset_360: gtk::Button,
    radial_preset_270: gtk::Button,
    radial_preset_180: gtk::Button,
    radial_start: gtk::SpinButton,
    radial_end: gtk::SpinButton,
    radial_width: gtk::SpinButton,
    radial_angle_steps: gtk::SpinButton,
    radial_angle_sep: gtk::SpinButton,
    radial_clockwise: gtk::CheckButton,
    radial_rounded_caps: gtk::CheckButton,
    radial_show_text: gtk::CheckButton,
    radial_text_offset_x: gtk::SpinButton,
    radial_text_offset_y: gtk::SpinButton,
    radial_custom_bbox: gtk::Entry,
    radial_font_color: gtk::ColorButton,
    radial_track_visible: gtk::CheckButton,
    radial_track_color: gtk::ColorButton,
    history_box: gtk::Box,
    history_length: gtk::SpinButton,
    history_autoscale: gtk::CheckButton,
    history_line_width: gtk::SpinButton,
    history_show_axes: gtk::CheckButton,
    history_axis_color: gtk::ColorButton,
    metric: Cell<Option<Metric>>,
    syncing: Cell<bool>,
}

impl BlockControls {
    /// Builds the block inspector panel and all of its editing widgets.
    fn new() -> Self {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
        panel.append(&section_heading(Icon::Settings, tr!(BlockSettings)));
        let hint = wrapping_label(tr!(BlockSettingsHint), "secondary");
        panel.append(&hint);
        let name = label("", "section-title");
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        panel.append(&name);

        let text_row = gtk::Box::new(gtk::Orientation::Vertical, 3);
        // Choice: keep the label entry compact while capping input at 80 characters.
        let entry = gtk::Entry::builder()
            .width_chars(7)
            .max_width_chars(12)
            .max_length(80)
            .hexpand(true)
            .build();
        entry.add_css_class("block-text-entry");
        let text_label = label(tr!(BlockText), "secondary");
        text_label.set_mnemonic_widget(Some(&entry));
        text_row.append(&text_label);
        let text_editor = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        text_editor.append(&entry);
        let apply = gtk::Button::with_label(tr!(ApplyLabelText));
        apply.add_css_class("project-control");
        apply.set_focus_on_click(false);
        text_editor.append(&apply);
        text_row.append(&text_editor);
        panel.append(&text_row);

        let custom_row = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let custom_name = gtk::Entry::builder().hexpand(true).max_length(80).width_chars(8).build();
        let custom_sample = gtk::Entry::builder().hexpand(true).max_length(40).width_chars(6).build();
        let custom_style = gtk::DropDown::from_strings(&Presentation::ALL.map(Presentation::label));
        custom_row.append(&label(tr!(CustomSensorName), "secondary"));
        custom_row.append(&custom_name);
        custom_row.append(&Self::field_row(tr!(CustomSensorSample), &custom_sample));
        custom_row.append(&Self::field_row(tr!(BlockStyle), &custom_style));
        // Choice: hide custom sensor fields until a custom sensor block is selected.
        custom_row.set_visible(false);
        panel.append(&custom_row);

        let styles = gtk::DropDown::from_strings(&[]);
        let style_row = Self::field_row(tr!(BlockStyle), &styles);
        panel.append(&style_row);

        let font_labels: Vec<&str> = theme::FONTS.iter().map(|font| font.label).collect();
        let font_paths: Vec<String> = theme::FONTS
            .iter()
            .map(|font| font.path.to_owned())
            .collect();
        let fonts = gtk::DropDown::from_strings(&font_labels);
        // Choice: enable search and preview factories so long font lists stay browsable.
        fonts.set_enable_search(true);
        fonts.set_hexpand(true);
        fonts.set_factory(Some(&font_item_factory(true)));
        fonts.set_list_factory(Some(&font_item_factory(false)));
        let font_row = gtk::Box::new(gtk::Orientation::Vertical, 3);
        let font_label = label(tr!(BlockFont), "secondary");
        font_label.set_mnemonic_widget(Some(&fonts));
        font_row.append(&font_label);
        font_row.append(&fonts);
        panel.append(&font_row);

        // Choice: allow font sizes in `1..=128` px.
        let font_size = gtk::SpinButton::with_range(1.0, 128.0, 1.0);
        font_size.set_width_chars(3);
        let font_size_row = Self::field_row(tr!(BlockFontSize), &font_size);
        panel.append(&font_size_row);

        let horizontal_anchor = gtk::DropDown::from_strings(&TextAlign::ALL.map(TextAlign::label));
        horizontal_anchor.set_hexpand(true);
        let vertical_anchor =
            gtk::DropDown::from_strings(&VerticalAlign::ALL.map(VerticalAlign::label));
        vertical_anchor.set_hexpand(true);
        // Choice: use a homogeneous 2-column grid so horizontal and vertical anchor pickers share equal width.
        let anchor_grid = gtk::Grid::builder()
            .column_spacing(6)
            .column_homogeneous(true)
            .build();
        let h_cell = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let h_label = label(tr!(AnchorHorizontal), "geometry-key");
        h_label.set_mnemonic_widget(Some(&horizontal_anchor));
        h_cell.append(&h_label);
        h_cell.append(&horizontal_anchor);
        let v_cell = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let v_label = label(tr!(AnchorVertical), "geometry-key");
        v_label.set_mnemonic_widget(Some(&vertical_anchor));
        v_cell.append(&v_label);
        v_cell.append(&vertical_anchor);
        anchor_grid.attach(&h_cell, 0, 0, 1, 1);
        anchor_grid.attach(&v_cell, 1, 0, 1, 1);
        let anchor_row = gtk::Box::new(gtk::Orientation::Vertical, 3);
        let anchor_label = label(tr!(BlockAnchor), "secondary");
        anchor_row.append(&anchor_label);
        anchor_row.append(&anchor_grid);
        panel.append(&anchor_row);

        let color = gtk::ColorButton::builder()
            .title(tr!(BlockColor))
            .use_alpha(false)
            .build();
        let eyedropper = gtk::ToggleButton::new();
        eyedropper.add_css_class("project-control");
        eyedropper.set_focus_on_click(false);
        eyedropper.set_child(Some(&icon(Icon::Eyedropper, 15)));
        eyedropper.set_tooltip_text(Some(tr!(EyedropperHelp)));
        let color_pickers = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        color_pickers.append(&eyedropper);
        color_pickers.append(&color);
        let color_row = Self::field_row(tr!(BlockColor), &color_pickers);
        panel.append(&color_row);

        let palette_row = gtk::Box::new(gtk::Orientation::Vertical, 3);
        palette_row.append(&label(tr!(BackgroundPalette), "secondary"));
        let palette_swatches = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        palette_row.append(&palette_swatches);
        // Choice: hide palette swatches until a background image yields dominant colors.
        palette_row.set_visible(false);
        panel.append(&palette_row);

        let shape_filled = gtk::CheckButton::with_label(tr!(ShapeFilled));
        panel.append(&shape_filled);
        let line_width = gtk::SpinButton::with_range(1.0, f64::from(MAX_SHAPE_LINE_WIDTH), 1.0);
        line_width.set_width_chars(3);
        let line_width_row = Self::field_row(tr!(ShapeLineWidth), &line_width);
        panel.append(&line_width_row);
        // Choice: step opacity by 5% and corner radius by 2 px for quicker coarse adjustments.
        let opacity = gtk::SpinButton::with_range(0.0, 100.0, 5.0);
        opacity.set_width_chars(3);
        let opacity_row = Self::field_row(tr!(ShapeOpacity), &opacity);
        panel.append(&opacity_row);
        let corner_radius = gtk::SpinButton::with_range(0.0, f64::from(MAX_CORNER_RADIUS), 2.0);
        corner_radius.set_width_chars(3);
        let corner_radius_row = Self::field_row(tr!(ShapeCornerRadius), &corner_radius);
        panel.append(&corner_radius_row);
        let show_background = gtk::CheckButton::with_label(tr!(ShowBlockBackground));
        let show_metric_label = gtk::CheckButton::with_label(tr!(ShowMetricLabel));
        panel.append(&show_background);
        panel.append(&show_metric_label);

        let advanced_body = gtk::Box::new(gtk::Orientation::Vertical, 5);
        advanced_body.set_margin_top(4);
        let show_unit = gtk::CheckButton::with_label(tr!(ShowUnit));
        advanced_body.append(&show_unit);
        // Choice: use 0 as the sentinel to clear the minimum text size override.
        let min_size = gtk::SpinButton::with_range(0.0, 64.0, 1.0);
        min_size.set_width_chars(3);
        let min_size_row = Self::field_row(tr!(MinTextSize), &min_size);
        advanced_body.append(&min_size_row);
        // Choice: bound polling intervals between 1 second and 1 hour.
        let interval = gtk::SpinButton::with_range(1.0, 3600.0, 1.0);
        interval.set_width_chars(4);
        let interval_row = Self::field_row(tr!(IntervalSeconds), &interval);
        advanced_body.append(&interval_row);
        // Choice: allow wide metric bounds to cover arbitrary custom sensor values.
        let range_min = gtk::SpinButton::with_range(-1_000_000.0, 1_000_000.0, 1.0);
        range_min.set_width_chars(5);
        range_min.set_tooltip_text(Some(tr!(RangeMin)));
        let range_max = gtk::SpinButton::with_range(-1_000_000.0, 1_000_000.0, 1.0);
        range_max.set_width_chars(5);
        range_max.set_tooltip_text(Some(tr!(RangeMax)));
        let range_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        range_row.append(&range_min);
        range_row.append(&label("–", "secondary"));
        range_row.append(&range_max);
        advanced_body.append(&range_row);

        let metric_label_row = gtk::Box::new(gtk::Orientation::Vertical, 3);
        metric_label_row.append(&label(tr!(MetricLabelText), "secondary"));
        let metric_label_line = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let metric_label_entry = gtk::Entry::builder().hexpand(true).max_length(40).width_chars(6).build();
        let metric_label_color = gtk::ColorButton::builder().title(tr!(MetricLabelColor)).use_alpha(false).build();
        metric_label_line.append(&metric_label_entry);
        metric_label_line.append(&metric_label_color);
        metric_label_row.append(&metric_label_line);
        advanced_body.append(&metric_label_row);

        let block_bg_color = gtk::ColorButton::builder().title(tr!(BlockBackgroundColor)).use_alpha(false).build();
        let block_bg_row = Self::field_row(tr!(BlockBackgroundColor), &block_bg_color);
        advanced_body.append(&block_bg_row);

        let format_entry = gtk::Entry::builder().hexpand(true).max_length(64).width_chars(8).build();
        let format_row = Self::field_row(tr!(ClockFormat), &format_entry);
        advanced_body.append(&format_row);

        let bar_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let bar_outline = gtk::CheckButton::with_label(tr!(BarOutline));
        let bar_reverse = gtk::CheckButton::with_label(tr!(ReverseDirection));
        let bar_track_color = gtk::ColorButton::builder().title(tr!(TrackColor)).use_alpha(false).build();
        bar_box.append(&bar_outline);
        bar_box.append(&bar_reverse);
        bar_box.append(&Self::field_row(tr!(TrackColor), &bar_track_color));
        advanced_body.append(&bar_box);

        let radial_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let preset_row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let radial_preset_360 = gtk::Button::with_label("360°");
        let radial_preset_270 = gtk::Button::with_label("270°");
        let radial_preset_180 = gtk::Button::with_label("180°");
        for btn in [&radial_preset_360, &radial_preset_270, &radial_preset_180] {
            btn.add_css_class("project-control");
            btn.set_focus_on_click(false);
            preset_row.append(btn);
        }
        radial_box.append(&preset_row);
        let radial_start = gtk::SpinButton::with_range(0.0, 360.0, 5.0);
        radial_start.set_width_chars(3);
        let radial_end = gtk::SpinButton::with_range(0.0, 360.0, 5.0);
        radial_end.set_width_chars(3);
        let radial_width = gtk::SpinButton::with_range(1.0, 64.0, 1.0);
        radial_width.set_width_chars(3);
        let radial_angle_steps = gtk::SpinButton::with_range(1.0, 120.0, 1.0);
        radial_angle_steps.set_width_chars(3);
        let radial_angle_sep = gtk::SpinButton::with_range(0.0, 90.0, 1.0);
        radial_angle_sep.set_width_chars(3);
        let radial_clockwise = gtk::CheckButton::with_label(tr!(RadialClockwise));
        let radial_rounded_caps = gtk::CheckButton::with_label(tr!(RadialRoundedCaps));
        let radial_show_text = gtk::CheckButton::with_label(tr!(RadialShowText));
        let radial_text_offset_x = gtk::SpinButton::with_range(-200.0, 200.0, 1.0);
        radial_text_offset_x.set_width_chars(3);
        let radial_text_offset_y = gtk::SpinButton::with_range(-200.0, 200.0, 1.0);
        radial_text_offset_y.set_width_chars(3);
        let radial_custom_bbox = gtk::Entry::builder()
            .hexpand(true)
            .max_length(40)
            .width_chars(10)
            .placeholder_text("x1, y1, x2, y2")
            .build();
        let radial_font_color = gtk::ColorButton::builder().title(tr!(BlockColor)).use_alpha(false).build();
        let radial_track_visible = gtk::CheckButton::with_label(tr!(RadialTrackVisible));
        let radial_track_color = gtk::ColorButton::builder().title(tr!(TrackColor)).use_alpha(false).build();
        radial_box.append(&Self::field_row(tr!(RadialStartAngle), &radial_start));
        radial_box.append(&Self::field_row(tr!(RadialEndAngle), &radial_end));
        radial_box.append(&Self::field_row(tr!(RadialThickness), &radial_width));
        radial_box.append(&Self::field_row(tr!(RadialAngleSteps), &radial_angle_steps));
        radial_box.append(&Self::field_row(tr!(RadialAngleSep), &radial_angle_sep));
        radial_box.append(&radial_clockwise);
        radial_box.append(&radial_rounded_caps);
        radial_box.append(&radial_show_text);
        radial_box.append(&Self::field_row(tr!(RadialTextOffsetX), &radial_text_offset_x));
        radial_box.append(&Self::field_row(tr!(RadialTextOffsetY), &radial_text_offset_y));
        radial_box.append(&Self::field_row(tr!(RadialCustomBbox), &radial_custom_bbox));
        radial_box.append(&Self::field_row(tr!(BlockColor), &radial_font_color));
        radial_box.append(&radial_track_visible);
        radial_box.append(&Self::field_row(tr!(TrackColor), &radial_track_color));
        advanced_body.append(&radial_box);

        let history_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let history_length = gtk::SpinButton::with_range(10.0, 500.0, 5.0);
        history_length.set_width_chars(3);
        let history_autoscale = gtk::CheckButton::with_label(tr!(HistoryAutoscale));
        let history_line_width = gtk::SpinButton::with_range(1.0, 10.0, 1.0);
        history_line_width.set_width_chars(3);
        let history_show_axes = gtk::CheckButton::with_label(tr!(HistoryShowAxes));
        let history_axis_color = gtk::ColorButton::builder().title(tr!(HistoryAxisColor)).use_alpha(false).build();
        history_box.append(&Self::field_row(tr!(HistoryLength), &history_length));
        history_box.append(&history_autoscale);
        history_box.append(&Self::field_row(tr!(HistoryLineWidth), &history_line_width));
        history_box.append(&history_show_axes);
        history_box.append(&Self::field_row(tr!(HistoryAxisColor), &history_axis_color));
        advanced_body.append(&history_box);

        // Choice: keep advanced controls collapsed and hidden until a block supports them.
        let advanced = gtk::Expander::builder()
            .label(tr!(AdvancedOptions))
            .expanded(false)
            .child(&advanced_body)
            .build();
        advanced.set_visible(false);
        panel.append(&advanced);

        Self {
            panel,
            hint,
            name,
            text_row,
            entry,
            apply,
            custom_row,
            custom_name,
            custom_sample,
            custom_style,
            style_row,
            styles,
            font_row,
            fonts,
            font_paths: RefCell::new(font_paths),
            font_size_row,
            font_size,
            anchor_row,
            horizontal_anchor,
            vertical_anchor,
            color_row,
            color,
            eyedropper,
            palette_row,
            palette_swatches,
            palette_key: RefCell::new(None),
            shape_filled,
            line_width_row,
            line_width,
            opacity_row,
            opacity,
            corner_radius_row,
            corner_radius,
            show_background,
            show_metric_label,
            advanced,
            show_unit,
            min_size_row,
            min_size,
            interval_row,
            interval,
            range_row,
            range_min,
            range_max,
            metric_label_row,
            metric_label_entry,
            metric_label_color,
            block_bg_row,
            block_bg_color,
            format_row,
            format_entry,
            bar_box,
            bar_outline,
            bar_reverse,
            bar_track_color,
            radial_box,
            radial_preset_360,
            radial_preset_270,
            radial_preset_180,
            radial_start,
            radial_end,
            radial_width,
            radial_angle_steps,
            radial_angle_sep,
            radial_clockwise,
            radial_rounded_caps,
            radial_show_text,
            radial_text_offset_x,
            radial_text_offset_y,
            radial_custom_bbox,
            radial_font_color,
            radial_track_visible,
            radial_track_color,
            history_box,
            history_length,
            history_autoscale,
            history_line_width,
            history_show_axes,
            history_axis_color,
            metric: Cell::new(None),
            syncing: Cell::new(false),
        }
    }

    /// Builds a horizontal row pairing an expanding caption label with an input widget.
    /// - `caption`: label text shown on the left side of the row.
    /// - `input`: control widget placed on the right and linked as the label mnemonic target.
    fn field_row(caption: &str, input: &impl IsA<gtk::Widget>) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let caption = label(caption, "secondary");
        // Choice: expand the caption so input widgets align cleanly along the right edge.
        caption.set_hexpand(true);
        caption.set_mnemonic_widget(Some(input));
        row.append(&caption);
        row.append(input);
        row
    }

    /// Connects all block-inspector widget signals owned by `&self` to `editor`.
    /// - `editor`: shared editor handle captured weakly by signal handlers to avoid reference cycles.
    fn connect(&self, editor: &Rc<Editor>) {
        // Choice: capture weak references in GTK closures to avoid `Rc` cycles with `Editor`.
        let edit = Rc::downgrade(editor);
        self.entry.connect_activate(move |entry| {
            // Apply the edited label text when the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                editor.edit_blocks(|theme, element| theme.set_label_text(element, &entry.text()));
            }
        });
        let focus = gtk::EventControllerFocus::new();
        let edit = Rc::downgrade(editor);
        let entry = self.entry.downgrade();
        focus.connect_leave(move |_| {
            // Abort when either the editor or entry widget has been dropped.
            let (Some(editor), Some(entry)) = (edit.upgrade(), entry.upgrade()) else {
                return;
            };
            // Ignore blur events during programmatic sync, live preview, or when unmapped.
            if editor.blocks.syncing.get() || editor.preview.get().is_some() || !entry.is_mapped() {
                return;
            }
            let text = entry.text();
            let changed = {
                let project = editor.project.borrow();
                let selected = editor.selection.borrow();
                let blocks = inspected_blocks(&project.theme, &selected);
                blocks.len() == 1
                    && project.theme.item(blocks[0]).is_some_and(|item| match &item.content {
                        // Commit only when a single label block's text differs from the entry.
                        Content::Label(current) => current.as_str() != text.as_str(),
                        // Non-label blocks do not use the label text entry.
                        Content::Metric(..)
                        | Content::CustomMetric(_)
                        | Content::Shape(..)
                        | Content::Image { .. } => false,
                    })
            };
            // Persist pending label edits on focus loss when the text changed.
            if changed {
                editor.edit_blocks(|theme, element| theme.set_label_text(element, &text));
            }
        });
        self.entry.add_controller(focus);
        let keys = gtk::EventControllerKey::new();
        let edit = Rc::downgrade(editor);
        keys.connect_key_pressed(move |_, key, _, _| {
            // Revert uncommitted label edits and clear status text when Escape is pressed.
            if key == gdk::Key::Escape
                && let Some(editor) = edit.upgrade()
            {
                editor.update_selection();
                editor.message("", false);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.entry.add_controller(keys);
        let entry = self.entry.downgrade();
        self.apply.connect_clicked(move |_| {
            // Reuse the entry activation handler when the Apply button is clicked.
            if let Some(entry) = entry.upgrade() {
                entry.emit_activate();
            }
        });
        let edit = Rc::downgrade(editor);
        self.custom_name.connect_activate(move |entry| {
            // Update the custom sensor name when the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                let text = entry.text();
                editor.edit_blocks(|theme, element| theme.set_custom_sensor_name(element, &text));
            }
        });
        let edit = Rc::downgrade(editor);
        self.custom_sample.connect_activate(move |entry| {
            // Update the custom sensor sample value when the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                let text = entry.text();
                editor.edit_blocks(|theme, element| theme.set_custom_sensor_sample(element, &text));
            }
        });
        let edit = Rc::downgrade(editor);
        self.custom_style.connect_selected_notify(move |picker| {
            // Apply the selected presentation style to custom sensor blocks when in bounds.
            if let Some(editor) = edit.upgrade()
                && let Some(&style) = Presentation::ALL.get(picker.selected() as usize)
            {
                editor.edit_blocks(|theme, element| {
                    theme.set_custom_sensor_presentation(element, style)
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.styles.connect_selected_notify(move |picker| {
            // Apply the chosen presentation style when a metric and matching style are active.
            if let Some(editor) = edit.upgrade()
                && let Some(metric) = editor.blocks.metric.get()
                && let Some(style) = compatible_styles(metric).nth(picker.selected() as usize)
            {
                editor.edit_blocks(|theme, element| theme.apply_presentation(element, style));
            }
        });
        let edit = Rc::downgrade(editor);
        self.fonts.connect_selected_notify(move |picker| {
            // Apply the font path corresponding to the selected dropdown index.
            if let Some(editor) = edit.upgrade()
                && let Some(path) = editor
                    .blocks
                    .font_paths
                    .borrow()
                    .get(picker.selected() as usize)
                    .cloned()
            {
                editor.edit_blocks(|theme, element| theme.set_font(element, Some(&path)));
            }
        });
        let edit = Rc::downgrade(editor);
        self.font_size.connect_value_changed(move |spin| {
            // Ignore signal if the editor has been dropped.
            let Some(editor) = edit.upgrade() else {
                return;
            };
            // Skip edits triggered while syncing controls to the current selection.
            if editor.blocks.syncing.get() {
                return;
            }
            // Choice: clamp font size to `1..=128` px to match the spin button bounds.
            let size = spin.value_as_int().clamp(1, 128);
            editor.edit_blocks(|theme, element| theme.set_font_size(element, Some(size)));
        });
        let edit = Rc::downgrade(editor);
        self.horizontal_anchor.connect_selected_notify(move |picker| {
            // Apply the selected horizontal alignment when the index is valid.
            if let Some(editor) = edit.upgrade()
                && let Some(&align) = TextAlign::ALL.get(picker.selected() as usize)
            {
                editor.edit_blocks(|theme, element| theme.set_alignment(element, align));
            }
        });
        let edit = Rc::downgrade(editor);
        self.vertical_anchor.connect_selected_notify(move |picker| {
            // Apply the selected vertical alignment when the index is valid.
            if let Some(editor) = edit.upgrade()
                && let Some(&align) = VerticalAlign::ALL.get(picker.selected() as usize)
            {
                editor.edit_blocks(|theme, element| theme.set_vertical_alignment(element, align));
            }
        });
        let edit = Rc::downgrade(editor);
        self.color.connect_color_set(move |button| {
            // Apply the picked RGBA color to all selected blocks.
            if let Some(editor) = edit.upgrade() {
                let color = rgba_to_color(&button.rgba());
                editor.edit_blocks(|theme, element| theme.apply_color(element, color));
            }
        });
        let edit = Rc::downgrade(editor);
        self.eyedropper.connect_toggled(move |button| {
            // Toggle canvas eyedropper mode when the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                let active = button.is_active();
                editor.eyedropper_active.set(active);
                // Switch the canvas cursor to a crosshair only while sampling colors.
                if let Some(area) = editor.area.upgrade() {
                    area.set_cursor_from_name(active.then_some("crosshair"));
                }
                // Show usage instructions when the user enables the eyedropper.
                if active {
                    editor.message(tr!(EyedropperHelp), false);
                }
            }
        });
        let edit = Rc::downgrade(editor);
        self.shape_filled.connect_toggled(move |button| {
            // Update shape fill state when the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                editor.edit_blocks(|theme, element| {
                    theme.set_shape_filled(element, button.is_active())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.line_width.connect_value_changed(move |spin| {
            // Ignore signal if the editor has been dropped.
            let Some(editor) = edit.upgrade() else {
                return;
            };
            // Skip edits triggered while syncing controls to the current selection.
            if editor.blocks.syncing.get() {
                return;
            }
            // Choice: clamp line width to `1..=MAX_SHAPE_LINE_WIDTH`.
            let width = spin.value_as_int().clamp(1, MAX_SHAPE_LINE_WIDTH);
            editor.edit_blocks(|theme, element| theme.set_shape_line_width(element, width));
        });
        let edit = Rc::downgrade(editor);
        self.opacity.connect_value_changed(move |spin| {
            // Apply opacity changes when the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                // Skip edits triggered while syncing controls to the current selection.
                if editor.blocks.syncing.get() {
                    return;
                }
                // Choice: map clamped percentage `0..=100` to rounded `u8` alpha `0..=255`.
                let alpha = (spin.value().clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8;
                editor.edit_blocks(|theme, element| {
                    let is_image = theme
                        .item(element)
                        .is_some_and(|i| matches!(i.content, Content::Image { .. }));
                    // Update image opacity for image blocks.
                    if is_image {
                        theme.set_image_opacity(element, alpha)
                    // Update shape alpha for non-image blocks.
                    } else {
                        theme.set_shape_alpha(element, alpha)
                    }
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.corner_radius.connect_value_changed(move |spin| {
            // Apply corner radius changes when the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                // Skip edits triggered while syncing controls to the current selection.
                if editor.blocks.syncing.get() {
                    return;
                }
                // Choice: clamp corner radius to `0..=MAX_CORNER_RADIUS`.
                let radius = spin.value_as_int().clamp(0, MAX_CORNER_RADIUS);
                editor.edit_blocks(|theme, element| theme.set_shape_corner_radius(element, radius));
            }
        });
        let edit = Rc::downgrade(editor);
        self.show_background.connect_toggled(move |button| {
            // Toggle per-block background visibility when the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.show_background = button.is_active();
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.show_metric_label.connect_toggled(move |button| {
            // Toggle metric label visibility when the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.show_metric_label = button.is_active();
                    }
                    Ok(())
                });
            }
        });
        // Advanced options bindings
        let edit = Rc::downgrade(editor);
        self.show_unit.connect_toggled(move |button| {
            // Store the explicit unit visibility override when the editor is alive.
            if let Some(editor) = edit.upgrade() {
                let show = button.is_active();
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.show_unit = Some(show);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.min_size.connect_value_changed(move |spin| {
            // Store or clear the minimum text size override when the editor is alive.
            if let Some(editor) = edit.upgrade() {
                // Choice: clamp to `0..=64` and treat `0` as clearing the override.
                let val = spin.value_as_int().clamp(0, 64);
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.min_size = (val > 0).then_some(val);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.interval.connect_value_changed(move |spin| {
            // Store the polling interval override when the editor is alive.
            if let Some(editor) = edit.upgrade() {
                // Choice: clamp polling interval to `1..=3600` seconds.
                let val = spin.value_as_int().clamp(1, 3600);
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.interval = Some(val);
                    }
                    Ok(())
                });
            }
        });
        for spin in [&self.range_min, &self.range_max] {
            let edit = Rc::downgrade(editor);
            spin.connect_value_changed(move |_| {
                // Store the metric range when the editor is alive.
                if let Some(editor) = edit.upgrade() {
                    let min = editor.blocks.range_min.value();
                    let max = editor.blocks.range_max.value();
                    // Apply only strictly increasing, finite ranges.
                    if max > min && (max - min).is_finite() {
                        editor.edit_blocks(|theme, element| {
                            // Mutate the item only if it still exists in the theme.
                            if let Some(item) = theme.item_mut(element) {
                                item.options.range = Some((min, max));
                            }
                            Ok(())
                        });
                    }
                }
            });
        }
        let edit = Rc::downgrade(editor);
        self.metric_label_entry.connect_activate(move |entry| {
            // Save custom metric label text, clearing the override when blank.
            if let Some(editor) = edit.upgrade() {
                let text = entry.text().trim().to_owned();
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.metric_label_text = (!text.is_empty()).then(|| text.clone());
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.metric_label_color.connect_color_set(move |btn| {
            // Save the chosen metric label color override.
            if let Some(editor) = edit.upgrade() {
                let c = rgba_to_color(&btn.rgba());
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.metric_label_color = Some(c);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.block_bg_color.connect_color_set(move |btn| {
            // Save the chosen per-block background color override.
            if let Some(editor) = edit.upgrade() {
                let c = rgba_to_color(&btn.rgba());
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.block_background_color = Some(c);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.format_entry.connect_activate(move |entry| {
            // Save the clock format override, clearing it when blank.
            if let Some(editor) = edit.upgrade() {
                let text = entry.text().trim().to_owned();
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.format = (!text.is_empty()).then(|| text.clone());
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.bar_outline.connect_toggled(move |btn| {
            // Toggle bar outline rendering on selected blocks.
            if let Some(editor) = edit.upgrade() {
                let active = btn.is_active();
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.bar_outline = active;
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.bar_reverse.connect_toggled(move |btn| {
            // Store whether progress bar direction is reversed.
            if let Some(editor) = edit.upgrade() {
                let active = btn.is_active();
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.reverse_direction = Some(active);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.bar_track_color.connect_color_set(move |btn| {
            // Save the chosen track background color for bar blocks.
            if let Some(editor) = edit.upgrade() {
                let c = rgba_to_color(&btn.rgba());
                editor.edit_blocks(|theme, element| {
                    // Mutate the item only if it still exists in the theme.
                    if let Some(item) = theme.item_mut(element) {
                        item.options.bar_track_color = Some(c);
                    }
                    Ok(())
                });
            }
        });
        // Choice: offer standard 360°, 270°, and 180° start/end arc angle presets.
        for (btn, start, end) in [
            (&self.radial_preset_360, 270, 269),
            (&self.radial_preset_270, 135, 45),
            (&self.radial_preset_180, 180, 0),
        ] {
            let edit = Rc::downgrade(editor);
            btn.connect_clicked(move |_| {
                // Apply the preset arc angles to radial blocks when the editor is alive.
                if let Some(editor) = edit.upgrade() {
                    editor.edit_blocks(|theme, element| {
                        // Restrict preset updates to radial presentation items.
                        if let Some(item) = theme.item_mut(element)
                            && item.is_presentation(Presentation::Radial)
                        {
                            let mut r = item.radial_style();
                            r.angle_start = start;
                            r.angle_end = end;
                            item.options.radial = Some(r);
                        }
                        Ok(())
                    });
                }
            });
        }
        let apply_radial = |editor: &Rc<Editor>| {
            let b = &editor.blocks;
            // Choice: clamp radial geometry parameters to valid UI ranges before writing.
            let start = b.radial_start.value_as_int().clamp(0, 360);
            let end = b.radial_end.value_as_int().clamp(0, 360);
            let width = b.radial_width.value_as_int().clamp(1, 64);
            let angle_steps = b.radial_angle_steps.value_as_int().clamp(1, 120);
            let angle_sep = b.radial_angle_sep.value_as_int().clamp(0, 90);
            let clockwise = b.radial_clockwise.is_active();
            // Use rounded ellipse caps when toggled on; otherwise draw flat ends.
            let bar_decoration = if b.radial_rounded_caps.is_active() {
                RadialDecoration::Ellipse
            // Draw flat arc endpoints when rounded caps are disabled.
            } else {
                RadialDecoration::None
            };
            let show_text = b.radial_show_text.is_active();
            // Choice: clamp radial text offsets to `-200..=200` px.
            let text_offset = [
                b.radial_text_offset_x.value_as_int().clamp(-200, 200),
                b.radial_text_offset_y.value_as_int().clamp(-200, 200),
            ];
            let bbox_raw = b.radial_custom_bbox.text();
            let custom_bbox = parse_custom_bbox(bbox_raw.as_str());
            let font_color = rgba_to_color(&b.radial_font_color.rgba());
            let bar_background = b
                .radial_track_visible
                .is_active()
                .then(|| rgba_to_color(&b.radial_track_color.rgba()));
            editor.edit_blocks(|theme, element| {
                // Apply radial settings only to radial presentation items.
                if let Some(item) = theme.item_mut(element)
                    && item.is_presentation(Presentation::Radial)
                {
                    let existing = item.radial_style();
                    item.options.radial = Some(RadialStyle {
                        width: Some(width),
                        angle_start: start,
                        angle_end: end,
                        angle_sep,
                        angle_steps,
                        clockwise,
                        bar_background,
                        show_text,
                        font_color: Some(font_color),
                        // Clear the custom bounding box when the entry is blank.
                        custom_bbox: if bbox_raw.trim().is_empty() {
                            None
                        // Choice: preserve the previous bounding box if non-empty input fails to parse.
                        } else {
                            custom_bbox.or(existing.custom_bbox)
                        },
                        text_offset,
                        bar_decoration,
                    });
                }
                Ok(())
            });
        };
        for spin in [
            &self.radial_start,
            &self.radial_end,
            &self.radial_width,
            &self.radial_angle_steps,
            &self.radial_angle_sep,
            &self.radial_text_offset_x,
            &self.radial_text_offset_y,
        ] {
            let edit = Rc::downgrade(editor);
            spin.connect_value_changed(move |_| {
                // Reapply radial style when any radial spin button changes.
                if let Some(editor) = edit.upgrade() {
                    apply_radial(&editor);
                }
            });
        }
        for check in [
            &self.radial_clockwise,
            &self.radial_rounded_caps,
            &self.radial_show_text,
            &self.radial_track_visible,
        ] {
            let edit = Rc::downgrade(editor);
            check.connect_toggled(move |_| {
                // Reapply radial style when any radial checkbox changes.
                if let Some(editor) = edit.upgrade() {
                    apply_radial(&editor);
                }
            });
        }
        let edit = Rc::downgrade(editor);
        self.radial_custom_bbox.connect_activate(move |_| {
            // Reapply radial style when the custom bounding box entry is submitted.
            if let Some(editor) = edit.upgrade() {
                apply_radial(&editor);
            }
        });
        for color_btn in [&self.radial_font_color, &self.radial_track_color] {
            let edit = Rc::downgrade(editor);
            color_btn.connect_color_set(move |_| {
                // Reapply radial style when a radial color picker changes.
                if let Some(editor) = edit.upgrade() {
                    apply_radial(&editor);
                }
            });
        }
        let apply_history = |editor: &Rc<Editor>| {
            let b = &editor.blocks;
            // Choice: clamp history sample length to `2..=10_000` and stroke width to `1..=128` px.
            let length = b.history_length.value_as_int().clamp(2, 10_000);
            let autoscale = b.history_autoscale.is_active();
            let line_width = b.history_line_width.value_as_int().clamp(1, 128);
            let axis_color = b
                .history_show_axes
                .is_active()
                .then(|| rgba_to_color(&b.history_axis_color.rgba()));
            editor.edit_blocks(|theme, element| {
                // Apply history chart settings only to history presentation items.
                if let Some(item) = theme.item_mut(element)
                    && item.is_presentation(Presentation::History)
                {
                    let prev = item.history_style();
                    item.options.history = Some(HistoryStyle {
                        length,
                        autoscale,
                        axis_color,
                        axis_font_size: prev.axis_font_size,
                        line_width,
                    });
                }
                Ok(())
            });
        };
        for spin in [&self.history_length, &self.history_line_width] {
            let edit = Rc::downgrade(editor);
            spin.connect_value_changed(move |_| {
                // Reapply history style when any history spin button changes.
                if let Some(editor) = edit.upgrade() {
                    apply_history(&editor);
                }
            });
        }
        for check in [&self.history_autoscale, &self.history_show_axes] {
            let edit = Rc::downgrade(editor);
            check.connect_toggled(move |_| {
                // Reapply history style when any history checkbox changes.
                if let Some(editor) = edit.upgrade() {
                    apply_history(&editor);
                }
            });
        }
        {
            let edit = Rc::downgrade(editor);
            self.history_axis_color.connect_color_set(move |_| {
                // Reapply history style when the axis color picker changes.
                if let Some(editor) = edit.upgrade() {
                    apply_history(&editor);
                }
            });
        }
        self.sync_palette_hook(editor);
    }

    /// Keeps a hook point for synchronizing palette controls on `&self` with `editor`.
    /// - `editor`: editor handle currently captured when swatch buttons are rebuilt.
    fn sync_palette_hook(&self, editor: &Rc<Editor>) {
        // Store editor reference implicitly via swatch button rebuild in update_palette.
        let _ = editor;
    }

    /// Rebuilds the palette swatch buttons on `&self` when the background image changes.
    /// - `theme`: active theme supplying the optional background image.
    /// - `editor`: editor updated when a palette swatch is clicked.
    fn update_palette(&self, theme: &Theme, editor: &Rc<Editor>) {
        let key = theme
            .background
            .as_ref()
            .map(|bg| bg.image.as_ptr() as usize);
        // Skip rebuilding swatches when the background image pointer is unchanged.
        if *self.palette_key.borrow() == key {
            return;
        }
        *self.palette_key.borrow_mut() = key;
        // Remove previously built swatch widgets before populating new ones.
        while let Some(child) = self.palette_swatches.first_child() {
            self.palette_swatches.remove(&child);
        }
        // Choice: extract 5 dominant colors from the background image for quick palette picking.
        let colors = theme
            .background
            .as_ref()
            .map(|bg| palette::extract_dominant_colors(&bg.image, 5))
            .unwrap_or_default();
        self.palette_row.set_visible(!colors.is_empty());
        for color in colors {
            let [r, g, b] = color;
            let swatch = gtk::Button::new();
            swatch.add_css_class("palette-swatch");
            swatch.set_focus_on_click(false);
            // Choice: size swatches at 24x22 px with a subtle border so they stay compact and distinct.
            swatch.set_size_request(24, 22);
            swatch.set_tooltip_text(Some(&format!("#{r:02x}{g:02x}{b:02x}")));
            let css = gtk::CssProvider::new();
            css.load_from_data(&format!(
                "button.palette-swatch {{ background: rgb({r},{g},{b}); border-radius: 5px; border: 1px solid rgba(255,255,255,0.28); padding: 0; min-width: 24px; min-height: 22px; }}"
            ));
            swatch
                .style_context()
                .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            let edit = Rc::downgrade(editor);
            swatch.connect_clicked(move |_| {
                // Ignore clicks if the editor has already been dropped.
                if let Some(editor) = edit.upgrade() {
                    // Update the default drawing color when no block is selected.
                    if editor.selection.borrow().is_empty() {
                        editor.set_draw_color(color);
                    } else {
                        // Apply the swatch color to all currently selected blocks.
                        editor.edit_blocks(|theme, element| theme.apply_color(element, color));
                    }
                }
            });
            self.palette_swatches.append(&swatch);
        }
    }

    /// Synchronizes all inspector widgets on `&self` to match the selected `elements` in `theme`.
    /// - `theme`: theme containing the items to inspect.
    /// - `elements`: currently selected canvas elements.
    fn update(&self, theme: &Theme, elements: &[Element]) {
        // Choice: suppress change handlers while programmatically refreshing controls.
        self.syncing.set(true);
        let items: Vec<&Item> = elements
            .iter()
            .filter_map(|&el| theme.item(el))
            .collect();
        // Choice: reflect properties from the last selected item when multiple items are active.
        let item = items.last().copied();
        let multi = items.len() > 1;
        self.hint.set_visible(items.is_empty());
        self.font_row.set_visible(items.iter().any(|i| i.has_font()));
        self.font_size_row
            .set_visible(items.iter().any(|i| i.has_font_size()));
        self.anchor_row
            .set_visible(items.iter().any(|i| i.has_alignment()));
        self.color_row.set_visible(!items.is_empty());
        self.shape_filled
            .set_visible(items.iter().any(|i| i.has_shape_fill()));
        self.line_width_row
            .set_visible(items.iter().any(|i| i.has_shape_line_width()));
        self.opacity_row.set_visible(items.iter().any(|i| {
            matches!(i.content, Content::Shape(..) | Content::Image { .. })
        }));
        self.corner_radius_row.set_visible(items.iter().any(|i| {
            matches!(i.content, Content::Shape(Shape::Square, _))
        }));
        // Refine color visibility to hide it when only image layers are selected.
        self.color_row
            .set_visible(items.iter().any(|i| !matches!(i.content, Content::Image { .. })));
        self.show_background
            .set_visible(items.iter().any(|i| i.has_block_background()));
        self.show_metric_label
            .set_visible(items.iter().any(|i| i.has_metric_label()));
        let content = (!multi).then(|| item.map(|item| &item.content)).flatten();
        self.text_row
            .set_visible(matches!(content, Some(Content::Label(_))));
        self.custom_row
            .set_visible(matches!(content, Some(Content::CustomMetric(_))));
        // Extract the metric kind only for a single selected metric item.
        let metric = if let Some(Content::Metric(metric, _)) = content {
            Some(*metric)
        } else {
            // Clear metric state for non-metric or multi-item selections.
            None
        };
        // Extract the shape kind only for a single selected shape item.
        let shape = if let Some(Content::Shape(shape, _)) = content {
            Some(*shape)
        } else {
            // Clear shape state for non-shape or multi-item selections.
            None
        };
        self.style_row.set_visible(metric.is_some());
        self.name.set_visible(multi || metric.is_some() || shape.is_some());
        // Display the selection count summary when multiple blocks are selected.
        if multi {
            self.name
                .set_label(&tr!(MultipleBlocksSelected, count = items.len()));
        }
        let previous = self.metric.replace(metric);
        match content {
            // Populate the label text entry when its text differs from the item.
            Some(Content::Label(text)) => {
                // Avoid resetting the entry cursor when the text is unchanged.
                if self.entry.text() != text.as_str() {
                    self.entry.set_text(text);
                }
            }
            // Populate metric name, compatible styles dropdown, and active style index.
            Some(Content::Metric(metric, style)) => {
                self.name.set_label(metric.label());
                // Rebuild style options only when switching to a different metric kind.
                if previous != Some(*metric) {
                    let options: Vec<_> = compatible_styles(*metric)
                        .map(Presentation::label)
                        .collect();
                    self.styles.set_model(Some(&gtk::StringList::new(&options)));
                }
                let index = compatible_styles(*metric).position(|option| option == *style);
                self.styles
                    .set_selected(index.map_or(gtk::INVALID_LIST_POSITION, |index| index as u32));
            }
            // Populate shape fill, clamped line width, percentage opacity, and corner radius.
            Some(Content::Shape(shape, style)) => {
                self.name.set_label(shape.label());
                self.shape_filled.set_active(style.filled);
                // Choice: clamp line width to the supported UI range.
                self.line_width
                    .set_value(f64::from(style.line_width.clamp(1, MAX_SHAPE_LINE_WIDTH)));
                // Choice: display 0..255 alpha as a rounded 0..100 percentage.
                self.opacity
                    .set_value((f64::from(style.alpha) / 255.0 * 100.0).round());
                // Choice: clamp corner radius to the supported UI range.
                self.corner_radius
                    .set_value(f64::from(style.corner_radius.clamp(0, MAX_CORNER_RADIUS)));
            }
            // Populate the image layer name and percentage opacity.
            Some(Content::Image { opacity, .. }) => {
                self.name.set_label(tr!(ImageLayer));
                // Choice: display 0..255 opacity as a rounded 0..100 percentage.
                self.opacity
                    .set_value((f64::from(*opacity) / 255.0 * 100.0).round());
            }
            // Populate custom sensor name, sample value, and presentation style.
            Some(Content::CustomMetric(sensor)) => {
                self.name.set_label(&sensor.name);
                // Avoid overwriting the name entry when it already matches.
                if self.custom_name.text() != sensor.name.as_str() {
                    self.custom_name.set_text(&sensor.name);
                }
                // Avoid overwriting the sample entry when it already matches.
                if self.custom_sample.text() != sensor.sample.as_str() {
                    self.custom_sample.set_text(&sensor.sample);
                }
                // Select the matching presentation index when found in the list.
                if let Some(idx) = Presentation::ALL
                    .iter()
                    .position(|&p| p == sensor.presentation)
                {
                    self.custom_style.set_selected(idx as u32);
                }
            }
            // Leave single-item controls untouched for empty or multi-item selections.
            None => {}
        }
        let has_metric = items.iter().any(|i| i.is_metric());
        let has_value = items.iter().any(|i| i.is_presentation(Presentation::Value));
        let has_bar = items.iter().any(|i| i.is_presentation(Presentation::Bar));
        let has_radial = items.iter().any(|i| i.is_presentation(Presentation::Radial));
        let has_history = items.iter().any(|i| i.is_presentation(Presentation::History));
        let has_clock = items.iter().any(|i| i.is_clock_or_date());
        self.advanced.set_visible(has_metric);
        self.show_unit.set_visible(has_metric);
        self.min_size_row.set_visible(has_value);
        self.interval_row.set_visible(has_metric);
        self.range_row.set_visible(has_bar || has_radial || has_history);
        self.metric_label_row
            .set_visible(!multi && item.is_some_and(Item::has_metric_label));
        self.block_bg_row
            .set_visible(items.iter().any(|i| i.has_block_background()));
        self.format_row.set_visible(!multi && has_clock);
        self.bar_box.set_visible(has_bar);
        self.radial_box.set_visible(has_radial);
        self.history_box.set_visible(has_history);

        // Sync detailed font, alignment, color, and style controls when an item is selected.
        if let Some(item) = item {
            let current_font = item.font().unwrap_or(theme::DEFAULT_FONT);
            let mut desired_paths: Vec<String> = theme::FONTS
                .iter()
                .map(|font| font.path.to_owned())
                .collect();
            let selected_font = desired_paths
                .iter()
                .position(|path| path == current_font)
                .unwrap_or_else(|| {
                    // Choice: append custom font paths so non-builtin fonts stay selectable.
                    desired_paths.push(current_font.to_owned());
                    desired_paths.len() - 1
                });
            // Rebuild the font dropdown model only when the available font list changes.
            if *self.font_paths.borrow() != desired_paths {
                let mut labels: Vec<&str> = theme::FONTS.iter().map(|font| font.label).collect();
                // Display the raw path as the label for an appended custom font.
                if desired_paths.len() > theme::FONTS.len() {
                    labels.push(current_font);
                }
                self.fonts.set_model(Some(&gtk::StringList::new(&labels)));
                *self.font_paths.borrow_mut() = desired_paths;
            }
            self.fonts.set_selected(selected_font as u32);

            let displayed_size = item
                .explicit_font_size()
                .unwrap_or_else(|| current_auto_size(item));
            // Choice: clamp displayed font size to 1..=128 px.
            self.font_size
                .set_value(f64::from(displayed_size.clamp(1, 128)));

            // Select the active horizontal alignment option when present.
            if let Some(index) = TextAlign::ALL
                .iter()
                .position(|&align| align == item.alignment())
            {
                self.horizontal_anchor.set_selected(index as u32);
            }
            // Select the active vertical alignment option when present.
            if let Some(index) = VerticalAlign::ALL
                .iter()
                .position(|&align| align == item.vertical_alignment())
            {
                self.vertical_anchor.set_selected(index as u32);
            }

            self.show_background.set_active(item.show_background);
            self.show_metric_label.set_active(item.show_metric_label);
            self.color.set_rgba(&color_to_rgba(item.color));

            self.show_unit.set_active(item.show_unit());
            // Choice: clamp minimum font size to 0..=64 px.
            self.min_size
                .set_value(f64::from(item.min_size().unwrap_or(0).clamp(0, 64)));
            let default_interval = match item.content {
                // Use the metric's own default refresh interval.
                Content::Metric(m, _) => m.default_interval(),
                // Choice: fall back to a 1-second interval for non-metric items.
                _ => 1,
            };
            // Choice: clamp refresh interval to 1..=3600 seconds.
            self.interval.set_value(f64::from(
                item.interval().unwrap_or(default_interval).clamp(1, 3600),
            ));
            // Populate min/max range controls only for metric items.
            if let Content::Metric(m, _) = item.content {
                let (min, max) = item.range(m);
                self.range_min.set_value(min);
                self.range_max.set_value(max);
            }
            self.metric_label_entry
                .set_text(item.metric_label_text().unwrap_or(""));
            // Choice: fall back to the default metric label color when unset.
            self.metric_label_color.set_rgba(&color_to_rgba(
                item.metric_label_color().unwrap_or(crate::render::METRIC_LABEL),
            ));
            // Choice: fall back to dark slate [22, 33, 50] for block backgrounds when unset.
            self.block_bg_color.set_rgba(&color_to_rgba(
                item.block_background_color().unwrap_or([22, 33, 50]),
            ));
            self.format_entry.set_text(item.format().unwrap_or(""));
            self.bar_outline.set_active(item.bar_outline());
            self.bar_reverse.set_active(item.reverse_direction());
            self.bar_track_color
                .set_rgba(&color_to_rgba(item.bar_track_color()));
            let radial = item.radial_style();
            self.radial_start.set_value(f64::from(radial.angle_start));
            self.radial_end.set_value(f64::from(radial.angle_end));
            // Choice: clamp radial ring width (1..=64), steps (1..=120), separation (0..=90), and offsets (-200..=200).
            self.radial_width
                .set_value(f64::from(radial.width.unwrap_or(8).clamp(1, 64)));
            self.radial_angle_steps
                .set_value(f64::from(radial.angle_steps.clamp(1, 120)));
            self.radial_angle_sep
                .set_value(f64::from(radial.angle_sep.clamp(0, 90)));
            self.radial_clockwise.set_active(radial.clockwise);
            self.radial_rounded_caps
                .set_active(radial.bar_decoration == RadialDecoration::Ellipse);
            self.radial_show_text.set_active(radial.show_text);
            self.radial_text_offset_x
                .set_value(f64::from(radial.text_offset[0].clamp(-200, 200)));
            self.radial_text_offset_y
                .set_value(f64::from(radial.text_offset[1].clamp(-200, 200)));
            let bbox_text = radial
                .custom_bbox
                .map_or_else(String::new, |[x1, y1, x2, y2]| {
                    format!("{x1}, {y1}, {x2}, {y2}")
                });
            // Avoid resetting the custom bounding-box entry when its text is unchanged.
            if self.radial_custom_bbox.text().as_str() != bbox_text {
                self.radial_custom_bbox.set_text(&bbox_text);
            }
            // Choice: default radial font color to item color when no override is set.
            self.radial_font_color
                .set_rgba(&color_to_rgba(radial.font_color.unwrap_or(item.color)));
            self.radial_track_visible
                .set_active(radial.bar_background.is_some());
            // Choice: fall back to the default meter track color when radial background is unset.
            self.radial_track_color.set_rgba(&color_to_rgba(
                radial.bar_background.unwrap_or(crate::render::METER_TRACK),
            ));
            let history = item.history_style();
            self.history_length.set_value(f64::from(history.length));
            self.history_autoscale.set_active(history.autoscale);
            self.history_line_width
                .set_value(f64::from(history.line_width));
            self.history_show_axes
                .set_active(history.axis_color.is_some());
            // Choice: default history axis color picker to item color when axes are unset.
            self.history_axis_color
                .set_rgba(&color_to_rgba(history.axis_color.unwrap_or(item.color)));
        }
        self.syncing.set(false);
    }
}

/// Converts an RGB `Color` into an opaque `gdk::RGBA` value.
/// - `color`: RGB color bytes in `0..=255`.
fn color_to_rgba(color: Color) -> gdk::RGBA {
    // Choice: normalize each 8-bit channel to 0.0..=1.0 with full alpha.
    let [r, g, b] = color.map(|c| f32::from(c) / 255.0);
    gdk::RGBA::new(r, g, b, 1.0)
}

/// Converts a `gdk::RGBA` color into an RGB `Color`, discarding alpha.
/// - `rgba`: GTK color with channels in `0.0..=1.0`.
fn rgba_to_color(rgba: &gdk::RGBA) -> Color {
    // Choice: round scaled channels to the nearest u8 value.
    [rgba.red(), rgba.green(), rgba.blue()].map(|c| (c * 255.0).round() as u8)
}

/// Creates a list item factory that renders string entries as left-aligned labels.
/// - `ellipsize`: whether long font labels should be truncated with an ellipsis.
fn font_item_factory(ellipsize: bool) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, object| {
        // Ignore unexpected list object types.
        let Some(item) = object.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let widget = gtk::Label::builder().xalign(0.0).build();
        // Truncate long labels when used inside narrow dropdown buttons.
        if ellipsize {
            widget.set_ellipsize(gtk::pango::EllipsizeMode::End);
            // Choice: cap ellipsized font labels at 18 characters for compact layout.
            widget.set_max_width_chars(18);
        }
        item.set_child(Some(&widget));
    });
    factory.connect_bind(|_, object| {
        // Ignore unexpected list object types.
        let Some(item) = object.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        // Update the child label text when both widget and string model item match expected types.
        if let Some(label) = item.child().and_downcast::<gtk::Label>()
            && let Some(string) = item.item().and_downcast::<gtk::StringObject>()
        {
            label.set_label(&string.string());
        }
    });
    factory
}

/// Computes the automatic font size used when an item has no explicit size override.
/// - `item`: theme item whose content and geometry determine the fitted font size.
fn current_auto_size(item: &Item) -> i32 {
    match &item.content {
        // Fit static label text within the full item rectangle up to 28 px.
        Content::Label(text) => item_font_size(item, text, item.rect, 28),
        // Fit numeric metric values within the value rectangle up to 30 px.
        Content::Metric(metric, Presentation::Value) => item_font_size(
            item,
            metric.fitting_text(),
            item.metric_value_rect(Presentation::Value),
            30,
        ),
        // Fit radial gauge text inside its inner radial text rectangle up to 23 px.
        Content::Metric(metric, Presentation::Radial) => item_font_size(
            item,
            metric.fitting_text(),
            radial_text_rect(item.metric_value_rect(Presentation::Radial)),
            23,
        ),
        // Choice: default all other content kinds to 16 px.
        Content::Metric(..) | Content::CustomMetric(_) | Content::Shape(..) | Content::Image { .. } => 16,
    }
}

/// Returns an iterator over all presentation styles supported by `metric`.
/// - `metric`: metric used to filter `Presentation::ALL`.
fn compatible_styles(metric: Metric) -> impl Iterator<Item = Presentation> {
    Presentation::ALL
        .into_iter()
        // Keep only presentation styles compatible with the given metric.
        .filter(move |&style| metric.supports(style))
}

/// Builds and presents the main editor window for `app`.
/// - `app`: GTK application owning the main window.
/// - `preferences`: initial palette, screen profile, drawing color, and grid settings.
/// - `initial_path`: optional project file to open after constructing the window.
pub fn build(app: &gtk::Application, preferences: Preferences, initial_path: Option<&Path>) {
    let style = gtk::CssProvider::new();
    preferences.palette.apply(&style);
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("GTK display"),
        &style,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    // Choice: open with a 1130x780 window to fit the ribbon, canvas, and inspector comfortably.
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Turing Screen Design")
        .default_width(1130)
        .default_height(780)
        .build();
    window.add_css_class("editor");
    window.add_css_class(&format!("palette-{}", preferences.palette.key()));
    let title = label("Turing Screen Design", "brand-title");
    let project_name = label(tr!(NewProject), "save-status");
    project_name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    project_name.set_max_width_chars(30);
    let modified_indicator = label(tr!(ModifiedSuffix), "save-status");
    modified_indicator.add_css_class("modified");
    modified_indicator.set_visible(false);
    let project_line = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    project_line.append(&project_name);
    project_line.append(&modified_indicator);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 0);
    titles.append(&title);
    titles.append(&project_line);
    let brand = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let mark = icon(Icon::Display, 20);
    mark.add_css_class("brand-icon");
    brand.append(&mark);
    brand.append(&titles);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let header = gtk::HeaderBar::builder().title_widget(&spacer).build();
    header.pack_start(&brand);
    header.add_css_class("editor-header");
    window.set_titlebar(Some(&header));

    let workspace = gtk::Box::new(gtk::Orientation::Vertical, 7);
    let area = gtk::DrawingArea::builder()
        .content_width(310)
        .content_height(270)
        .focusable(true)
        .hexpand(true)
        .vexpand(true)
        .build();
    let empty = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let profile = label("", "profile");
    let profiles = screen_menu();
    let zoom_level = label("", "secondary");
    let save = gio::SimpleAction::new("save", None);
    let save_as = gio::SimpleAction::new("save-as", None);
    let undo = gio::SimpleAction::new("undo", None);
    let redo = gio::SimpleAction::new("redo", None);
    let status = label("", "status");
    status.set_selectable(true);
    status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let geometry = std::array::from_fn(|_| {
        let entry = gtk::Entry::builder()
            .width_chars(5)
            .max_width_chars(7)
            .max_length(12)
            .input_purpose(gtk::InputPurpose::Number)
            .placeholder_text("—")
            .enable_undo(false)
            .build();
        entry.add_css_class("geometry-value");
        entry
    });
    let aspect_lock = aspect_lock_button();

    let selection_hint = label("", "secondary");
    selection_hint.set_ellipsize(gtk::pango::EllipsizeMode::End);
    selection_hint.set_max_width_chars(26);
    let save_button = graphic_button(Icon::Save, tr!(SaveProject), false);
    save_button.set_tooltip_text(Some(tr!(SaveProjectHelp)));
    save_button.set_action_name(Some("win.save"));
    let undo_button = graphic_button(Icon::Undo, tr!(Undo), false);
    undo_button.set_tooltip_text(Some(tr!(UndoHelp)));
    undo_button.set_action_name(Some("win.undo"));
    let redo_button = graphic_button(Icon::Redo, tr!(Redo), false);
    redo_button.set_tooltip_text(Some(tr!(RedoHelp)));
    redo_button.set_action_name(Some("win.redo"));

    let preview_button = gtk::ToggleButton::new();
    preview_button.add_css_class("project-control");
    set_preview_button(&preview_button, false, false);

    let editor = Rc::new(Editor {
        window: window.downgrade(),
        style: RefCell::new(style),
        workspace: workspace.downgrade(),
        project: RefCell::new(Project::new(preferences.profile)),
        preferences: RefCell::new(preferences.clone()),
        live_collector: RefCell::new(LiveCollector::new()),
        live_snapshot: RefCell::new(None),
        live_timer: RefCell::new(None),
        drag: RefCell::new(None),
        save_action: save.clone(),
        undo_action: undo.clone(),
        redo_action: redo.clone(),
        clipboard_items: RefCell::new(Vec::new()),
        clipboard_style: RefCell::new(None),
        marquee: Cell::new(None),
        eyedropper_active: Cell::new(false),
        align_action: gio::SimpleAction::new("align-selection", Some(glib::VariantTy::UINT32)),
        size_action: gio::SimpleAction::new("size-selection", Some(glib::VariantTy::UINT32)),
        distribute_action: gio::SimpleAction::new(
            "distribute-selection",
            Some(glib::VariantTy::UINT32),
        ),
        group_action: gio::SimpleAction::new("group-selection", None),
        ungroup_action: gio::SimpleAction::new("ungroup-selection", None),
        selection: RefCell::new(Vec::new()),
        selection_hint: selection_hint.downgrade(),
        geometry: geometry.each_ref().map(|label| label.downgrade()),
        aspect_lock: aspect_lock.downgrade(),
        temporary_aspect_lock: Cell::new(true),
        syncing_geometry: Cell::new(false),
        blocks: BlockControls::new(),
        checks: ThemeChecks::new(),
        preview: Cell::new(None),
        preview_button: preview_button.downgrade(),
        show_outlines: Cell::new(false),
        draw_color: Cell::new(preferences.color),
        draw_filled: Cell::new(true),
        draw_line_width: Cell::new(DEFAULT_SHAPE_LINE_WIDTH),
        draw_alpha: Cell::new(255),
        draw_corner_radius: Cell::new(0),
        guides: Cell::new(Guides::default()),
        zoom: Cell::new(CanvasZoom::default()),
        zoom_level: zoom_level.downgrade(),
        space_held: Cell::new(false),
        pan: Cell::new(None),
        area: area.downgrade(),
        empty: empty.downgrade(),
        profile: profile.downgrade(),
        profile_menu: profiles.downgrade(),
        orientation_action: gio::SimpleAction::new_stateful(
            "screen-orientation",
            Some(glib::VariantTy::STRING),
            &preferences.profile.orientation().to_variant(),
        ),
        project_name: project_name.downgrade(),
        modified_indicator: modified_indicator.downgrade(),
        layers: LayerTree::new(),
        status: status.downgrade(),
    });
    editor.blocks.connect(&editor);
    let edit = Rc::downgrade(&editor);
    editor.checks.list.connect_row_activated(move |_, row| {
        // Jump to the activated issue if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.select_issue(row.index() as usize);
        }
    });
    let edit = editor.clone();
    profiles.connect_selected_notify(move |menu| {
        // Switch screen format while preserving the current orientation.
        if let Some(screen) = ScreenFormat::all().nth(menu.selected() as usize) {
            let current = edit.project.borrow().theme.profile;
            edit.change_profile(Profile::new(screen, current.is_landscape()));
        }
    });
    let edit = Rc::downgrade(&editor);
    editor
        .orientation_action
        .connect_change_state(move |_, value| {
            let landscape = match value.and_then(glib::Variant::str) {
                // Switch to portrait orientation.
                Some("portrait") => false,
                // Switch to landscape orientation.
                Some("landscape") => true,
                // Ignore unrecognized orientation action values.
                _ => return,
            };
            // Apply the new orientation while preserving the current screen format.
            if let Some(editor) = edit.upgrade() {
                let screen = editor.project.borrow().theme.profile.screen();
                editor.change_profile(Profile::new(screen, landscape));
            }
        });
    window.add_action(&editor.orientation_action);

    let summary = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    summary.append(&profile);
    summary.append(&selection_hint);
    summary.append(&editor.checks.button);
    header.pack_end(&summary);

    let files = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    connect_project_actions(app, &window, &files, &editor, &save_as);
    append_open_export(&files, &window, &editor, &status);
    let save_as_btn = ribbon_button(Icon::Save, tr!(SaveAs));
    save_as_btn.set_action_name(Some("win.save-as"));
    files.append(&save_as_btn);
    let templates_btn = ribbon_button(Icon::Template, tr!(Templates));
    templates_btn.connect_clicked({
        let owner = window.downgrade();
        let edit = Rc::clone(&editor);
        move |_| {
            // Open the templates dialog only if the main window is still alive.
            if let Some(window) = owner.upgrade() {
                show_templates_dialog(&window, &edit);
            }
        }
    });
    files.append(&templates_btn);
    files.append(&recent_menu_button(&window, &editor));
    let test_python_btn = ribbon_button(Icon::Play, tr!(InstallAndTest));
    test_python_btn.set_tooltip_text(Some(tr!(InstallAndTestHelp)));
    test_python_btn.connect_clicked({
        let edit = Rc::clone(&editor);
        move |_| edit.install_and_test_python()
    });
    files.append(&test_python_btn);
    let preferences_button = ribbon_button(Icon::Settings, tr!(Settings));
    let edit = editor.clone();
    let owner = window.downgrade();
    preferences_button.connect_clicked(move |_| {
        // Open settings only if the main window is still alive.
        if let Some(window) = owner.upgrade() {
            show_settings(&window, &edit);
        }
    });
    let preferences_controls = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    preferences_controls.add_css_class("ribbon-menus");
    preferences_controls.append(&color_menu(&editor));
    preferences_controls.append(&preferences_button);

    let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.set_vexpand(true);
    connect_object_actions(&editor, &window);

    let scenario = gtk::DropDown::from_strings(&Scenario::ALL.map(Scenario::label));
    // Choice: preselect the second scenario (Load) and show the picker only in preview mode.
    scenario.set_selected(1);
    scenario.set_visible(false);
    scenario.set_tooltip_text(Some(tr!(PreviewScenario)));
    let update_monitor = about::UpdateMonitor::new();
    let (about_button, update_banner) = about::build_controls(&window, &update_monitor);
    let quick = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    quick.append(&save_button);
    quick.append(&undo_button);
    quick.append(&redo_button);
    quick.append(&scenario);
    quick.append(&preview_button);
    quick.append(&about_button);
    let ribbon = ribbon::Ribbon::new(&quick);
    ribbon.add_page(
        "file",
        tr!(RibbonFile),
        &[
            ribbon::group(tr!(RibbonProject), &files),
            ribbon::group(tr!(Settings), &preferences_controls),
        ],
    );
    let home_files = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    append_open_export(&home_files, &window, &editor, &status);
    let home_insert = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let blocks = ribbon_button(Icon::Blocks, tr!(RibbonBlocks));
    blocks.connect_clicked({
        let stack = ribbon.stack.downgrade();
        move |_| {
            // Switch the ribbon stack to the essentials block page when still alive.
            if let Some(stack) = stack.upgrade() {
                stack.set_visible_child_name(ribbon::ESSENTIALS);
            }
        }
    });
    home_insert.append(&blocks);
    let shortcuts = gtk::Grid::builder()
        .column_spacing(4)
        .row_spacing(4)
        .valign(gtk::Align::Center)
        .build();
    shortcuts.attach(&ribbon::metric_tile(&editor, Metric::Cpu, true), 0, 0, 1, 1);
    shortcuts.attach(&ribbon::metric_tile(&editor, Metric::Ram, true), 0, 1, 1, 1);
    shortcuts.attach(&ribbon::label_tile(&editor, true), 1, 0, 1, 1);
    shortcuts.attach(&ribbon::background_tile(&window, &editor, true), 1, 1, 1, 1);
    home_insert.append(&shortcuts);

    let home_preview = ribbon_preview_button(&preview_button);
    let view_preview = ribbon_preview_button(&preview_button);
    let home_view = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    home_view.append(&home_preview);
    let home_zoom = label("", "secondary");
    zoom_level
        .bind_property("label", &home_zoom, "label")
        .sync_create()
        .build();
    home_view.append(&zoom_controls(&editor, &home_zoom));
    let home_arrange = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    home_arrange.add_css_class("arrange-shortcuts");
    for (index, commands) in arrange_controls(&editor, [3, 2, 1, 1]).iter().enumerate() {
        // Insert a vertical separator between consecutive arrange command groups.
        if index > 0 {
            home_arrange.append(&gtk::Separator::new(gtk::Orientation::Vertical));
        }
        home_arrange.append(commands);
    }
    let home_clipboard = gtk::Grid::builder()
        .column_spacing(4)
        .row_spacing(4)
        .valign(gtk::Align::Center)
        .build();
    let copy_btn = graphic_button(Icon::Copy, tr!(Copy), true);
    copy_btn.set_focus_on_click(false);
    copy_btn.connect_clicked({
        let edit = Rc::downgrade(&editor);
        move |_| {
            // Copy the selected blocks if the editor is still alive.
            if let Some(edit) = edit.upgrade() {
                edit.copy_selection();
            }
        }
    });
    let paste_btn = graphic_button(Icon::Paste, tr!(Paste), true);
    paste_btn.set_focus_on_click(false);
    paste_btn.connect_clicked({
        let edit = Rc::downgrade(&editor);
        move |_| {
            // Paste clipboard blocks if the editor is still alive.
            if let Some(edit) = edit.upgrade() {
                edit.paste_clipboard();
            }
        }
    });
    let copy_style_btn = graphic_button(Icon::Palette, tr!(CopyStyle), true);
    copy_style_btn.set_focus_on_click(false);
    copy_style_btn.connect_clicked({
        let edit = Rc::downgrade(&editor);
        move |_| {
            // Copy the active block style if the editor is still alive.
            if let Some(edit) = edit.upgrade() {
                edit.copy_style();
            }
        }
    });
    let paste_style_btn = graphic_button(Icon::Check, tr!(PasteStyle), true);
    paste_style_btn.set_focus_on_click(false);
    paste_style_btn.connect_clicked({
        let edit = Rc::downgrade(&editor);
        move |_| {
            // Paste the copied style onto selected blocks if the editor is still alive.
            if let Some(edit) = edit.upgrade() {
                edit.paste_style();
            }
        }
    });
    home_clipboard.attach(&copy_btn, 0, 0, 1, 1);
    home_clipboard.attach(&paste_btn, 0, 1, 1, 1);
    home_clipboard.attach(&copy_style_btn, 1, 0, 1, 1);
    home_clipboard.attach(&paste_style_btn, 1, 1, 1, 1);

    ribbon.add_page(
        "home",
        tr!(RibbonHome),
        &[
            ribbon::group(tr!(RibbonProject), &home_files),
            ribbon::group(tr!(RibbonInsert), &home_insert),
            ribbon::group(tr!(Copy), &home_clipboard),
            ribbon::group(tr!(RibbonLayout), &home_arrange),
            ribbon::group(tr!(RibbonView), &home_view),
        ],
    );
    let screen = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    screen.set_valign(gtk::Align::Center);
    screen.append(&profiles);
    for (name, landscape) in [(tr!(Portrait), false), (tr!(Landscape), true)] {
        // Map boolean orientation flag to the stateful action target string.
        let orientation = if landscape { "landscape" } else { "portrait" };
        let button = gtk::ToggleButton::new();
        button.add_css_class("project-control");
        button.add_css_class("screen-orientation");
        button.set_child(Some(&ribbon::orientation_icon(landscape)));
        button.set_tooltip_text(Some(name));
        button.set_action_target_value(Some(&orientation.to_variant()));
        button.set_action_name(Some("win.screen-orientation"));
        screen.append(&button);
    }
    let outlines_button = gtk::ToggleButton::new();
    outlines_button.add_css_class("project-control");
    outlines_button.add_css_class("ribbon-command");
    outlines_button.set_focus_on_click(false);
    outlines_button.set_child(Some(&ribbon::outlines_face(tr!(ObjectOutlines))));
    outlines_button.set_tooltip_text(Some(tr!(ShowObjectOutlines)));
    let edit = editor.clone();
    outlines_button.connect_toggled(move |button| {
        let active = button.is_active();
        edit.show_outlines.set(active);
        // Switch tooltip text to describe the opposite toggle action.
        button.set_tooltip_text(Some(if active {
            tr!(HideObjectOutlines)
        } else {
            // Prompt to show outlines when currently hidden.
            tr!(ShowObjectOutlines)
        }));
        edit.draw();
    });
    let grid_group = gtk::Box::new(gtk::Orientation::Vertical, 4);
    grid_group.set_valign(gtk::Align::Center);
    let grid_toggles = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    let initial_grid = editor.preferences.borrow().grid;
    let show_grid = gtk::ToggleButton::new();
    show_grid.add_css_class("project-control");
    show_grid.set_focus_on_click(false);
    show_grid.set_active(initial_grid.visible);
    show_grid.set_child(Some(&graphic_label(Icon::Grid, tr!(ShowGrid), true)));
    let snap_grid = gtk::ToggleButton::new();
    snap_grid.add_css_class("project-control");
    snap_grid.set_focus_on_click(false);
    snap_grid.set_active(initial_grid.snap);
    snap_grid.set_child(Some(&label(tr!(SnapToGrid), "control-label")));
    let step_labels = GridSettings::STEPS.map(|s| format!("{s} px"));
    let step_refs: Vec<&str> = step_labels.iter().map(String::as_str).collect();
    let grid_step = gtk::DropDown::from_strings(&step_refs);
    grid_step.set_tooltip_text(Some(tr!(GridStep)));
    // Choice: fall back to the second grid step when the stored step is not found.
    let step_index = GridSettings::STEPS
        .iter()
        .position(|&s| s == initial_grid.step)
        .unwrap_or(1) as u32;
    grid_step.set_selected(step_index);
    show_grid.connect_toggled({
        let edit = Rc::downgrade(&editor);
        move |button| {
            // Persist grid visibility and redraw when the editor is still alive.
            if let Some(edit) = edit.upgrade() {
                let mut prefs = edit.preferences.borrow().clone();
                prefs.grid.visible = button.is_active();
                let _ = edit.save_preferences(prefs);
                edit.draw();
            }
        }
    });
    snap_grid.connect_toggled({
        let edit = Rc::downgrade(&editor);
        move |button| {
            // Persist grid snapping preference when the editor is still alive.
            if let Some(edit) = edit.upgrade() {
                let mut prefs = edit.preferences.borrow().clone();
                prefs.grid.snap = button.is_active();
                let _ = edit.save_preferences(prefs);
            }
        }
    });
    grid_step.connect_selected_notify({
        let edit = Rc::downgrade(&editor);
        move |picker| {
            // Persist the newly chosen grid step and redraw when valid.
            if let Some(edit) = edit.upgrade()
                && let Some(&step) = GridSettings::STEPS.get(picker.selected() as usize)
            {
                let mut prefs = edit.preferences.borrow().clone();
                prefs.grid.step = step;
                let _ = edit.save_preferences(prefs);
                edit.draw();
            }
        }
    });
    grid_toggles.append(&show_grid);
    grid_toggles.append(&snap_grid);
    grid_group.append(&grid_toggles);
    grid_group.append(&grid_step);

    ribbon.add_page(
        "view",
        tr!(RibbonView),
        &[
            ribbon::group(tr!(RibbonScreen), &screen),
            ribbon::group(tr!(RibbonZoom), &zoom_controls(&editor, &zoom_level)),
            ribbon::group(tr!(Canvas), &outlines_button),
            ribbon::group(tr!(BackdropStyle), &backdrop_menu_button(&editor)),
            ribbon::group(tr!(ThemeMetadata), &theme_metadata_menu_button(&editor)),
            ribbon::group(tr!(RibbonGrid), &grid_group),
            ribbon::group(tr!(SimulatedPreview), &view_preview),
        ],
    );
    let [alignment, sizes, distribution, grouping] = arrange_controls(&editor, [3, 3, 2, 2]);
    ribbon.add_page(
        "arrange",
        tr!(RibbonArrange),
        &[
            ribbon::group(tr!(Align), &alignment),
            ribbon::group(tr!(SameSize), &sizes),
            ribbon::group(tr!(Distribute), &distribution),
            ribbon::group(tr!(Group), &grouping),
        ],
    );
    let insertion_pages = ribbon.add_insertion_pages(&window, &editor);
    ribbon.stack.set_visible_child_name(ribbon::ESSENTIALS);
    let (tile_drop, file_drop) =
        build_workspace(&workspace, &editor, &window, &area, &empty, &status);
    let inspector = build_inspector(&editor, &geometry, &aspect_lock);
    body.append(&workspace);
    body.append(&inspector);
    layout.append(&ribbon.widget);
    layout.append(&update_banner);
    status.add_css_class("editor-status");
    status.set_visible(false);
    layout.append(&status);
    layout.append(&body);

    let edit = editor.clone();
    scenario.connect_selected_notify(move |picker| {
        // Update the active preview scenario only while preview mode is enabled.
        if edit.preview.get().is_some()
            && let Some(&scenario) = Scenario::ALL.get(picker.selected() as usize)
        {
            edit.preview.set(Some(scenario));
            edit.sync_live_timer();
            edit.draw();
        }
    });
    let edit = editor.clone();
    preview_button.connect_toggled(move |button| {
        edit.cancel_drag();
        let active = button.is_active();
        // Choice: fall back to the Load scenario if the selected index is out of range.
        edit.preview.set(active.then(|| {
            Scenario::ALL
                .get(scenario.selected() as usize)
                .copied()
                .unwrap_or(Scenario::Load)
        }));
        edit.sync_live_timer();
        set_preview_button(button, active, false);
        for button in [&home_preview, &view_preview] {
            set_preview_button(button, active, true);
        }
        for page in &insertion_pages {
            page.set_sensitive(!active);
        }
        shortcuts.set_sensitive(!active);
        outlines_button.set_sensitive(!active);
        inspector.set_visible(!active);
        edit.checks.button.set_visible(!active);
        selection_hint.set_visible(!active);
        profiles.set_sensitive(!active);
        edit.orientation_action.set_enabled(!active);
        // Disable drag-and-drop targets while preview mode is active.
        let drop_actions = if active {
            gdk::DragAction::empty()
        } else {
            // Re-enable copy drops when leaving preview mode.
            gdk::DragAction::COPY
        };
        tile_drop.set_actions(drop_actions);
        file_drop.set_actions(drop_actions);
        scenario.set_visible(active);
        empty.set_visible(!active && edit.project.borrow().theme.is_empty());
        edit.update_selection();
    });
    editor.refresh();
    // Open the requested project file on startup and report the outcome in the status bar.
    if let Some(path) = initial_path {
        match editor.open_path(path) {
            // Show the confirmation message on success.
            Ok(message) => editor.message(&message, false),
            // Surface the error message when opening fails.
            Err(error) => editor.message(&error, true),
        }
    }
    window.set_child(Some(&layout));
    update_monitor.refresh();
    window.present();
}

/// Builds a large ribbon button displaying an icon, label, and tooltip.
/// - `glyph`: icon shown on the ribbon button.
/// - `text`: label and tooltip text displayed for the command.
fn ribbon_button(glyph: Icon, text: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("project-control");
    button.add_css_class("ribbon-command");
    // Choice: use the large vertical ribbon command face for primary actions.
    button.set_child(Some(&ribbon::command_face(glyph, text, true)));
    button.set_tooltip_text(Some(text));
    button
}

/// Appends open, save, rename, and export buttons to the ribbon controls box.
/// - `controls`: horizontal box receiving the project file buttons.
/// - `window`: parent application window used for dialogs.
/// - `editor`: shared editor state used by file actions and drops.
/// - `status`: status label passed to the export drag-and-drop handler.
fn append_open_export(
    controls: &gtk::Box,
    window: &gtk::ApplicationWindow,
    editor: &Rc<Editor>,
    status: &gtk::Label,
) {
    let open = ribbon_button(Icon::FolderOpen, tr!(Open));
    open.set_tooltip_text(Some(tr!(OpenHelp)));
    connect_file_button(&open, window, editor, FileCommand::Open);
    controls.append(&open);

    let save = ribbon_button(Icon::Save, tr!(SaveProject));
    save.set_tooltip_text(Some(tr!(SaveProjectHelp)));
    save.set_action_name(Some("win.save"));
    controls.append(&save);

    let rename = ribbon_button(Icon::Edit, tr!(RenameProject));
    rename.set_tooltip_text(Some(tr!(RenameProjectHelp)));
    // Choice: downgrade the window reference to avoid a cycle inside the click handler.
    let owner = window.downgrade();
    let edit = Rc::clone(editor);
    rename.connect_clicked(move |_| {
        // Open the rename dialog only while the parent window is still alive.
        if let Some(window) = owner.upgrade() {
            show_rename_project(&window, &edit);
        }
    });
    controls.append(&rename);

    let export = ribbon_button(Icon::Export, tr!(Export));
    export.add_css_class("export-target");
    export.set_tooltip_text(Some(tr!(ExportHelp)));
    connect_file_button(&export, window, editor, FileCommand::Export);
    let editor = Rc::clone(editor);
    // Choice: accept dropped folders directly on the export button as a quick export target.
    add_file_drop(&export, status, move |path, _, _| editor.export_to(&path));
    controls.append(&export);
}

/// Updates a preview toggle button's icon, caption, and tooltip for its active state.
/// - `button`: toggle button whose face and tooltip are updated.
/// - `active`: whether preview mode is currently enabled.
/// - `large`: whether to render the full ribbon command face instead of a compact icon.
fn set_preview_button(button: &gtk::ToggleButton, active: bool, large: bool) {
    // Show the close-preview state when active, otherwise offer to open preview mode.
    let (glyph, caption) = if active {
        (Icon::Edit, tr!(ClosePreview))
    } else {
        (Icon::Preview, tr!(OpenPreview))
    };
    // Render the labeled ribbon layout when large, or a compact 16 px icon otherwise.
    if large {
        button.set_child(Some(&ribbon::command_face(glyph, caption, true)));
    } else {
        // Choice: use a 16 px icon with no text in compact toolbar spaces.
        button.set_child(Some(&icon(glyph, 16)));
    }
    button.set_tooltip_text(Some(caption));
}

/// Creates a ribbon preview toggle synchronized with an existing toggle button.
/// - `toggle`: source preview toggle whose `active` state is kept in sync.
fn ribbon_preview_button(toggle: &gtk::ToggleButton) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();
    button.add_css_class("project-control");
    button.add_css_class("ribbon-command");
    button.add_css_class("ribbon-preview");
    set_preview_button(&button, false, true);
    // Choice: bind `active` bidirectionally with `sync_create` so both toggles stay consistent.
    toggle
        .bind_property("active", &button, "active")
        .bidirectional()
        .sync_create()
        .build();
    button
}

/// Builds the zoom stepper and fit-to-view controls for the canvas toolbar.
/// - `editor`: shared editor state updated by zoom actions.
/// - `level`: label displaying the current zoom percentage.
fn zoom_controls(editor: &Rc<Editor>, level: &gtk::Label) -> gtk::Box {
    let step = |symbol: &str, tooltip: &str, delta| {
        let button = gtk::Button::with_label(symbol);
        button.add_css_class("project-control");
        button.add_css_class("zoom-step");
        button.set_tooltip_text(Some(tooltip));
        // Choice: disable focus-on-click so zooming does not steal keyboard focus from the canvas.
        button.set_focus_on_click(false);
        let editor = Rc::downgrade(editor);
        button.connect_clicked(move |_| {
            // Apply the zoom step only while both the editor and drawing area still exist.
            if let Some(editor) = editor.upgrade()
                && let Some(area) = editor.area.upgrade()
            {
                editor.scroll_zoom(Size::new(area.width(), area.height()), None, delta);
            }
        });
        button
    };
    // Choice: reserve 6 characters centered so percentage updates do not shift sibling buttons.
    level.set_width_chars(6);
    level.set_xalign(0.5);
    level.set_tooltip_text(Some(tr!(ZoomTooltip)));
    let stepper = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    // Choice: pass positive delta to zoom out and negative delta to zoom in, matching scroll zoom.
    stepper.append(&step("−", tr!(ZoomOut), 1.0));
    stepper.append(level);
    stepper.append(&step("+", tr!(ZoomIn), -1.0));
    let controls = gtk::Box::new(gtk::Orientation::Vertical, 4);
    controls.set_valign(gtk::Align::Center);
    controls.append(&stepper);
    let fit = graphic_button(Icon::ZoomFit, tr!(Fit), true);
    fit.set_tooltip_text(Some(tr!(FitHelp)));
    fit.set_focus_on_click(false);
    let editor = Rc::clone(editor);
    fit.connect_clicked(move |_| editor.set_zoom(CanvasZoom::default()));
    controls.append(&fit);
    controls
}

#[derive(Clone, Copy)]
enum UnsavedPrompt {
    Close,
    Switch,
}

/// Creates a styled modal dialog window that closes when Escape is pressed.
/// - `window`: parent application window the modal is transient for.
/// - `title`: window title assigned to the modal dialog.
/// - `width`: default width of the modal window in pixels.
/// - `resizable`: whether the user may resize the modal window.
/// - `card_layout`: whether to apply the `modal-cards` CSS class.
pub(super) fn create_modal_window(
    window: &gtk::ApplicationWindow,
    title: &str,
    width: i32,
    resizable: bool,
    card_layout: bool,
) -> gtk::Window {
    let dialog = gtk::Window::builder()
        .title(title)
        .transient_for(window)
        .modal(true)
        .default_width(width)
        .resizable(resizable)
        .destroy_with_parent(true)
        .build();
    dialog.add_css_class("editor");
    dialog.add_css_class("modal-window");
    // Enable card-style surface styling when requested by the caller.
    if card_layout {
        dialog.add_css_class("modal-cards");
    }
    // Choice: install an empty hidden titlebar so modals render custom header chrome.
    let empty_titlebar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    empty_titlebar.add_css_class("modal-hidden-titlebar");
    dialog.set_titlebar(Some(&empty_titlebar));

    let keys = gtk::EventControllerKey::new();
    let dlg = dialog.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        // Intercept Escape to dismiss the modal dialog.
        if key == gdk::Key::Escape {
            // Close the dialog only if its weak reference is still valid.
            if let Some(dialog) = dlg.upgrade() {
                dialog.close();
            }
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    dialog.add_controller(keys);
    dialog
}

/// Builds the icon button placed in modal headers to close a dialog.
/// - `dialog`: modal window closed when the button is clicked.
pub(super) fn modal_close_button(dialog: &gtk::Window) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("modal-close");
    // Choice: keep focus off the close button and use a compact 14 px icon aligned at the top.
    button.set_focus_on_click(false);
    button.set_valign(gtk::Align::Start);
    button.set_tooltip_text(Some(tr!(Close)));
    button.set_child(Some(&icon(Icon::Close, 14)));
    let dlg = dialog.downgrade();
    button.connect_clicked(move |_| {
        // Close the dialog only while it still exists.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    button
}

/// Builds a circular icon badge styled for accent or warning modal headers.
/// - `glyph`: icon rendered inside the badge container.
/// - `warning`: whether to apply warning colors instead of accent colors.
fn modal_badge(glyph: Icon, warning: bool) -> gtk::Box {
    let badge = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    badge.set_halign(gtk::Align::Center);
    badge.set_valign(gtk::Align::Start);
    badge.add_css_class("modal-badge");
    // Use warning styling for caution dialogs and accent styling otherwise.
    badge.add_css_class(if warning {
        "modal-badge-warning"
    } else {
        "modal-badge-accent"
    });
    // Choice: render a centered 19 px icon inside the badge box.
    let mark = icon(glyph, 19);
    mark.set_halign(gtk::Align::Center);
    mark.set_valign(gtk::Align::Center);
    mark.set_hexpand(true);
    mark.set_vexpand(true);
    badge.append(&mark);
    badge
}

/// Builds a modal action button with an optional CSS variant class.
/// - `text`: label displayed on the button.
/// - `variant`: optional CSS class added to style the button role.
pub(super) fn modal_button(text: &str, variant: Option<&str>) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.add_css_class("project-control");
    // Apply the requested role class when provided.
    if let Some(class) = variant {
        button.add_css_class(class);
    }
    // Choice: prevent focus-on-click so dialog keyboard navigation remains predictable.
    button.set_focus_on_click(false);
    button
}

/// Creates a horizontal footer container for modal dialog action buttons.
pub(super) fn modal_footer() -> gtk::Box {
    // Choice: space footer action buttons 8 px apart.
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.add_css_class("modal-footer");
    footer
}

/// Creates an expanding empty box that separates left and right modal footer actions.
fn modal_spacer() -> gtk::Box {
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    // Choice: expand horizontally to push trailing action buttons to the far edge.
    spacer.set_hexpand(true);
    spacer
}

/// Prompts to save or discard unsaved changes before running a continuation callback.
/// - `window`: parent application window hosting the confirmation dialog.
/// - `editor`: shared editor state checked for unsaved edits and saved on demand.
/// - `prompt`: context determining the question text and discard button label.
/// - `on_proceed`: callback run once the user discards changes or saves successfully.
fn confirm_unsaved_changes(
    window: &gtk::ApplicationWindow,
    editor: &Rc<Editor>,
    prompt: UnsavedPrompt,
    on_proceed: impl FnOnce() + 'static,
) {
    editor.cancel_drag();
    // Skip the confirmation dialog and continue immediately when there are no unsaved edits.
    if !editor.project.borrow().is_dirty() {
        on_proceed();
        return;
    }
    // Select prompt wording appropriate for closing the app versus switching projects.
    let (question, discard_label) = match prompt {
        // Use close-window wording when discarding edits on exit.
        UnsavedPrompt::Close => (tr!(UnsavedCloseQuestion), tr!(CloseWithoutSaving)),
        // Use project-switch wording when discarding edits to open or create another project.
        UnsavedPrompt::Switch => (tr!(UnsavedSwitchQuestion), tr!(ContinueWithoutSaving)),
    };
    // Choice: size the confirmation modal to 440 px wide with a fixed layout.
    let dialog = create_modal_window(window, tr!(UnsavedChangesTitle), 440, false, false);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    let body = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    body.add_css_class("modal-body");
    body.append(&modal_badge(Icon::Warning, true));

    let text_col = gtk::Box::new(gtk::Orientation::Vertical, 5);
    text_col.set_hexpand(true);
    let title_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = label(tr!(UnsavedChangesTitle), "modal-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title_row.append(&title);
    title_row.append(&modal_close_button(&dialog));
    text_col.append(&title_row);

    let message = wrapping_label(question, "secondary");
    // Choice: wrap body copy around 40 characters to keep the dialog readable.
    message.set_max_width_chars(40);
    message.set_xalign(0.0);
    text_col.append(&message);
    body.append(&text_col);

    // Choice: wrap the body in a `WindowHandle` so the borderless dialog can be dragged.
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&body));
    root.append(&handle);

    let footer = modal_footer();
    let discard_btn = modal_button(discard_label, Some("danger-action"));
    let cancel_btn = modal_button(tr!(Cancel), None);
    let save_btn = modal_button(tr!(SaveProject), Some("export-target"));
    save_btn.set_receives_default(true);
    footer.append(&discard_btn);
    footer.append(&modal_spacer());
    footer.append(&cancel_btn);
    footer.append(&save_btn);
    root.append(&footer);

    dialog.set_child(Some(&root));
    // Choice: make Save the default action so pressing Enter preserves user edits.
    dialog.set_default_widget(Some(&save_btn));

    // Choice: wrap the `FnOnce` callback in `Rc<Cell<Option<_>>>` so it fires at most once.
    let on_proceed = Rc::new(Cell::new(Some(on_proceed)));
    let dlg = dialog.downgrade();
    let proceed = Rc::clone(&on_proceed);
    discard_btn.connect_clicked(move |_| {
        // Close the dialog if it is still alive before running the discard callback.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
        // Take and execute the continuation once to discard unsaved edits.
        if let Some(action) = proceed.take() {
            action();
        }
    });
    let dlg = dialog.downgrade();
    cancel_btn.connect_clicked(move |_| {
        // Dismiss the dialog without running `on_proceed`.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    let dlg = dialog.downgrade();
    let editor = Rc::clone(editor);
    save_btn.connect_clicked(move |_| {
        // Close the dialog before attempting to save the project.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
        // Proceed with the pending action only if saving succeeds.
        if editor.save_now()
            && let Some(action) = on_proceed.take()
        {
            action();
        }
    });

    dialog.present();
    save_btn.grab_focus();
}

/// Registers project window actions, shortcuts, ribbon buttons, and close protection.
/// - `app`: GTK application receiving keyboard accelerator bindings.
/// - `window`: main window registering actions and intercepting close requests.
/// - `controls`: horizontal box receiving the new-project and projects-folder buttons.
/// - `editor`: shared editor state supplying actions, project switching, and saving.
/// - `save_as`: window action wired to open the Save As dialog.
fn connect_project_actions(
    app: &gtk::Application,
    window: &gtk::ApplicationWindow,
    controls: &gtk::Box,
    editor: &Rc<Editor>,
    save_as: &gio::SimpleAction,
) {
    let save = &editor.save_action;
    let undo = &editor.undo_action;
    let redo = &editor.redo_action;
    let edit = Rc::downgrade(editor);
    save.connect_activate(move |_, _| {
        // Save the project only if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.save_now();
        }
    });
    window.add_action(save);
    app.set_accels_for_action("win.save", &["<Primary>s"]);

    let edit = Rc::downgrade(editor);
    let owner = window.downgrade();
    save_as.connect_activate(move |_, _| {
        // Open Save As only while both editor and parent window remain valid.
        if let (Some(editor), Some(window)) = (edit.upgrade(), owner.upgrade()) {
            show_save_as_dialog(&window, &editor);
        }
    });
    window.add_action(save_as);
    app.set_accels_for_action("win.save-as", &["<Primary><Shift>s"]);

    let edit = Rc::downgrade(editor);
    undo.connect_activate(move |_, _| {
        // Trigger undo only if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.undo();
        }
    });
    window.add_action(undo);
    app.set_accels_for_action("win.undo", &["<Primary>z"]);

    let edit = Rc::downgrade(editor);
    redo.connect_activate(move |_, _| {
        // Trigger redo only if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.redo();
        }
    });
    window.add_action(redo);
    // Choice: bind both Ctrl/Cmd+Shift+Z and Ctrl/Cmd+Y to redo for familiar desktop shortcuts.
    app.set_accels_for_action("win.redo", &["<Primary><Shift>z", "<Primary>y"]);
    let new = ribbon_button(Icon::NewDocument, tr!(NewProject));
    let owner = window.downgrade();
    let edit = editor.clone();
    new.connect_clicked(move |_| {
        // Bail out if the parent window has already been destroyed.
        let Some(window) = owner.upgrade() else {
            return;
        };
        let edit_proceed = Rc::clone(&edit);
        confirm_unsaved_changes(&window, &edit, UnsavedPrompt::Switch, move || {
            // Report the outcome of switching to a fresh blank project.
            match edit_proceed.switch_project(None) {
                Ok(message) => edit_proceed.message(&message, false),
                Err(error) => edit_proceed.message(&error, true),
            }
        });
    });
    controls.append(&new);
    let projects = ribbon_button(Icon::Folder, tr!(ProjectsFolder));
    let edit = editor.clone();
    projects.connect_clicked(move |_| {
        let directory = project::directory();
        let result = std::fs::create_dir_all(&directory).and_then(|_| {
            let uri = gio::File::for_path(directory).uri();
            gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE)
                .map_err(std::io::Error::other)
        });
        // Surface an error banner if creating or opening the projects folder fails.
        if let Err(error) = result {
            edit.message(&tr!(ProjectFolderError, error = error), true);
        }
    });
    controls.append(&projects);

    let edit = editor.clone();
    // Choice: track confirmed discard state so re-closing the window bypasses the prompt once.
    let discard = Rc::new(Cell::new(false));
    window.connect_close_request(move |window| {
        edit.cancel_drag();
        // Allow closing immediately if the user already confirmed or no edits are unsaved.
        if discard.get() || !edit.project.borrow().is_dirty() {
            return glib::Propagation::Proceed;
        }
        let owner = window.downgrade();
        let discard = discard.clone();
        confirm_unsaved_changes(window, &edit, UnsavedPrompt::Close, move || {
            // Mark discard confirmed and re-issue close if the window still exists.
            if let Some(window) = owner.upgrade() {
                discard.set(true);
                window.close();
            }
        });
        glib::Propagation::Stop
    });
}

#[derive(Clone, Copy)]
enum FileCommand {
    Open,
    Background,
    ImageLayer,
    Export,
}

/// Wires a button to open a native file chooser and run the selected file command.
/// - `button`: button whose click opens the native file chooser.
/// - `window`: parent application window the chooser is transient for.
/// - `editor`: shared editor state executing the selected file command.
/// - `command`: file operation determining dialog copy, filters, and action.
fn connect_file_button(
    button: &gtk::Button,
    window: &gtk::ApplicationWindow,
    editor: &Rc<Editor>,
    command: FileCommand,
) {
    let owner = window.downgrade();
    let editor = Rc::downgrade(editor);
    button.connect_clicked(move |_| {
        // Ignore clicks if the parent window is no longer alive.
        let Some(window) = owner.upgrade() else {
            return;
        };
        // Pick dialog title, accept label, and chooser mode for the requested command.
        let (title, accept, action) = match command {
            // Open an existing theme YAML or project file.
            FileCommand::Open => (
                tr!(OpenThemeOrProject),
                tr!(Open),
                gtk::FileChooserAction::Open,
            ),
            // Pick an image file to replace the canvas background.
            FileCommand::Background => (
                tr!(ChooseBackground),
                tr!(UseImage),
                gtk::FileChooserAction::Open,
            ),
            // Pick an image or SVG file to insert as a layer.
            FileCommand::ImageLayer => (
                tr!(InsertImage),
                tr!(UseImage),
                gtk::FileChooserAction::Open,
            ),
            // Pick a destination directory for theme export.
            FileCommand::Export => (
                tr!(SelectExportFolder),
                tr!(Export),
                gtk::FileChooserAction::SelectFolder,
            ),
        };
        let chooser = gtk::FileChooserNative::builder()
            .title(title)
            .action(action)
            .transient_for(&window)
            .modal(true)
            .accept_label(accept)
            .cancel_label(tr!(Cancel))
            .build();
        let filter = gtk::FileFilter::new();
        // Attach file type filters matching the command's supported formats.
        match command {
            // Allow YAML theme files and the native project extension.
            FileCommand::Open => {
                filter.set_name(Some(tr!(ThemeProjectFilter)));
                for suffix in ["yaml", "yml", project::EXTENSION] {
                    filter.add_suffix(suffix);
                }
                chooser.add_filter(&filter);
            }
            // Restrict backgrounds to raster PNG and JPEG images.
            FileCommand::Background => {
                filter.set_name(Some(tr!(ImageFilter)));
                filter.add_mime_type("image/png");
                filter.add_mime_type("image/jpeg");
                chooser.add_filter(&filter);
            }
            // Allow SVG in addition to PNG and JPEG for image layers.
            FileCommand::ImageLayer => {
                filter.set_name(Some(tr!(ImageLayerFilter)));
                filter.add_mime_type("image/png");
                filter.add_mime_type("image/jpeg");
                filter.add_mime_type("image/svg+xml");
                chooser.add_filter(&filter);
            }
            // Leave folder selection unfiltered for exports.
            FileCommand::Export => {}
        }
        let editor = editor.clone();
        let owner = window.downgrade();
        glib::spawn_future_local(async move {
            // Do nothing when the user cancels or closes the file chooser.
            if chooser.run_future().await != gtk::ResponseType::Accept {
                return;
            }
            // Handle the chosen path only if the editor is still alive.
            if let Some(editor) = editor.upgrade() {
                // Reject non-local files that do not resolve to a filesystem path.
                let path = match chooser.file().and_then(|file| file.path()) {
                    Some(path) => path,
                    None => {
                        editor.message(tr!(ChooseLocalPath), true);
                        return;
                    }
                };
                // Dispatch the selected local path to the corresponding editor operation.
                match command {
                    // Guard opening a new file behind the unsaved-changes confirmation dialog.
                    FileCommand::Open => {
                        // Skip opening if the parent window disappeared while the chooser was open.
                        let Some(window) = owner.upgrade() else {
                            return;
                        };
                        let edit_proceed = Rc::clone(&editor);
                        confirm_unsaved_changes(&window, &editor, UnsavedPrompt::Switch, move || {
                            // Display status or error feedback from loading the file.
                            match edit_proceed.open_path(&path) {
                                Ok(message) => edit_proceed.message(&message, false),
                                Err(error) => edit_proceed.message(&error, true),
                            }
                        });
                    }
                    // Load the chosen image as the canvas background and report the result.
                    FileCommand::Background => match editor.load_background(&path) {
                        Ok(message) => editor.message(&message, false),
                        Err(error) => editor.message(&error, true),
                    },
                    // Insert the chosen image as a new layer and report the result.
                    FileCommand::ImageLayer => match editor.load_image_layer(&path, None) {
                        Ok(message) => editor.message(&message, false),
                        Err(error) => editor.message(&error, true),
                    },
                    // Export the project into the chosen folder and report the result.
                    FileCommand::Export => match editor.export_to(&path) {
                        Ok(message) => editor.message(&message, false),
                        Err(error) => editor.message(&error, true),
                    },
                }
            }
        });
    });
}

/// Builds the searchable dropdown listing all supported screen formats.
fn screen_menu() -> gtk::DropDown {
    let titles = ScreenFormat::all()
        .map(ScreenFormat::title)
        .collect::<Vec<_>>();
    let names = titles.iter().map(String::as_str).collect::<Vec<_>>();
    let menu = gtk::DropDown::from_strings(&names);
    // Choice: bind the `string` property expression so GTK enables live text search.
    menu.set_expression(Some(gtk::PropertyExpression::new(
        gtk::StringObject::static_type(),
        None::<gtk::Expression>,
        "string",
    )));
    menu.set_enable_search(true);
    menu.set_tooltip_text(Some(tr!(ScreenSize)));
    menu
}

/// Builds the dropdown for switching between portrait and landscape orientation.
fn orientation_menu() -> gtk::DropDown {
    // Choice: place Portrait before Landscape to match the default orientation order.
    let menu = gtk::DropDown::from_strings(&[tr!(Portrait), tr!(Landscape)]);
    menu.set_tooltip_text(Some(tr!(ScreenOrientation)));
    menu
}

/// Opens a modal dialog for renaming the current project.
/// - `window`: parent application window hosting the rename dialog.
/// - `editor`: shared editor state whose current project is renamed.
fn show_rename_project(window: &gtk::ApplicationWindow, editor: &Rc<Editor>) {
    // Choice: size the rename modal to 400 px wide with a non-resizable layout.
    let dialog = create_modal_window(window, tr!(RenameProjectTitle), 400, false, false);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("modal-body");

    let header_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header_row.append(&modal_badge(Icon::Edit, false));
    let title = label(tr!(RenameProjectTitle), "modal-title");
    title.set_xalign(0.0);
    title.set_valign(gtk::Align::Center);
    title.set_hexpand(true);
    header_row.append(&title);
    header_row.append(&modal_close_button(&dialog));
    // Choice: make the header row a `WindowHandle` so the borderless modal can be dragged.
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&header_row));
    body.append(&handle);

    let current_name = editor.project.borrow().name().unwrap_or_default();
    // Choice: cap project names at 100 characters and submit on Enter.
    let entry = gtk::Entry::builder()
        .text(&current_name)
        .activates_default(true)
        .max_length(100)
        .build();
    let field_col = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let caption = label(tr!(ProjectNameLabel), "secondary");
    caption.set_xalign(0.0);
    caption.set_mnemonic_widget(Some(&entry));
    let status = wrapping_label("", "status-error");
    status.set_visible(false);
    field_col.append(&caption);
    field_col.append(&entry);
    field_col.append(&status);
    body.append(&field_col);
    root.append(&body);

    let footer = modal_footer();
    let cancel_btn = modal_button(tr!(Cancel), None);
    let rename_btn = modal_button(tr!(RenameProject), Some("export-target"));
    rename_btn.set_receives_default(true);
    footer.append(&modal_spacer());
    footer.append(&cancel_btn);
    footer.append(&rename_btn);
    root.append(&footer);

    dialog.set_child(Some(&root));
    dialog.set_default_widget(Some(&rename_btn));

    let dlg = dialog.downgrade();
    cancel_btn.connect_clicked(move |_| {
        // Close the dialog without renaming when canceled.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    let dlg = dialog.downgrade();
    let edit = Rc::clone(editor);
    let input = entry.clone();
    rename_btn.connect_clicked(move |_| {
        // Apply the new name and close on success, or show inline validation error.
        match edit.rename_project(&input.text()) {
            Ok(name) => {
                edit.message(&tr!(ProjectRenamed, name = name), false);
                // Close the dialog only if its weak reference is still valid.
                if let Some(dialog) = dlg.upgrade() {
                    dialog.close();
                }
            }
            Err(error) => {
                status.set_label(&error);
                status.set_visible(true);
            }
        }
    });

    dialog.present();
    entry.grab_focus();
    // Choice: pre-select all existing text so typing immediately replaces the old name.
    entry.select_region(0, -1);
}

/// Opens the modal settings dialog for editing and saving editor preferences.
/// - `window`: parent application window used for modal transience.
/// - `editor`: editor state providing current preferences and persistence.
fn show_settings(window: &gtk::ApplicationWindow, editor: &Rc<Editor>) {
    let defaults = editor.preferences.borrow().clone();
    // Choice: use a fixed 480px modal width so settings rows and the preview stay compact.
    let dialog = create_modal_window(window, tr!(Settings), 480, false, true);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.add_css_class("modal-header");
    header.append(&modal_badge(Icon::Settings, false));
    let title = label(tr!(Settings), "modal-title");
    title.set_xalign(0.0);
    title.set_valign(gtk::Align::Center);
    title.set_hexpand(true);
    header.append(&title);
    header.append(&modal_close_button(&dialog));
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&header));
    root.append(&handle);

    let language = gtk::DropDown::from_strings(&LanguageChoice::ALL.map(LanguageChoice::label));
    language.set_selected(defaults.language as u32);
    let palette = gtk::DropDown::from_strings(&Palette::ALL.map(Palette::label));
    palette.set_selected(defaults.palette as u32);
    let screen = screen_menu();
    screen.set_selected(defaults.profile.screen().index());
    let orientation = orientation_menu();
    orientation.set_selected(u32::from(defaults.profile.is_landscape()));
    let font_labels: Vec<&str> = theme::FONTS.iter().map(|font| font.label).collect();
    let font = gtk::DropDown::from_strings(&font_labels);
    font.set_enable_search(true);
    font.set_factory(Some(&font_item_factory(true)));
    font.set_list_factory(Some(&font_item_factory(false)));
    // Choice: fall back to the first font when the saved font path is unavailable.
    font.set_selected(
        theme::FONTS
            .iter()
            .position(|choice| choice.path == defaults.font)
            .unwrap_or(0) as u32,
    );
    // Choice: clamp font size to 1..=128 px to match the spin button bounds.
    let font_size = gtk::SpinButton::with_range(1.0, 128.0, 1.0);
    font_size.set_width_chars(3);
    font_size.set_value(f64::from(defaults.font_size.clamp(1, 128)));
    font_size.set_halign(gtk::Align::Start);
    let [red, green, blue] = defaults.color.map(|channel| f32::from(channel) / 255.0);
    let color = gtk::ColorButton::builder()
        .title(tr!(BlockColor))
        .use_alpha(false)
        .rgba(&gdk::RGBA::new(red, green, blue, 1.0))
        .build();
    color.set_halign(gtk::Align::Start);

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(18)
        .margin_bottom(12)
        .margin_start(20)
        .margin_end(20)
        .build();

    let rows = gtk::Grid::builder()
        .column_spacing(20)
        .row_spacing(10)
        .build();
    let general_controls: [(&str, &gtk::Widget); 4] = [
        (tr!(Language), language.upcast_ref()),
        (tr!(ColorTheme), palette.upcast_ref()),
        (tr!(DefaultScreen), screen.upcast_ref()),
        (tr!(DefaultOrientation), orientation.upcast_ref()),
    ];
    for (row, (title, control)) in general_controls.into_iter().enumerate() {
        let caption = label(title, "section-title");
        caption.set_mnemonic_widget(Some(control));
        control.set_hexpand(true);
        rows.attach(&caption, 0, row as i32, 1, 1);
        rows.attach(control, 1, row as i32, 1, 1);
    }
    content.append(&rows);

    let font_card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    font_card.add_css_class("settings-card");
    font_card.append(&section_heading(Icon::Text, tr!(DefaultFont)));

    let font_grid = gtk::Grid::builder()
        .column_spacing(16)
        .row_spacing(8)
        .build();
    let font_controls: [(&str, &gtk::Widget, bool); 3] = [
        (tr!(BlockFont), font.upcast_ref(), true),
        (tr!(BlockFontSize), font_size.upcast_ref(), false),
        (tr!(BlockColor), color.upcast_ref(), false),
    ];
    for (row, (title, control, hexpand)) in font_controls.into_iter().enumerate() {
        let caption = label(title, "secondary");
        caption.set_mnemonic_widget(Some(control));
        control.set_hexpand(hexpand);
        font_grid.attach(&caption, 0, row as i32, 1, 1);
        font_grid.attach(control, 1, row as i32, 1, 1);
    }
    font_card.append(&font_grid);

    let preview_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
    preview_box.append(&label(tr!(FontPreviewLabel), "secondary"));
    // Choice: give the font sample preview a fixed 72px height for consistent layout.
    let preview = gtk::DrawingArea::builder()
        .content_height(72)
        .hexpand(true)
        .build();
    preview.add_css_class("font-sample-preview");
    {
        let font_ref = font.downgrade();
        let size_ref = font_size.downgrade();
        let color_ref = color.downgrade();
        let default_font = defaults.font;
        let default_size = defaults.font_size;
        let default_color = defaults.color;
        preview.set_draw_func(move |_, context, width, height| {
            let selected_font = font_ref
                .upgrade()
                .and_then(|picker| theme::FONTS.get(picker.selected() as usize))
                .map_or(default_font, |choice| choice.path);
            let size = size_ref
                .upgrade()
                .map_or(default_size, |spin| spin.value_as_int().clamp(1, 128));
            let rgb = color_ref.upgrade().map_or(default_color, |button| {
                let rgba = button.rgba();
                [rgba.red(), rgba.green(), rgba.blue()]
                    .map(|channel| (channel * 255.0).round() as u8)
            });
            // Log preview rendering failures instead of aborting dialog setup.
            if let Err(error) = draw_font_sample(
                context,
                width,
                height,
                tr!(FontPreviewSample),
                Some(selected_font),
                size,
                rgb,
            ) {
                eprintln!("{}", tr!(PreviewError, error = error));
            }
        });
    }
    let preview_ref = preview.downgrade();
    font.connect_selected_notify(move |_| {
        // Redraw the preview if the widget is still alive.
        if let Some(preview) = preview_ref.upgrade() {
            preview.queue_draw();
        }
    });
    let preview_ref = preview.downgrade();
    font_size.connect_value_changed(move |_| {
        // Redraw the preview if the widget is still alive.
        if let Some(preview) = preview_ref.upgrade() {
            preview.queue_draw();
        }
    });
    let preview_ref = preview.downgrade();
    color.connect_color_set(move |_| {
        // Redraw the preview if the widget is still alive.
        if let Some(preview) = preview_ref.upgrade() {
            preview.queue_draw();
        }
    });
    let preview_ref = preview.downgrade();
    color.connect_rgba_notify(move |_| {
        // Redraw the preview if the widget is still alive.
        if let Some(preview) = preview_ref.upgrade() {
            preview.queue_draw();
        }
    });
    preview_box.append(&preview);
    font_card.append(&preview_box);
    content.append(&font_card);

    let note = wrapping_label(tr!(SettingsHelp), "secondary");
    content.append(&note);

    let python_path: Rc<RefCell<Option<PathBuf>>> =
        Rc::new(RefCell::new(defaults.turing_python_path.clone()));
    let py_card = gtk::Box::new(gtk::Orientation::Vertical, 4);
    py_card.append(&label(tr!(TuringPythonPath), "secondary"));
    let py_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let py_entry = gtk::Entry::builder()
        .hexpand(true)
        .editable(false)
        .text(
            defaults
                .turing_python_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        )
        .build();
    let py_browse = gtk::Button::with_label(tr!(ChooseFolder));
    py_browse.add_css_class("project-control");
    let py_clear = gtk::Button::with_label(tr!(Clear));
    py_clear.add_css_class("project-control");
    {
        let dlg_ref = dialog.downgrade();
        let py_path = Rc::clone(&python_path);
        let py_entry = py_entry.clone();
        py_browse.connect_clicked(move |_| {
            // Stop if the settings dialog has already been closed.
            let Some(dlg) = dlg_ref.upgrade() else {
                return;
            };
            let chooser = gtk::FileChooserNative::builder()
                .title(tr!(TuringPythonPath))
                .action(gtk::FileChooserAction::SelectFolder)
                .transient_for(&dlg)
                .modal(true)
                .accept_label(tr!(ChooseFolder))
                .cancel_label(tr!(Cancel))
                .build();
            let py_path = Rc::clone(&py_path);
            let py_entry = py_entry.clone();
            glib::spawn_future_local(async move {
                // Update the entry and stored path only when the user accepts a folder.
                if chooser.run_future().await == gtk::ResponseType::Accept
                    && let Some(path) = chooser.file().and_then(|f| f.path())
                {
                    py_entry.set_text(&path.to_string_lossy());
                    *py_path.borrow_mut() = Some(path);
                }
            });
        });
    }
    {
        let py_path = Rc::clone(&python_path);
        let py_entry = py_entry.clone();
        py_clear.connect_clicked(move |_| {
            py_entry.set_text("");
            *py_path.borrow_mut() = None;
        });
    }
    py_row.append(&py_entry);
    py_row.append(&py_browse);
    py_row.append(&py_clear);
    py_card.append(&py_row);
    content.append(&py_card);

    let status = wrapping_label("", "status-error");
    status.set_visible(false);
    content.append(&status);
    root.append(&content);

    let footer = modal_footer();
    let cancel_btn = modal_button(tr!(Cancel), None);
    let save_btn = modal_button(tr!(SaveSettings), Some("export-target"));
    save_btn.set_receives_default(true);
    footer.append(&modal_spacer());
    footer.append(&cancel_btn);
    footer.append(&save_btn);
    root.append(&footer);

    dialog.set_child(Some(&root));
    dialog.set_default_widget(Some(&save_btn));

    let dlg = dialog.downgrade();
    cancel_btn.connect_clicked(move |_| {
        // Close the dialog if it is still alive.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    let dlg = dialog.downgrade();
    let editor = editor.clone();
    save_btn.connect_clicked(move |_| {
        let rgba = color.rgba();
        let chosen_color = [rgba.red(), rgba.green(), rgba.blue()]
            .map(|channel| (channel * 255.0).round() as u8);
        // Choice: fall back to previous preference values if a dropdown selection is out of range.
        let preferences = Preferences {
            language: LanguageChoice::ALL
                .get(language.selected() as usize)
                .copied()
                .unwrap_or(defaults.language),
            palette: Palette::ALL
                .get(palette.selected() as usize)
                .copied()
                .unwrap_or(defaults.palette),
            profile: Profile::new(
                ScreenFormat::all()
                    .nth(screen.selected() as usize)
                    .unwrap_or(defaults.profile.screen()),
                orientation.selected() == 1,
            ),
            font: theme::FONTS
                .get(font.selected() as usize)
                .map_or(defaults.font, |choice| choice.path),
            font_size: font_size.value_as_int().clamp(1, 128),
            color: chosen_color,
            grid: editor.preferences.borrow().grid,
            turing_python_path: python_path.borrow().clone(),
            recent_projects: editor.preferences.borrow().recent_projects.clone(),
        };
        // Show the save error inline and keep the dialog open for retry.
        if let Err(error) = editor.save_preferences(preferences) {
            status.set_label(&tr!(SettingsSaveError, error = error));
            status.set_visible(true);
            return;
        }
        // Close the dialog after preferences are saved.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    dialog.present();
}

/// Builds the color-theme picker menu button backed by `editor` preferences.
/// - `editor`: editor state providing the active palette and save handler.
fn color_menu(editor: &Rc<Editor>) -> gtk::MenuButton {
    let menu = graphic_menu(Icon::Palette, tr!(Colors));
    menu.set_tooltip_text(Some(tr!(ColorTheme)));
    let popup = gtk::Popover::new();
    let choices = gtk::Box::new(gtk::Orientation::Vertical, 3);
    choices.add_css_class("color-menu");
    let mut group = None::<gtk::CheckButton>;
    let mut options = Vec::new();
    for color in Palette::ALL {
        let option = gtk::CheckButton::with_label(color.label());
        option.set_group(group.as_ref());
        option.set_active(color == editor.preferences.borrow().palette);
        option.set_hexpand(true);
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        content.add_css_class("color-option");
        let sample = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        sample.add_css_class("color-dot");
        sample.add_css_class(color.key());
        sample.set_valign(gtk::Align::Center);
        content.append(&option);
        content.append(&sample);
        choices.append(&content);
        let edit = Rc::downgrade(editor);
        let popover = popup.downgrade();
        option.connect_toggled(move |option| {
            // Ignore toggle-off events so only the newly selected palette triggers a save.
            if !option.is_active() {
                return;
            }
            // Apply the change only while the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                let mut preferences = editor.preferences.borrow().clone();
                // Skip saving when the selected palette is already active.
                if preferences.palette == color {
                    return;
                }
                preferences.palette = color;
                match editor.save_preferences(preferences) {
                    // Dismiss the popover after the new palette is persisted.
                    Ok(()) => {
                        // Close the popover if it is still alive.
                        if let Some(popup) = popover.upgrade() {
                            popup.popdown();
                        }
                    }
                    // Surface persistence failures in the editor status message.
                    Err(error) => editor.message(&tr!(SettingsSaveError, error = error), true),
                }
            }
        });
        options.push(option.clone());
        // Use the first radio button as the group anchor for all palette options.
        if group.is_none() {
            group = Some(option);
        }
    }
    let edit = Rc::downgrade(editor);
    popup.connect_show(move |_| {
        // Resync radio selection with the current saved palette each time the popover opens.
        if let Some(editor) = edit.upgrade() {
            for (option, palette) in options.iter().zip(Palette::ALL) {
                // Activate the option matching the stored palette.
                if palette == editor.preferences.borrow().palette {
                    option.set_active(true);
                }
            }
        }
    });
    popup.set_child(Some(&choices));
    menu.set_popover(Some(&popup));
    menu
}

/// Builds the right-hand inspector panel containing layers, block properties, and geometry fields.
/// - `editor`: editor state supplying layer and block widgets plus mutation handlers.
/// - `geometry`: entry widgets for the four geometry fields in `GEOMETRY_FIELDS` order.
/// - `aspect_lock`: toggle button controlling proportional resizing in the geometry grid.
fn build_inspector(
    editor: &Rc<Editor>,
    geometry: &[gtk::Entry; 4],
    aspect_lock: &gtk::ToggleButton,
) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 9);
    // Choice: fix a 240px minimum inspector width so layer rows and geometry inputs fit cleanly.
    panel.set_width_request(240);
    panel.set_hexpand(false);
    panel.add_css_class("inspector");
    let layer_panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    layer_panel.append(&section_heading(Icon::Layers, tr!(Layers)));
    // Choice: keep at least 60px visible for the layer list before scrolling.
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(60)
        .vexpand(true)
        .overlay_scrolling(false)
        .child(editor.layers.widget())
        .build();
    layer_panel.append(&scroll);
    let trash = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    trash.add_css_class("trash-target");
    trash.append(&icon(Icon::Trash, 15));
    trash.append(&label(tr!(DropToDelete), "trash-label"));
    let target = gtk::DropTarget::new(Tile::static_type(), gdk::DragAction::MOVE);
    let edit = editor.clone();
    target.connect_drop(move |_, value, _, _| {
        // Reject drops that do not carry a layer tile.
        let Ok(Tile::Layer(layer)) = value.get::<Tile>() else {
            return false;
        };
        let elements = match layer {
            // Delete the dropped element directly.
            Layer::Item(element) => vec![element],
            // Expand a dropped group into all of its member elements.
            Layer::Group(group) => edit.project.borrow().theme.group_elements(group),
        };
        // Ignore empty drops such as a group with no elements.
        if elements.is_empty() {
            return false;
        }
        edit.remove_elements(&elements);
        true
    });
    trash.add_controller(target);
    layer_panel.append(&trash);

    let properties = gtk::Box::new(gtk::Orientation::Vertical, 9);
    properties.append(&editor.blocks.panel);

    properties.append(&section_heading(Icon::Geometry, tr!(Geometry)));
    let bounds = gtk::Grid::builder()
        .column_spacing(5)
        .row_spacing(3)
        .build();
    for (index, ((field, key, name), input)) in
        GEOMETRY_FIELDS.into_iter().zip(geometry).enumerate()
    {
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 1);
        cell.add_css_class("geometry-cell");
        cell.set_hexpand(true);
        let name = i18n::text(name);
        let caption = label(key.unwrap_or(name), "geometry-key");
        caption.set_mnemonic_widget(Some(input));
        cell.append(&caption);
        input.set_tooltip_text(Some(&tr!(Pixels, name = name)));
        connect_geometry_input(input, editor, field);
        cell.append(input);
        // Choice: place fields in columns 0 and 2 to reserve column 1 for the aspect-lock button.
        bounds.attach(&cell, ((index % 2) * 2) as i32, (index / 2) as i32, 1, 1);
    }
    let edit = Rc::downgrade(editor);
    aspect_lock.connect_toggled(move |button| {
        // Redraw the padlock icon so it reflects the toggled state.
        if let Some(glyph) = button.child() {
            glyph.queue_draw();
        }
        // Propagate the new lock state if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.set_aspect_lock(button.is_active());
        }
    });
    bounds.attach(aspect_lock, 1, 1, 1, 1);
    properties.append(&bounds);
    // Choice: reserve at least 150px for properties and geometry controls.
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(150)
        .overlay_scrolling(false)
        .child(&properties)
        .build();
    // Choice: default the vertical split to 245px so layers and properties share the panel comfortably.
    let split = gtk::Paned::builder()
        .orientation(gtk::Orientation::Vertical)
        .wide_handle(true)
        .position(245)
        .resize_start_child(true)
        .resize_end_child(false)
        .shrink_start_child(false)
        .shrink_end_child(false)
        .vexpand(true)
        .start_child(&layer_panel)
        .end_child(&scroll)
        .build();
    split.add_css_class("layer-split");
    panel.append(&split);
    panel
}

/// Creates the aspect-ratio lock toggle button with a custom-drawn padlock icon.
fn aspect_lock_button() -> gtk::ToggleButton {
    let button = gtk::ToggleButton::builder()
        .valign(gtk::Align::End)
        .margin_bottom(2)
        .build();
    button.add_css_class("aspect-lock");
    let icon = gtk::DrawingArea::builder()
        .content_width(16)
        .content_height(16)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    button.set_child(Some(&icon));
    let toggle = button.downgrade();
    icon.set_draw_func(move |area, context, width, height| {
        let tint = area.style_context().color();
        // Choice: draw the padlock in an 18x18 logical coordinate box and scale to the widget size.
        context.scale(f64::from(width) / 18.0, f64::from(height) / 18.0);
        context.set_source_rgba(
            tint.red().into(),
            tint.green().into(),
            tint.blue().into(),
            tint.alpha().into(),
        );
        context.set_line_width(1.45);
        context.set_line_cap(cairo::LineCap::Round);
        context.set_line_join(cairo::LineJoin::Round);
        context.rectangle(4.0, 8.5, 10.0, 7.0);
        context.move_to(6.0, 8.5);
        context.arc(9.0, 5.5, 3.0, std::f64::consts::PI, 0.0);
        // Close the shackle on the right side only when the aspect lock is active.
        if toggle.upgrade().is_some_and(|button| button.is_active()) {
            context.line_to(12.0, 8.5);
        }
        context.move_to(9.0, 11.5);
        context.line_to(9.0, 12.5);
        // Log Cairo stroke failures without crashing the UI.
        if let Err(error) = context.stroke() {
            eprintln!("{}", tr!(IconError, error = error));
        }
    });
    button
}

/// Connects activation, focus-loss, and Escape key handling for a geometry entry field.
/// - `input`: text entry representing a single geometry field.
/// - `editor`: editor state that commits or reverts geometry edits.
/// - `field`: geometry field edited by `input`.
fn connect_geometry_input(input: &gtk::Entry, editor: &Rc<Editor>, field: GeometryField) {
    let edit = Rc::downgrade(editor);
    input.connect_activate(move |entry| {
        // Commit the edited value if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.commit_geometry(entry, field);
        }
    });
    let focus = gtk::EventControllerFocus::new();
    let edit = Rc::downgrade(editor);
    let entry = input.downgrade();
    focus.connect_leave(move |_| {
        // Commit pending edits on blur when both editor and entry are still alive.
        if let (Some(editor), Some(entry)) = (edit.upgrade(), entry.upgrade()) {
            editor.commit_geometry(&entry, field);
        }
    });
    input.add_controller(focus);

    let keys = gtk::EventControllerKey::new();
    let edit = Rc::downgrade(editor);
    keys.connect_key_pressed(move |_, key, _, _| {
        // Revert the entry to the current selection and clear status messages on Escape.
        if key == gdk::Key::Escape
            && let Some(editor) = edit.upgrade()
        {
            editor.update_selection();
            editor.message("", false);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    input.add_controller(keys);
}

/// Registers object alignment, sizing, distribution, and grouping actions on `window`.
/// - `editor`: editor state owning the actions and command handler.
/// - `window`: application window on which the actions are registered.
fn connect_object_actions(editor: &Rc<Editor>, window: &gtk::ApplicationWindow) {
    for (action, commands) in [
        (&editor.align_action, ALIGN_COMMANDS),
        (&editor.size_action, SIZE_COMMANDS),
        (&editor.distribute_action, DISTRIBUTE_COMMANDS),
    ] {
        let editor = Rc::downgrade(editor);
        action.connect_activate(move |_, parameter| {
            // Dispatch the command only when the editor exists and the action index is valid.
            if let Some(editor) = editor.upgrade()
                && let Some(index) = parameter.and_then(glib::Variant::get::<u32>)
                && let Some(&(_, command)) = commands.get(index as usize)
            {
                editor.apply_object_command(command);
            }
        });
        window.add_action(action);
    }

    for (action, command) in [
        (&editor.group_action, ObjectCommand::Group),
        (&editor.ungroup_action, ObjectCommand::Ungroup),
    ] {
        let editor = Rc::downgrade(editor);
        action.connect_activate(move |_, _| {
            // Dispatch the grouping command if the editor is still alive.
            if let Some(editor) = editor.upgrade() {
                editor.apply_object_command(command);
            }
        });
        window.add_action(action);
    }
}

/// Builds the four arrange-command button grids for alignment, sizing, distribution, and grouping.
/// - `editor`: editor state owning the corresponding window actions.
/// - `[align, size, distribute, group]`: column counts for the alignment, sizing, distribution, and grouping grids.
fn arrange_controls(editor: &Editor, [align, size, distribute, group]: [i32; 4]) -> [gtk::Grid; 4] {
    // Choice: bind each button to its matching `win.` action with its command index as target.
    let [alignment, sizes, distribution] = [
        (&editor.align_action, ALIGN_COMMANDS, align),
        (&editor.size_action, SIZE_COMMANDS, size),
        (&editor.distribute_action, DISTRIBUTE_COMMANDS, distribute),
    ]
    .map(|(action, commands, columns)| {
        let action_name = format!("win.{}", action.name());
        let buttons = commands
            .iter()
            .enumerate()
            .map(|(index, &(label, command))| {
                let button = ribbon::arrange_button(i18n::text(label), command);
                button.set_action_target_value(Some(&(index as u32).to_variant()));
                button.set_action_name(Some(&action_name));
                button
            });
        arrange_grid(buttons, columns)
    });

    // Choice: group and ungroup are stateless actions without index parameters.
    let grouping = arrange_grid(
        [
            (
                tr!(GroupObjects),
                ObjectCommand::Group,
                &editor.group_action,
            ),
            (tr!(Ungroup), ObjectCommand::Ungroup, &editor.ungroup_action),
        ]
        .into_iter()
        .map(|(label, command, action)| {
            let button = ribbon::arrange_button(label, command);
            button.set_action_name(Some(&format!("win.{}", action.name())));
            button
        }),
        group,
    );
    [alignment, sizes, distribution, grouping]
}

/// Arranges `buttons` into a grid with `columns` buttons per row.
/// - `buttons`: button widgets to attach in reading order.
/// - `columns`: number of columns per row.
fn arrange_grid(buttons: impl IntoIterator<Item = gtk::Button>, columns: i32) -> gtk::Grid {
    // Choice: use uniform 4px spacing for compact arrange button groups.
    let grid = gtk::Grid::builder()
        .row_spacing(4)
        .column_spacing(4)
        .valign(gtk::Align::Center)
        .css_classes(["arrange-buttons"])
        .build();
    for (index, button) in buttons.into_iter().enumerate() {
        let index = index as i32;
        grid.attach(&button, index % columns, index / columns, 1, 1);
    }
    grid
}

/// Builds the main canvas workspace, preview renderer, and drag-and-drop handlers.
/// - `workspace`: container box receiving the heading and canvas overlay.
/// - `editor`: shared editor state used by canvas callbacks.
/// - `window`: owning application window used for dialogs and focus checks.
/// - `area`: drawing area rendering the simulated device screen.
/// - `empty`: placeholder overlay shown when the workspace is empty.
/// - `status`: status label updated with drop outcomes and errors.
fn build_workspace(
    workspace: &gtk::Box,
    editor: &Rc<Editor>,
    window: &gtk::ApplicationWindow,
    area: &gtk::DrawingArea,
    empty: &gtk::Box,
    status: &gtk::Label,
) -> (gtk::DropTarget, gtk::DropTargetAsync) {
    workspace.set_hexpand(true);
    workspace.add_css_class("workspace");

    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let captions = gtk::Box::new(gtk::Orientation::Vertical, 1);
    captions.set_hexpand(true);
    captions.set_valign(gtk::Align::Center);
    captions.append(&label(tr!(Canvas), "section-title"));
    captions.append(&label(tr!(SimulatedPreview), "secondary"));
    heading.append(&captions);
    workspace.append(&heading);

    let preview = editor.clone();
    area.set_draw_func(move |_, context, width, height| {
        let project = preview.project.borrow();
        let theme = &project.theme;
        let viewport = preview
            .zoom
            .get()
            .viewport(Size::new(width, height), theme.profile.size());
        let selection = preview.selection.borrow();
        let affected = preview.checks.affected.borrow();
        let grid_prefs = preview.preferences.borrow().grid;
        let mode = match preview.preview.get() {
            // Render the active simulation scenario when preview mode is on.
            Some(scenario) => CanvasMode::Preview(scenario),
            // Render interactive editing overlays when editing the theme.
            None => CanvasMode::Editing {
                selected: &selection,
                guides: preview.guides.get(),
                issues: &affected,
                outlines: preview.show_outlines.get(),
                grid_step: grid_prefs.visible.then_some(grid_prefs.step),
                marquee: preview.marquee.get(),
            },
        };
        let live_snap = preview.live_snapshot.borrow();
        // Report rendering failures to stderr without aborting the GTK draw pass.
        if let Err(error) = draw_editor_with_live(context, theme, viewport, mode, live_snap.as_ref()) {
            eprintln!("{}", tr!(PreviewError, error = error));
        }
    });
    let edit = editor.clone();
    area.connect_resize(move |_, _, _| edit.update_zoom_level());
    connect_movement(area, editor);
    connect_canvas_keys(area, editor);

    let canvas = gtk::Overlay::builder().child(area).build();
    connect_canvas_view(&canvas, window, editor);
    canvas.add_css_class("canvas");
    empty.set_can_target(true);
    empty.set_halign(gtk::Align::Center);
    empty.set_valign(gtk::Align::Center);
    empty.add_css_class("empty");
    // Choice: use a 28px icon in the empty-canvas placeholder.
    let image = icon(Icon::Image, 28);
    empty.append(&image);
    empty.append(&label(tr!(DropImageOrItem), "empty-text"));
    let empty_templates = graphic_button(Icon::Template, tr!(Templates), true);
    empty_templates.connect_clicked({
        let owner = window.downgrade();
        let edit = Rc::clone(editor);
        move |_| {
            // Open templates only while the owning window is still alive.
            if let Some(window) = owner.upgrade() {
                show_templates_dialog(&window, &edit);
            }
        }
    });
    empty.append(&empty_templates);
    canvas.add_overlay(empty);

    let target = gtk::DropTarget::new(Tile::static_type(), gdk::DragAction::COPY);
    let edit = editor.clone();
    target.connect_drop(move |target, value, x, y| {
        // Reject drops missing a target widget or a valid `Tile` payload.
        let (Some(widget), Ok(tile)) = (target.widget(), value.get::<Tile>()) else {
            return false;
        };
        let viewport = edit.viewport(&widget);
        let point = viewport.pointer(x, y);
        edit.insert_tile(tile, point, viewport.contains(point))
    });
    canvas.add_controller(target.clone());
    let edit = editor.clone();
    let owner = window.downgrade();
    let canvas_ref = canvas.downgrade();
    let file_target = add_file_drop(&canvas, status, move |path, x, y| {
        // Block file drops while preview mode is active.
        if edit.preview.get().is_some() {
            return Err(tr!(ExitPreviewToEdit).into());
        }
        // Abort if the canvas overlay has already been destroyed.
        let canvas = canvas_ref.upgrade().ok_or(tr!(CanvasClosed))?;
        // Open dropped project or theme files instead of importing them as assets.
        if project::is_project(&path) || theme_import::is_theme(&path) {
            // Prompt before discarding unsaved edits when switching files.
            if edit.project.borrow().is_dirty() {
                // Abort if the owning window is no longer available for the dialog.
                let Some(window) = owner.upgrade() else {
                    return Err(tr!(CanvasClosed).into());
                };
                let edit_proceed = Rc::clone(&edit);
                confirm_unsaved_changes(&window, &edit, UnsavedPrompt::Switch, move || {
                    match edit_proceed.open_path(&path) {
                        // Display the open confirmation message on success.
                        Ok(message) => edit_proceed.message(&message, false),
                        // Display the load failure message as an error.
                        Err(error) => edit_proceed.message(&error, true),
                    }
                });
                return Ok(String::new());
            }
            return edit.open_path(&path);
        }
        let viewport = edit.viewport(&canvas);
        let point = viewport.pointer(x, y);
        // Reject asset drops outside the simulated screen bounds.
        if !viewport.contains(point) {
            return Err(tr!(DropFileInside).into());
        }
        // Treat non-`.txt` files as image assets rather than label files.
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
        {
            // Choice: fill the background slot first, then import later images as layers.
            if edit.project.borrow().theme.background.is_some() {
                return edit.load_image_layer(&path, Some(point));
            }
            return edit.load_background(&path);
        }
        edit.cancel_drag();
        let prefs = edit.preferences.borrow().clone();
        let selection = edit.project.borrow_mut().edit(|theme| {
            let count = theme.items.len();
            let element = theme.drop_label(&path, point)?;
            // Apply default typography only when the drop created a new label item.
            if theme.items.len() > count {
                theme.apply_defaults(element, prefs.font, prefs.font_size, prefs.color);
            }
            Ok::<_, String>(element)
        })?;
        edit.select(Some(selection));
        edit.refresh();
        edit.update_save_state();
        Ok(tr!(LabelLoaded).into())
    });
    canvas.set_vexpand(true);
    workspace.append(&canvas);
    (target, file_target)
}

#[derive(Clone, Copy)]
enum CanvasHit {
    Move(Element, Rect),
    ResizeElement(Element, Rect),
    ResizeGroup(Rect),
}

impl CanvasHit {
    /// Returns the CSS cursor name for this hit target.
    /// - `active`: whether a drag gesture is currently active.
    fn cursor(self, active: bool) -> &'static str {
        match self {
            // Show a closed hand while actively dragging an element.
            Self::Move(..) if active => "grabbing",
            // Show an open hand when hovering a movable element.
            Self::Move(..) => "grab",
            // Show the diagonal resize cursor for element and group handles.
            Self::ResizeElement(..) | Self::ResizeGroup(_) => "se-resize",
        }
    }
}

struct Drag {
    scale: f64,
    kind: DragKind,
}

enum DragKind {
    MoveResize {
        hit: CanvasHit,
        group: Vec<(Element, Rect)>,
        aspect_locked: bool,
        before: Box<Theme>,
    },
    Marquee {
        origin: Point,
        base_selection: Vec<Element>,
        additive: bool,
    },
}

/// Connects scroll-to-zoom and spacebar pan controls to the canvas view.
/// - `canvas`: overlay widget wrapping the canvas drawing area.
/// - `window`: application window supplying focus and active-state events.
/// - `editor`: shared editor state updated during zooming and panning.
fn connect_canvas_view(
    canvas: &gtk::Overlay,
    window: &gtk::ApplicationWindow,
    editor: &Rc<Editor>,
) {
    // Discrete wheel events can omit the surface coordinates.
    let pointer = Rc::new(Cell::new(None));
    let motion = gtk::EventControllerMotion::new();
    let position = pointer.clone();
    motion.connect_enter(move |_, x, y| position.set(Some((x, y))));
    let position = pointer.clone();
    motion.connect_motion(move |_, x, y| position.set(Some((x, y))));
    let position = pointer.clone();
    motion.connect_leave(move |_| position.set(None));
    canvas.add_controller(motion.clone());

    let scroll = gtk::EventControllerScroll::new(
        gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
    );
    // Choice: capture scroll events before child widgets consume them.
    scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
    let edit = editor.clone();
    scroll.connect_scroll(move |controller, _, dy| {
        // Ignore zero-delta scrolls and unmodified wheel scrolling.
        if dy == 0.0
            || !controller
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK)
        {
            return glib::Propagation::Proceed;
        }
        // Apply scroll zoom only when no drag or pan gesture is active.
        if edit.drag.borrow().is_none()
            && edit.pan.get().is_none()
            && let Some(widget) = controller.widget()
        {
            let area = Size::new(widget.width(), widget.height());
            edit.scroll_zoom(area, pointer.get(), dy);
        }
        glib::Propagation::Stop
    });
    canvas.add_controller(scroll);

    let keys = gtk::EventControllerKey::new();
    // Choice: capture spacebar presses before focused widgets handle them.
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let edit = editor.clone();
    let window_ref = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        // Intercept only unmodified spacebar presses.
        if key != gdk::Key::space || !(state & gtk::accelerator_get_default_mod_mask()).is_empty() {
            return glib::Propagation::Proceed;
        }
        let canvas_focused = match window_ref
            .upgrade()
            .and_then(|window| GtkWindowExt::focus(&window))
        {
            // Fall back to pointer hover when no widget holds keyboard focus.
            None => motion.contains_pointer(),
            // Require the drawing area itself to hold keyboard focus.
            Some(focus) => edit
                .area
                .upgrade()
                .is_some_and(|area| focus == area.upcast::<gtk::Widget>()),
        };
        // Let unrelated widgets handle spacebar when the canvas is unfocused.
        if !canvas_focused {
            return glib::Propagation::Proceed;
        }
        // Enable spacebar pan mode if not already panning.
        if edit.pan.get().is_none() {
            edit.set_space_held(true);
        }
        glib::Propagation::Stop
    });
    let edit = editor.clone();
    keys.connect_key_released(move |_, key, _, _| {
        // Exit spacebar pan mode when spacebar is released.
        if key == gdk::Key::space {
            edit.set_space_held(false);
        }
    });
    window.add_controller(keys);
    let edit = editor.clone();
    window.connect_is_active_notify(move |window| {
        // Clear spacebar and active pan state when the window loses focus.
        if !window.is_active() {
            edit.set_space_held(false);
            // Reset the cursor if an active pan gesture was interrupted.
            if edit.pan.take().is_some()
                && let Some(area) = edit.area.upgrade()
            {
                area.set_cursor_from_name(None);
            }
        }
    });
}

/// Connects keyboard shortcuts for clipboard, styling, deletion, and nudging to the canvas.
/// - `area`: drawing area that receives canvas key events.
/// - `editor`: shared editor state updated by keyboard commands.
fn connect_canvas_keys(area: &gtk::DrawingArea, editor: &Rc<Editor>) {
    let keys = gtk::EventControllerKey::new();
    let edit = editor.clone();
    keys.connect_key_pressed(move |_, key, _, state| {
        // Ignore editing shortcuts while preview mode is active.
        if edit.preview.get().is_some() {
            return glib::Propagation::Proceed;
        }
        let modifiers = state & gtk::accelerator_get_default_mod_mask();
        // Ignore shortcuts while a drag gesture is in progress.
        if edit.drag.borrow().is_some() {
            return glib::Propagation::Proceed;
        }
        // Cancel eyedropper mode when Escape is pressed without modifiers.
        if modifiers.is_empty() && key == gdk::Key::Escape && edit.eyedropper_active.get() {
            edit.eyedropper_active.set(false);
            edit.blocks.eyedropper.set_active(false);
            // Restore the default cursor if the drawing area still exists.
            if let Some(area) = edit.area.upgrade() {
                area.set_cursor_from_name(None);
            }
            edit.message("", false);
            return glib::Propagation::Stop;
        }
        // Duplicate the current selection on Ctrl+D.
        if modifiers == gdk::ModifierType::CONTROL_MASK && matches!(key, gdk::Key::d | gdk::Key::D)
        {
            // Propagate when nothing is selected to duplicate.
            if edit.selection.borrow().is_empty() {
                return glib::Propagation::Proceed;
            }
            edit.duplicate_selection();
            return glib::Propagation::Stop;
        }
        // Copy the current selection on Ctrl+C.
        if modifiers == gdk::ModifierType::CONTROL_MASK && matches!(key, gdk::Key::c | gdk::Key::C)
        {
            edit.copy_selection();
            return glib::Propagation::Stop;
        }
        // Cut the current selection on Ctrl+X.
        if modifiers == gdk::ModifierType::CONTROL_MASK && matches!(key, gdk::Key::x | gdk::Key::X)
        {
            edit.cut_selection();
            return glib::Propagation::Stop;
        }
        // Paste clipboard items on Ctrl+V.
        if modifiers == gdk::ModifierType::CONTROL_MASK && matches!(key, gdk::Key::v | gdk::Key::V)
        {
            edit.paste_clipboard();
            return glib::Propagation::Stop;
        }
        // Copy element style attributes on Ctrl+Shift+C.
        if modifiers == (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK)
            && matches!(key, gdk::Key::c | gdk::Key::C)
        {
            edit.copy_style();
            return glib::Propagation::Stop;
        }
        // Paste element style attributes on Ctrl+Shift+V.
        if modifiers == (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK)
            && matches!(key, gdk::Key::v | gdk::Key::V)
        {
            edit.paste_style();
            return glib::Propagation::Stop;
        }
        // Delete selected elements on unmodified Delete.
        if modifiers.is_empty() && matches!(key, gdk::Key::Delete | gdk::Key::KP_Delete) {
            let selection = edit.selection.borrow().clone();
            // Propagate when nothing is selected to delete.
            if selection.is_empty() {
                return glib::Propagation::Proceed;
            }
            edit.remove_elements(&selection);
            return glib::Propagation::Stop;
        }
        let step = if modifiers == gdk::ModifierType::SHIFT_MASK {
            // Choice: nudge by 10px with Shift held for faster alignment.
            10
        } else if modifiers.is_empty() {
            // Choice: nudge by 1px with no modifier for fine positioning.
            1
        } else {
            // Ignore arrow keys with unsupported modifier combinations.
            return glib::Propagation::Proceed;
        };
        let delta = match key {
            // Nudge left by `step` pixels.
            gdk::Key::Left | gdk::Key::KP_Left => Point { x: -step, y: 0 },
            // Nudge right by `step` pixels.
            gdk::Key::Right | gdk::Key::KP_Right => Point { x: step, y: 0 },
            // Nudge up by `step` pixels.
            gdk::Key::Up | gdk::Key::KP_Up => Point { x: 0, y: -step },
            // Nudge down by `step` pixels.
            gdk::Key::Down | gdk::Key::KP_Down => Point { x: 0, y: step },
            // Propagate all non-arrow keys.
            _ => return glib::Propagation::Proceed,
        };
        let selection = edit.selection.borrow();
        // Propagate when no elements are selected to nudge.
        if selection.is_empty() {
            return glib::Propagation::Proceed;
        }
        edit.project.borrow_mut().change(|theme| {
            theme.move_group(&theme.element_rects(&selection), delta);
        });
        drop(selection);
        edit.update_selection();
        edit.update_save_state();
        edit.message("", false);
        glib::Propagation::Stop
    });
    area.add_controller(keys);
}

/// Connects pointer drag, marquee selection, panning, and hover cursor handling to the canvas.
/// - `area`: drawing area receiving drag and motion events.
/// - `editor`: shared editor state updated by pointer interactions.
fn connect_movement(area: &gtk::DrawingArea, editor: &Rc<Editor>) {
    let gesture = gtk::GestureDrag::builder().button(1).build();
    let edit = editor.clone();
    gesture.connect_drag_begin(move |gesture, x, y| {
        // Ignore drags if the gesture is detached from its widget.
        let Some(widget) = gesture.widget() else {
            return;
        };
        widget.grab_focus();
        // Start panning instead of editing when spacebar pan mode is held.
        if edit.space_held.get() {
            let zoom = edit.zoom.get();
            edit.pan.set(Some(zoom));
            widget.set_cursor_from_name(zoom.is_zoomed_in().then_some("grabbing"));
            return;
        }
        // Disable canvas editing gestures while preview mode is active.
        if edit.preview.get().is_some() {
            return;
        }
        let viewport = edit.viewport(&widget);
        let point = viewport.pointer(x, y);
        // Sample the clicked pixel color and exit eyedropper mode when active.
        if edit.eyedropper_active.get() {
            let sampled = sample_theme_pixel(&edit.project.borrow().theme, point);
            edit.eyedropper_active.set(false);
            edit.blocks.eyedropper.set_active(false);
            widget.set_cursor_from_name(None);
            // Apply the sampled color only when the pointer hit the theme canvas.
            if let Some(color) = sampled {
                // Update the default draw color when no elements are selected.
                if edit.selection.borrow().is_empty() {
                    edit.set_draw_color(color);
                } else {
                    // Apply the sampled color to the currently selected elements.
                    edit.edit_blocks(|theme, element| theme.apply_color(element, color));
                }
            }
            return;
        }
        let project = edit.project.borrow();
        // Toggle individual element selection on Ctrl-click without starting a drag.
        if gesture
            .current_event_state()
            .contains(gdk::ModifierType::CONTROL_MASK)
        {
            let target = viewport
                .contains(point)
                .then(|| project.theme.element_at(point))
                .flatten();
            drop(project);
            // Toggle the hit element when the click landed on one inside the viewport.
            if let Some(element) = target {
                edit.toggle_selection(element);
            }
            return;
        }
        let selected = edit.selection.borrow();
        let hit = pick(&project.theme, &selected, viewport, point);
        let clicked = match hit {
            // Track newly clicked unselected elements so selection switches before dragging.
            Some(CanvasHit::Move(element, _)) if !selected.contains(&element) => Some(element),
            // Keep the current selection for resize handles and selected elements.
            _ => None,
        };
        let drag = match hit {
            // Start a move or resize drag when a handle or element was hit.
            Some(hit) => {
                let members = clicked.map_or_else(
                    || selected.clone(),
                    |element| project.theme.selection_unit(element),
                );
                let group = if members.len() > 1 {
                    // Snapshot member rectangles for multi-element moves or resizes.
                    project.theme.element_rects(&members)
                } else {
                    // Leave group empty for single-element drags.
                    Vec::new()
                };
                Drag {
                    scale: viewport.scale,
                    kind: DragKind::MoveResize {
                        hit,
                        group,
                        aspect_locked: edit.aspect_locked(&project.theme, &members),
                        before: Box::new(project.theme.clone()),
                    },
                }
            }
            // Start a marquee selection when pressing on empty canvas space.
            None => {
                let additive = gesture
                    .current_event_state()
                    .intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
                Drag {
                    scale: viewport.scale,
                    kind: DragKind::Marquee {
                        origin: point,
                        base_selection: if additive {
                            // Keep existing selection when Ctrl or Shift is held.
                            selected.clone()
                        } else {
                            // Start a fresh selection for unmodified marquee drags.
                            Vec::new()
                        },
                        additive,
                    },
                }
            }
        };
        *edit.drag.borrow_mut() = Some(drag);
        drop(selected);
        drop(project);
        // Update selection when pressing an unselected element or clearing on empty space.
        if clicked.is_some() || hit.is_none() {
            edit.select(clicked);
        }
        widget.set_cursor_from_name(hit.map(|hit| hit.cursor(true)));
    });
    let edit = editor.clone();
    gesture.connect_drag_update(move |gesture, offset_x, offset_y| {
        // Pan the zoomed viewport when a pan gesture is active.
        if let Some(zoom) = edit.pan.get() {
            // Apply the drag offset only while spacebar remains held.
            if edit.space_held.get()
                && let Some(widget) = gesture.widget()
            {
                let area = Size::new(widget.width(), widget.height());
                let screen = edit.project.borrow().theme.profile.size();
                edit.zoom.set(zoom.panned(area, screen, offset_x, offset_y));
                edit.draw();
            }
            return;
        }
        // Update the active marquee or move/resize drag.
        if let Some(drag) = edit.drag.borrow().as_ref() {
            let delta = Point::rounded(offset_x / drag.scale, offset_y / drag.scale);
            match &drag.kind {
                // Recompute the marquee box and intersecting selection.
                DragKind::Marquee {
                    origin,
                    base_selection,
                    additive,
                } => {
                    let end = Point {
                        x: origin.x + delta.x,
                        y: origin.y + delta.y,
                    };
                    let x = origin.x.min(end.x);
                    let y = origin.y.min(end.y);
                    // Choice: clamp marquee dimensions to at least 1px for hit testing.
                    let w = (origin.x - end.x).abs().max(1);
                    let h = (origin.y - end.y).abs().max(1);
                    let rect = Rect::new(x, y, w, h);
                    edit.marquee.set(Some(rect));
                    let mut found = if *additive {
                        // Seed additive marquee selection with non-background elements.
                        base_selection
                            .iter()
                            .copied()
                            .filter(|&el| el != Element::Background)
                            .collect::<Vec<_>>()
                    } else {
                        // Replace selection when dragging without modifier keys.
                        Vec::new()
                    };
                    for el in edit.project.borrow().theme.elements_in_rect(rect) {
                        // Avoid duplicating elements already present in `found`.
                        if !found.contains(&el) {
                            found.push(el);
                        }
                    }
                    *edit.selection.borrow_mut() = found;
                    edit.update_selection();
                    edit.draw();
                }
                // Apply the drag delta to the targeted element or group.
                DragKind::MoveResize {
                    hit,
                    group,
                    aspect_locked,
                    ..
                } => {
                    let grid_prefs = edit.preferences.borrow().grid;
                    let grid_step = grid_prefs.snap.then_some(grid_prefs.step);
                    let mut project = edit.project.borrow_mut();
                    let theme = &mut project.theme;
                    match *hit {
                        // Resize every member of the selected group relative to `bounds`.
                        CanvasHit::ResizeGroup(bounds) => {
                            theme.resize_group(bounds, group, delta, *aspect_locked)
                        }
                        // Resize the single targeted element from its original rectangle.
                        CanvasHit::ResizeElement(element, original) => {
                            theme.resize_element(element, original, delta, *aspect_locked)
                        }
                        // Move all members of a multi-element selection together.
                        CanvasHit::Move(..) if !group.is_empty() => {
                            theme.move_group(group, delta)
                        }
                        // Move a single element with optional grid snapping and alignment guides.
                        CanvasHit::Move(element, mut rect) => {
                            rect.position.x += delta.x;
                            rect.position.y += delta.y;
                            edit.guides
                                .set(theme.move_element_with_grid(element, rect, grid_step));
                        }
                    }
                    edit.update_geometry(theme, &edit.selection.borrow());
                    edit.checks.update(theme);
                    edit.draw();
                }
            }
        }
    });
    let edit = editor.clone();
    gesture.connect_drag_end(move |gesture, dx, dy| {
        // End pan mode and restore the grab cursor if spacebar is still held.
        if edit.pan.take().is_some() {
            // Update the cursor only if the gesture widget is still attached.
            if let Some(widget) = gesture.widget() {
                let grab = edit.space_held.get() && edit.zoom.get().is_zoomed_in();
                widget.set_cursor_from_name(grab.then_some("grab"));
            }
            return;
        }
        edit.marquee.set(None);
        // Finalize completed move/resize drags and record an undo snapshot.
        if let Some(drag) = edit.drag.borrow_mut().take()
            && let DragKind::MoveResize {
                hit, group, before, ..
            } = drag.kind
        {
            // Choice: treat sub-pixel clicks on a group as selecting the clicked member.
            if let CanvasHit::Move(element, _) = hit
                && !group.is_empty()
                && dx.abs() < 1.0
                && dy.abs() < 1.0
            {
                edit.select(Some(element));
            }
            edit.project.borrow_mut().record(*before);
        }
        edit.guides.set(Guides::default());
        edit.draw();
        edit.update_save_state();
        // Reset the cursor once the drag gesture ends.
        if let Some(widget) = gesture.widget() {
            widget.set_cursor_from_name(None);
        }
    });
    let edit = editor.clone();
    gesture.connect_cancel(move |_, _| {
        edit.cancel_drag();
        edit.update_save_state();
    });
    area.add_controller(gesture);

    let motion = gtk::EventControllerMotion::new();
    let edit = editor.clone();
    motion.connect_motion(move |controller, x, y| {
        // Update hover cursors only when no drag or pan gesture is active.
        if edit.drag.borrow().is_none()
            && edit.pan.get().is_none()
            && let Some(widget) = controller.widget()
        {
            // Show the grab cursor when spacebar pan mode is held while zoomed in.
            if edit.space_held.get() {
                widget.set_cursor_from_name(edit.zoom.get().is_zoomed_in().then_some("grab"));
                return;
            }
            // Restore the default cursor during preview mode.
            if edit.preview.get().is_some() {
                widget.set_cursor_from_name(None);
                return;
            }
            // Show a crosshair cursor while the eyedropper tool is active.
            if edit.eyedropper_active.get() {
                widget.set_cursor_from_name(Some("crosshair"));
                return;
            }
            let viewport = edit.viewport(&widget);
            let hit = pick(
                &edit.project.borrow().theme,
                &edit.selection.borrow(),
                viewport,
                viewport.pointer(x, y),
            );
            widget.set_cursor_from_name(hit.map(|hit| hit.cursor(false)));
        }
    });
    area.add_controller(motion);
}

/// Determines whether a canvas pointer hits a resize handle or movable element.
/// - `theme`: current theme providing element rectangles and hit testing.
/// - `selection`: currently selected elements checked for resize handles.
/// - `viewport`: canvas viewport mapping screen points to hit targets.
/// - `point`: pointer coordinates in canvas space.
fn pick(
    theme: &Theme,
    selection: &[Element],
    viewport: Viewport,
    point: Point,
) -> Option<CanvasHit> {
    // Choice: check the group resize handle before viewport bounds so multi-selection handles remain grabbable near edges.
    if let Some(bounds) = theme.selected_group_bounds(selection)
        && viewport.group_handle(bounds).contains(point)
    {
        return Some(CanvasHit::ResizeGroup(bounds));
    }
    // Ignore pointer hits outside the visible canvas viewport.
    if !viewport.contains(point) {
        return None;
    }
    // Check the single-selection resize handle before falling back to move hit testing.
    if let [element] = selection
        && let Some(rect) = theme.rect(*element)
        && rect.handle(viewport.handle_size()).contains(point)
    {
        return Some(CanvasHit::ResizeElement(*element, rect));
    }
    // Return early when no element lies under the pointer.
    let element = theme.element_at(point)?;
    Some(CanvasHit::Move(element, theme.rect(element)?))
}

/// Maps a metric to its display icon and CSS tone class.
/// - `metric`: metric variant to resolve appearance metadata for.
fn metric_appearance(metric: Metric) -> (Icon, &'static str) {
    use Metric::*;
    // Choice: group related telemetry metrics under shared icon glyphs and CSS color tones.
    match metric {
        // CPU usage and load averages use the CPU icon and tone.
        Cpu | CpuLoad1 | CpuLoad5 | CpuLoad15 => (Icon::Cpu, "tone-cpu"),
        // CPU clock frequency uses the frequency glyph with the CPU tone.
        CpuFrequency => (Icon::CpuFrequency, "tone-cpu"),
        // GPU utilization uses the GPU icon and tone.
        Gpu => (Icon::Gpu, "tone-gpu"),
        // GPU memory stats share the GPU memory icon and tone.
        GpuMemoryUsed | GpuMemoryTotal | GpuMemoryPercent => (Icon::GpuMemory, "tone-gpu"),
        // GPU clock frequency and frame rate share the frequency icon with the GPU tone.
        GpuFrequency | GpuFps => (Icon::CpuFrequency, "tone-gpu"),
        // Thermal readings share the temperature icon and tone.
        CpuTemperature | GpuTemperature | WeatherTemperature | WeatherTemperatureFelt => {
            (Icon::Temperature, "tone-temperature")
        }
        // Fan speed readings share the fan icon and temperature tone.
        CpuFan | GpuFan => (Icon::Fan, "tone-temperature"),
        // RAM and swap metrics share the memory icon and tone.
        Ram | RamUsed | RamFree | RamTotal | SwapPercent => {
            (Icon::Memory, "tone-memory")
        }
        // Disk metrics share the disk icon and tone.
        DiskPercent | DiskUsed | DiskFree | DiskTotal => (Icon::Disk, "tone-disk"),
        // Ethernet download and latency metrics share the download icon and network tone.
        EthernetDownload | EthernetDownloaded | Ping => (Icon::NetworkDownload, "tone-network"),
        // Ethernet upload metrics share the upload icon and network tone.
        EthernetUpload | EthernetUploaded => (Icon::NetworkUpload, "tone-network"),
        // Wi-Fi download metrics share the Wi-Fi download icon and network tone.
        WifiDownload | WifiDownloaded => (Icon::WifiDownload, "tone-network"),
        // Wi-Fi upload metrics share the Wi-Fi upload icon and network tone.
        WifiUpload | WifiUploaded => (Icon::WifiUpload, "tone-network"),
        // Date metrics use the calendar icon without a color tone.
        Date => (Icon::Calendar, ""),
        // Time metrics use the clock icon without a color tone.
        Time | WeatherUpdateTime => (Icon::Clock, ""),
        // Uptime metrics use the uptime icon without a color tone.
        Uptime | UptimeSeconds => (Icon::Uptime, ""),
        // Secondary weather metadata uses the info icon without a color tone.
        WeatherHumidity | WeatherDescription => (Icon::Info, ""),
    }
}

/// Builds a drawing area widget rendering the given icon glyph.
/// - `glyph`: icon glyph to display.
/// - `size`: requested icon size in pixels.
fn icon(glyph: Icon, size: i32) -> gtk::DrawingArea {
    icons::widget(glyph, size)
}

/// Builds a centered horizontal box containing an icon and an optional text label.
/// - `glyph`: icon glyph displayed on the leading edge.
/// - `text`: label text appended when `show_text` is `true`.
/// - `show_text`: whether to include the text label beside the icon.
fn graphic_label(glyph: Icon, text: &str, show_text: bool) -> gtk::Box {
    // Choice: use a 6 px horizontal gap and center alignment for toolbar controls.
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.set_halign(gtk::Align::Center);
    content.append(&icon(glyph, 16));
    // Include the text label only when requested.
    if show_text {
        content.append(&label(text, "control-label"));
    }
    content
}

/// Builds a styled button with an icon, optional label text, and matching tooltip.
/// - `glyph`: icon glyph rendered inside the button.
/// - `text`: label and tooltip text for the button.
/// - `show_text`: whether to show `text` beside the icon.
fn graphic_button(glyph: Icon, text: &str, show_text: bool) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("project-control");
    button.set_child(Some(&graphic_label(glyph, text, show_text)));
    button.set_tooltip_text(Some(text));
    button
}

/// Builds a menu button showing an icon, text label, tooltip, and dropdown arrow.
/// - `glyph`: icon glyph rendered inside the menu button.
/// - `text`: label and tooltip text for the menu button.
fn graphic_menu(glyph: Icon, text: &str) -> gtk::MenuButton {
    let menu = gtk::MenuButton::new();
    // Choice: always display the dropdown arrow and text label on menu buttons.
    menu.set_always_show_arrow(true);
    menu.set_child(Some(&graphic_label(glyph, text, true)));
    menu.set_tooltip_text(Some(text));
    menu
}

/// Builds a horizontal section heading combining an icon with a styled title label.
/// - `glyph`: icon glyph representing the section.
/// - `text`: section title text.
fn section_heading(glyph: Icon, text: &str) -> gtk::Box {
    // Choice: pair a 15 px icon with a 6 px gap for section headings.
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let mark = icon(glyph, 15);
    mark.add_css_class("section-icon");
    content.append(&mark);
    content.append(&label(text, "section-title"));
    content
}

/// Builds a horizontally centered GTK label.
/// - `text`: text content displayed in the label.
fn centered_label(text: &str) -> gtk::Label {
    // Choice: center the text horizontally with `xalign(0.5)`.
    gtk::Label::builder().label(text).xalign(0.5).build()
}

/// Builds a vertical tile face displaying a centered icon above an ellipsized caption.
/// - `text`: module caption shown beneath the icon.
/// - `glyph`: icon glyph representing the module.
/// - `tone`: CSS tone class applied to the icon when non-empty.
fn module_face(text: &str, glyph: Icon, tone: &str) -> gtk::Box {
    // Choice: stack a 24 px icon over a caption with 4 px vertical spacing.
    let face = gtk::Box::new(gtk::Orientation::Vertical, 4);
    face.set_valign(gtk::Align::Center);
    let mark = icon(glyph, 24);
    mark.set_halign(gtk::Align::Center);
    mark.add_css_class("module-icon");
    // Apply the tone class only when a non-empty class name is provided.
    if !tone.is_empty() {
        mark.add_css_class(tone);
    }
    face.append(&mark);
    let text = centered_label(text);
    // Choice: ellipsize captions beyond 17 characters to keep module tiles compact.
    text.set_ellipsize(gtk::pango::EllipsizeMode::End);
    text.set_max_width_chars(17);
    face.append(&text);
    face
}

/// Attaches a drag source carrying a `Tile` payload and widget preview icon.
/// - `widget`: GTK widget configured as the drag source.
/// - `tile`: tile payload exposed during drag-and-drop operations.
fn make_draggable(widget: &impl IsA<gtk::Widget>, tile: Tile) -> gtk::DragSource {
    widget.set_cursor_from_name(Some("grab"));
    // Choice: move existing layers while copying palette tiles on drag.
    let action = if matches!(tile, Tile::Layer(_)) {
        gdk::DragAction::MOVE
    } else {
        gdk::DragAction::COPY
    };
    let source = gtk::DragSource::builder()
        .actions(action)
        .content(&gdk::ContentProvider::for_value(&tile.to_value()))
        .build();
    source.connect_drag_begin(|source, _| {
        // Use a centered snapshot of the source widget as the drag preview when available.
        if let Some(widget) = source.widget() {
            let preview = gtk::WidgetPaintable::new(Some(&widget));
            source.set_icon(Some(&preview), widget.width() / 2, widget.height() / 2);
        }
    });
    widget.add_controller(source.clone());
    source
}

/// Builds a word-wrapped label constrained to a compact maximum width.
/// - `text`: text content displayed in the label.
/// - `class`: CSS class applied to the label.
fn wrapping_label(text: &str, class: &str) -> gtk::Label {
    let widget = label(text, class);
    // Choice: wrap at word/character boundaries with a 28-character limit for compact layouts.
    widget.set_wrap(true);
    widget.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    widget.set_max_width_chars(28);
    widget
}

const URI_LIST: &str = "text/uri-list";

/// Registers an asynchronous file-drop target on a widget for `text/uri-list` payloads.
/// - `widget`: GTK widget that accepts dropped files.
/// - `status`: status label updated with the drop outcome message.
/// - `handle`: callback invoked with the dropped `PathBuf` and `(x, y)` coordinates, returning a status message or error.
fn add_file_drop(
    widget: &impl IsA<gtk::Widget>,
    status: &gtk::Label,
    handle: impl Fn(PathBuf, f64, f64) -> Result<String, String> + 'static,
) -> gtk::DropTargetAsync {
    let formats = gdk::ContentFormats::new(&[URI_LIST]);
    let target = gtk::DropTargetAsync::new(Some(formats), gdk::DragAction::COPY);
    target.connect_drag_enter(|_, _, _, _| gdk::DragAction::COPY);
    target.connect_drag_motion(|_, _, _, _| gdk::DragAction::COPY);
    let status = status.clone();
    let handle = Rc::new(handle);
    target.connect_drop(move |_, drop, x, y| {
        let (transfer, status, handle) = (drop.clone(), status.clone(), handle.clone());
        let cancellable = gio::Cancellable::new();
        let pending = cancellable.clone();
        // Choice: abort stalled async drop reads after 8 seconds.
        let deadline =
            glib::timeout_source_new_seconds(8, None, glib::Priority::DEFAULT, move || {
                pending.cancel();
                glib::ControlFlow::Break
            });
        deadline.attach(None);
        drop.read_async(
            &[URI_LIST],
            glib::Priority::DEFAULT,
            Some(&cancellable),
            move |stream| {
                deadline.destroy();
                glib::spawn_future_local(async move {
                    let result = match stream {
                        // Read the URI list stream and pass the resolved local path to `handle`.
                        Ok((stream, _)) => read_dropped_path(stream)
                            .await
                            .and_then(|path| handle(path, x, y)),
                        // Map read cancellations (including timeouts) to the missing-path error message.
                        Err(error) if error.matches(gio::IOErrorEnum::Cancelled) => {
                            Err(tr!(NoDroppedPath).into())
                        }
                        // Surface any other asynchronous read error.
                        Err(error) => Err(tr!(DropError, error = error)),
                    };
                    let action = match result {
                        // Show success status and acknowledge the copy drop.
                        Ok(message) => {
                            set_status(&status, &message, false);
                            gdk::DragAction::COPY
                        }
                        // Show error status and reject the drop with an empty action.
                        Err(error) => {
                            set_status(&status, &error, true);
                            gdk::DragAction::empty()
                        }
                    };
                    transfer.finish(action);
                });
            },
        );
        true
    });
    widget.add_controller(target.clone());
    target
}

/// Reads a single local filesystem path from a dropped `text/uri-list` stream.
/// - `stream`: asynchronous input stream containing the dropped URI list bytes.
async fn read_dropped_path(stream: gio::InputStream) -> Result<PathBuf, String> {
    // Choice: cap the read buffer at 64 KiB to bound memory usage for dropped data.
    let (buffer, len, read_error) = stream
        .read_all_future(vec![0; 64 * 1024], glib::Priority::DEFAULT)
        .await
        .map_err(|(_, error)| tr!(DropError, error = error))?;
    // Propagate any partial-read error reported by GIO.
    if let Some(error) = read_error {
        return Err(tr!(DropError, error = error));
    }
    // Reject payloads that completely fill the buffer as exceeding the size limit.
    if len == buffer.len() {
        return Err(tr!(DropTooLarge).into());
    }
    let uri_list =
        std::str::from_utf8(&buffer[..len]).map_err(|_| tr!(UnreadableDrop).to_owned())?;
    let uris = glib::Uri::list_extract_uris(uri_list);
    // Accept only drops containing exactly one URI.
    let [uri] = uris.as_slice() else {
        return Err(tr!(DropOneFile).into());
    };
    // Require the URI to resolve to a local filesystem path.
    gio::File::for_uri(uri)
        .path()
        .ok_or_else(|| tr!(DropLocalFile).into())
}

/// Builds a left-aligned GTK label with the given CSS class.
/// - `text`: string displayed by the label.
/// - `class`: CSS class added to the label.
fn label(text: &str, class: &str) -> gtk::Label {
    // Choice: left-align standard labels using `xalign(0.0)`.
    let label = gtk::Label::builder().label(text).xalign(0.0).build();
    label.add_css_class(class);
    label
}

/// Updates a status label message and error styling using the message as its tooltip.
/// - `label`: status label widget to update.
/// - `message`: status message text to display.
/// - `error`: whether to apply error styling.
fn set_status(label: &gtk::Label, message: &str, error: bool) {
    set_status_with_tooltip(label, message, None, error);
}

/// Updates a status label message, visibility, tooltip, and error styling.
/// - `label`: status label widget to update.
/// - `message`: status message text to display.
/// - `tooltip`: optional explicit tooltip text overriding `message`.
/// - `error`: whether to apply error styling.
fn set_status_with_tooltip(label: &gtk::Label, message: &str, tooltip: Option<&str>, error: bool) {
    label.set_label(message);
    // Hide the status widget when there is no message to display.
    label.set_visible(!message.is_empty());
    // Choice: prefer a non-empty trimmed tooltip, falling back to `message` when present.
    let tooltip_text = tooltip
        .map(str::trim)
        // Discard whitespace-only tooltip overrides.
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .or_else(|| (!message.is_empty()).then(|| message.to_owned()));
    label.set_tooltip_text(tooltip_text.as_deref());
    // Apply error styling when `error` is set; otherwise clear it.
    if error {
        label.add_css_class("status-error");
    } else {
        label.remove_css_class("status-error");
    }
}

/// Builds the backdrop menu button and popover for fill, dim, and blur settings.
/// - `editor`: shared editor state updated when backdrop controls change.
fn backdrop_menu_button(editor: &Rc<Editor>) -> gtk::MenuButton {
    let button = gtk::MenuButton::new();
    button.add_css_class("project-control");
    button.set_focus_on_click(false);
    button.set_child(Some(&ribbon::command_face(
        Icon::Palette,
        tr!(BackdropStyle),
        true,
    )));
    button.set_tooltip_text(Some(tr!(BackdropStyle)));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(12);
    content.set_margin_end(12);

    let mode = gtk::DropDown::from_strings(&[
        tr!(BackdropSolid),
        tr!(BackdropLinear),
        tr!(BackdropRadial),
    ]);
    let color1 = gtk::ColorButton::builder().use_alpha(false).build();
    let color2 = gtk::ColorButton::builder().use_alpha(false).build();
    // Choice: step angles by 15 degrees, cap dim at 90% (step 5%), and bound blur by `MAX_BLUR_RADIUS`.
    let angle = gtk::SpinButton::with_range(0.0, 360.0, 15.0);
    angle.set_width_chars(3);
    let dim = gtk::SpinButton::with_range(0.0, 90.0, 5.0);
    dim.set_width_chars(3);
    let blur = gtk::SpinButton::with_range(0.0, f64::from(MAX_BLUR_RADIUS), 1.0);
    blur.set_width_chars(3);

    content.append(&BlockControls::field_row(tr!(BackdropStyle), &mode));
    content.append(&BlockControls::field_row("1", &color1));
    let color2_row = BlockControls::field_row("2", &color2);
    let angle_row = BlockControls::field_row(tr!(BackdropAngle), &angle);
    content.append(&color2_row);
    content.append(&angle_row);
    content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let dim_row = BlockControls::field_row(tr!(BackgroundDim), &dim);
    let blur_row = BlockControls::field_row(tr!(BackgroundBlur), &blur);
    content.append(&dim_row);
    content.append(&blur_row);

    let popover = gtk::Popover::builder().child(&content).build();
    button.set_popover(Some(&popover));

    let syncing = Rc::new(Cell::new(false));
    let sync_ui = {
        let edit = Rc::downgrade(editor);
        let syncing = Rc::clone(&syncing);
        let mode = mode.clone();
        let color1 = color1.clone();
        let color2 = color2.clone();
        let angle = angle.clone();
        let color2_row = color2_row.clone();
        let angle_row = angle_row.clone();
        let dim = dim.clone();
        let blur = blur.clone();
        let dim_row = dim_row.clone();
        let blur_row = blur_row.clone();
        move || {
            // Abort syncing when the editor has already been dropped.
            let Some(edit) = edit.upgrade() else {
                return;
            };
            // Choice: suppress change handlers while hydrating controls from model state.
            syncing.set(true);
            let project = edit.project.borrow();
            match project.theme.backdrop {
                // Show only the primary color control for solid fills.
                BackdropFill::Solid(c) => {
                    mode.set_selected(0);
                    color1.set_rgba(&color_to_rgba(c));
                    color2_row.set_visible(false);
                    angle_row.set_visible(false);
                }
                // Show both color stops and angle controls for linear gradients.
                BackdropFill::LinearGradient { start, end, angle: a } => {
                    mode.set_selected(1);
                    color1.set_rgba(&color_to_rgba(start));
                    color2.set_rgba(&color_to_rgba(end));
                    angle.set_value(f64::from(a));
                    color2_row.set_visible(true);
                    angle_row.set_visible(true);
                }
                // Show inner and outer color stops without an angle for radial gradients.
                BackdropFill::RadialGradient { inner, outer } => {
                    mode.set_selected(2);
                    color1.set_rgba(&color_to_rgba(inner));
                    color2.set_rgba(&color_to_rgba(outer));
                    color2_row.set_visible(true);
                    angle_row.set_visible(false);
                }
            }
            let has_bg = project.theme.background.is_some();
            dim_row.set_sensitive(has_bg);
            blur_row.set_sensitive(has_bg);
            // Populate background dim and blur spin buttons only when a background image exists.
            if let Some(bg) = &project.theme.background {
                dim.set_value((f64::from(bg.dim_opacity) / 255.0 * 100.0).round());
                blur.set_value(f64::from(bg.blur_radius));
            }
            syncing.set(false);
        }
    };
    popover.connect_show(move |_| sync_ui());

    let apply_backdrop = {
        let edit = Rc::downgrade(editor);
        let syncing = Rc::clone(&syncing);
        let mode = mode.clone();
        let color1 = color1.clone();
        let color2 = color2.clone();
        let angle = angle.clone();
        let color2_row = color2_row.clone();
        let angle_row = angle_row.clone();
        Rc::new(move || {
            // Skip model updates triggered during programmatic UI syncing.
            if syncing.get() {
                return;
            }
            // Abort when the editor has already been dropped.
            let Some(edit) = edit.upgrade() else {
                return;
            };
            let c1 = rgba_to_color(&color1.rgba());
            let c2 = rgba_to_color(&color2.rgba());
            // Choice: normalize gradient angles into `0..360` with Euclidean remainder.
            let a = angle.value_as_int().rem_euclid(360);
            let fill = match mode.selected() {
                // Linear gradient mode reveals both secondary controls.
                1 => {
                    color2_row.set_visible(true);
                    angle_row.set_visible(true);
                    BackdropFill::LinearGradient {
                        start: c1,
                        end: c2,
                        angle: a,
                    }
                }
                // Radial gradient mode reveals the second color while hiding the angle.
                2 => {
                    color2_row.set_visible(true);
                    angle_row.set_visible(false);
                    BackdropFill::RadialGradient {
                        inner: c1,
                        outer: c2,
                    }
                }
                // Fallback to solid fill and hide gradient-only controls.
                _ => {
                    color2_row.set_visible(false);
                    angle_row.set_visible(false);
                    BackdropFill::Solid(c1)
                }
            };
            let _ = DEFAULT_BACKDROP_COLOR;
            edit.project.borrow_mut().change(|theme| {
                theme.set_backdrop_fill(fill);
            });
            edit.draw();
            edit.update_save_state();
        })
    };
    mode.connect_selected_notify({
        let f = Rc::clone(&apply_backdrop);
        move |_| f()
    });
    color1.connect_color_set({
        let f = Rc::clone(&apply_backdrop);
        move |_| f()
    });
    color2.connect_color_set({
        let f = Rc::clone(&apply_backdrop);
        move |_| f()
    });
    angle.connect_value_changed({
        let f = Rc::clone(&apply_backdrop);
        move |_| f()
    });
    dim.connect_value_changed({
        let edit = Rc::downgrade(editor);
        let syncing = Rc::clone(&syncing);
        move |spin| {
            // Skip model updates triggered during programmatic UI syncing.
            if syncing.get() {
                return;
            }
            // Apply the updated dim opacity when the editor is still alive.
            if let Some(edit) = edit.upgrade() {
                // Choice: clamp dim percentage to `0.0..=90.0`, convert to `0..=255`, and cap at `MAX_DIM_OPACITY`.
                let value = (spin.value().clamp(0.0, 90.0) / 100.0 * 255.0)
                    .round()
                    .min(f64::from(MAX_DIM_OPACITY)) as u8;
                edit.project.borrow_mut().change(|theme| {
                    theme.set_background_dim(value);
                });
                edit.draw();
                edit.update_save_state();
            }
        }
    });
    blur.connect_value_changed({
        let edit = Rc::downgrade(editor);
        let syncing = Rc::clone(&syncing);
        move |spin| {
            // Skip model updates triggered during programmatic UI syncing.
            if syncing.get() {
                return;
            }
            // Apply the updated blur radius when the editor is still alive.
            if let Some(edit) = edit.upgrade() {
                // Choice: clamp blur radius into `0..=MAX_BLUR_RADIUS`.
                let value = spin.value_as_int().clamp(0, i32::from(MAX_BLUR_RADIUS)) as u8;
                edit.project.borrow_mut().change(|theme| {
                    theme.set_background_blur(value);
                });
                edit.draw();
                edit.update_save_state();
            }
        }
    });
    button
}

/// Parses a comma-separated `x1, y1, x2, y2` bounding box string.
/// - `text`: raw coordinate text entered by the user.
fn parse_custom_bbox(text: &str) -> Option<[i32; 4]> {
    // Parse all comma-separated entries as integers and fail if any entry is invalid.
    let parts: Vec<i32> = text
        .split(',')
        .map(|s| s.trim().parse::<i32>().ok())
        .collect::<Option<Vec<_>>>()?;
    // Require exactly four coordinates (`x1`, `y1`, `x2`, `y2`).
    let [x1, y1, x2, y2] = parts.as_slice() else {
        return None;
    };
    // Choice: require non-negative origins and strictly positive width and height.
    (*x1 >= 0 && *y1 >= 0 && *x2 > *x1 && *y2 > *y1).then_some([*x1, *y1, *x2, *y2])
}

/// Builds the theme metadata menu button and popover for author and RGB LED settings.
/// - `editor`: shared editor state updated when metadata controls change.
fn theme_metadata_menu_button(editor: &Rc<Editor>) -> gtk::MenuButton {
    let button = gtk::MenuButton::new();
    button.add_css_class("project-control");
    button.set_focus_on_click(false);
    button.set_child(Some(&ribbon::command_face(
        Icon::Settings,
        tr!(ThemeMetadata),
        true,
    )));
    button.set_tooltip_text(Some(tr!(ThemeMetadata)));

    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.set_margin_top(10);
    content.set_margin_bottom(10);
    content.set_margin_start(12);
    content.set_margin_end(12);

    // Choice: limit author names to 120 characters and hint at a handle format.
    let author_entry = gtk::Entry::builder()
        .max_length(120)
        .width_chars(18)
        .placeholder_text("@github_user")
        .build();
    let rgb_led_enabled = gtk::CheckButton::with_label(tr!(ThemeRgbLed));
    let rgb_led_color = gtk::ColorButton::builder()
        .title(tr!(ThemeRgbLed))
        .use_alpha(false)
        .build();
    let rgb_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    rgb_row.append(&rgb_led_enabled);
    rgb_row.append(&rgb_led_color);

    content.append(&BlockControls::field_row(tr!(ThemeAuthor), &author_entry));
    content.append(&rgb_row);

    let popover = gtk::Popover::builder().child(&content).build();
    button.set_popover(Some(&popover));

    let syncing = Rc::new(Cell::new(false));
    popover.connect_show({
        let edit = Rc::downgrade(editor);
        let syncing = Rc::clone(&syncing);
        let author_entry = author_entry.clone();
        let rgb_led_enabled = rgb_led_enabled.clone();
        let rgb_led_color = rgb_led_color.clone();
        move |_| {
            // Abort syncing when the editor has already been dropped.
            let Some(edit) = edit.upgrade() else {
                return;
            };
            // Choice: suppress change handlers while hydrating controls from model state.
            syncing.set(true);
            let project = edit.project.borrow();
            author_entry.set_text(project.theme.author.as_deref().unwrap_or(""));
            rgb_led_enabled.set_active(project.theme.rgb_led.is_some());
            rgb_led_color.set_sensitive(project.theme.rgb_led.is_some());
            // Choice: default the RGB LED color picker to white when unset.
            rgb_led_color.set_rgba(&color_to_rgba(
                project.theme.rgb_led.unwrap_or([255, 255, 255]),
            ));
            syncing.set(false);
        }
    });

    author_entry.connect_changed({
        let edit = Rc::downgrade(editor);
        let syncing = Rc::clone(&syncing);
        move |entry| {
            // Skip model updates triggered during programmatic UI syncing.
            if syncing.get() {
                return;
            }
            // Persist the edited author string when the editor is still alive.
            if let Some(edit) = edit.upgrade() {
                let text = entry.text();
                edit.project.borrow_mut().change(|theme| {
                    theme.set_author(Some(text.as_str()));
                });
                edit.update_save_state();
            }
        }
    });

    let apply_rgb_led = {
        let edit = Rc::downgrade(editor);
        let syncing = Rc::clone(&syncing);
        let rgb_led_enabled = rgb_led_enabled.clone();
        let rgb_led_color = rgb_led_color.clone();
        Rc::new(move || {
            // Skip model updates triggered during programmatic UI syncing.
            if syncing.get() {
                return;
            }
            let enabled = rgb_led_enabled.is_active();
            rgb_led_color.set_sensitive(enabled);
            let color = enabled.then(|| rgba_to_color(&rgb_led_color.rgba()));
            // Persist `Some(color)` when enabled or `None` when disabled.
            if let Some(edit) = edit.upgrade() {
                edit.project.borrow_mut().change(|theme| {
                    theme.set_rgb_led(color);
                });
                edit.update_save_state();
            }
        })
    };
    rgb_led_enabled.connect_toggled({
        let f = Rc::clone(&apply_rgb_led);
        move |_| f()
    });
    rgb_led_color.connect_color_set({
        let f = Rc::clone(&apply_rgb_led);
        move |_| f()
    });

    button
}

/// Presents a modal Save As dialog to rename and persist the current project.
/// - `window`: parent application window anchoring the modal dialog.
/// - `editor`: shared editor state supplying the project name and save operation.
fn show_save_as_dialog(window: &gtk::ApplicationWindow, editor: &Rc<Editor>) {
    // Choice: use a fixed 400 px non-resizable modal dialog for renaming the project.
    let dialog = create_modal_window(window, tr!(SaveAsTitle), 400, false, false);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.add_css_class("modal-body");

    let header_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header_row.append(&modal_badge(Icon::Save, false));
    let title = label(tr!(SaveAsTitle), "modal-title");
    title.set_xalign(0.0);
    title.set_valign(gtk::Align::Center);
    title.set_hexpand(true);
    header_row.append(&title);
    header_row.append(&modal_close_button(&dialog));
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&header_row));
    body.append(&handle);

    let current = editor.project.borrow().name().unwrap_or_default();
    // Choice: cap project names at 100 characters and submit on Enter.
    let entry = gtk::Entry::builder()
        .text(&current)
        .max_length(100)
        .activates_default(true)
        .build();
    let field_col = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let caption = label(tr!(ProjectNameLabel), "secondary");
    caption.set_xalign(0.0);
    caption.set_mnemonic_widget(Some(&entry));
    let status = wrapping_label("", "status-error");
    status.set_visible(false);
    field_col.append(&caption);
    field_col.append(&entry);
    field_col.append(&status);
    body.append(&field_col);
    root.append(&body);

    let footer = modal_footer();
    let cancel_btn = modal_button(tr!(Cancel), None);
    let save_btn = modal_button(tr!(SaveProject), Some("export-target"));
    save_btn.set_receives_default(true);
    footer.append(&modal_spacer());
    footer.append(&cancel_btn);
    footer.append(&save_btn);
    root.append(&footer);

    dialog.set_child(Some(&root));
    dialog.set_default_widget(Some(&save_btn));

    let dlg = dialog.downgrade();
    cancel_btn.connect_clicked(move |_| {
        // Close the dialog when it is still alive.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    let dlg = dialog.downgrade();
    let edit = Rc::clone(editor);
    let input = entry.clone();
    save_btn.connect_clicked(move |_| {
        match edit.save_as_project(&input.text()) {
            // Report success and close the dialog when saving succeeds.
            Ok(msg) => {
                edit.message(&msg, false);
                // Guard closing in case the dialog was already destroyed.
                if let Some(dialog) = dlg.upgrade() {
                    dialog.close();
                }
            }
            // Keep the dialog open and show the error text inline.
            Err(err) => {
                status.set_label(&err);
                status.set_visible(true);
            }
        }
    });

    dialog.present();
    entry.grab_focus();
    // Choice: pre-select the entire name so typing immediately replaces it.
    entry.select_region(0, -1);
}

/// Builds a menu button whose popover lists existing recent projects for quick switching.
/// - `window`: parent application window used for unsaved-changes confirmation.
/// - `editor`: shared editor state providing recent paths and project loading.
fn recent_menu_button(window: &gtk::ApplicationWindow, editor: &Rc<Editor>) -> gtk::MenuButton {
    let button = gtk::MenuButton::new();
    button.add_css_class("project-control");
    button.add_css_class("ribbon-command");
    button.set_child(Some(&ribbon::command_face(
        Icon::History,
        tr!(RecentProjects),
        true,
    )));
    button.set_tooltip_text(Some(tr!(RecentProjects)));

    let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    list.set_margin_top(8);
    list.set_margin_bottom(8);
    list.set_margin_start(8);
    list.set_margin_end(8);
    let popover = gtk::Popover::builder().child(&list).build();
    button.set_popover(Some(&popover));

    let owner = window.downgrade();
    let edit = Rc::downgrade(editor);
    popover.connect_show(move |popover| {
        // Clear previous entries so the list reflects current preferences each time it opens.
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        // Abort rebuilding when the editor has already been dropped.
        let Some(edit) = edit.upgrade() else {
            return;
        };
        let recents: Vec<PathBuf> = edit
            .preferences
            .borrow()
            .recent_projects
            .iter()
            // Choice: exclude missing or non-file entries from the recent projects menu.
            .filter(|p| p.is_file())
            .cloned()
            .collect();
        // Display a placeholder message when no valid recent files are available.
        if recents.is_empty() {
            list.append(&label(tr!(NoRecentProjects), "secondary"));
            return;
        }
        for path in recents {
            // Choice: prefer the file stem as the button label, falling back to the full path.
            let title = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned());
            let row = gtk::Button::with_label(&title);
            row.add_css_class("project-control");
            row.set_tooltip_text(Some(&path.to_string_lossy()));
            let owner = owner.clone();
            let edit = Rc::clone(&edit);
            let popover = popover.downgrade();
            row.connect_clicked(move |_| {
                // Close the popover before showing any confirmation dialog.
                if let Some(p) = popover.upgrade() {
                    p.popdown();
                }
                // Confirm unsaved changes before opening the selected project.
                if let Some(window) = owner.upgrade() {
                    let edit_proceed = Rc::clone(&edit);
                    let path = path.clone();
                    confirm_unsaved_changes(&window, &edit, UnsavedPrompt::Switch, move || {
                        match edit_proceed.open_path(&path) {
                            // Report successful project loading in the status bar.
                            Ok(msg) => edit_proceed.message(&msg, false),
                            // Report load failures as error status messages.
                            Err(err) => edit_proceed.message(&err, true),
                        }
                    });
                }
            });
            list.append(&row);
        }
    });
    button
}

/// Presents a modal template picker dialog with rendered previews and action buttons.
/// - `window`: parent application window anchoring the modal dialog.
/// - `editor`: shared editor state updated when a template is loaded.
fn show_templates_dialog(window: &gtk::ApplicationWindow, editor: &Rc<Editor>) {
    // Choice: open a 760x520 resizable modal dialog to browse template thumbnails comfortably.
    let dialog = create_modal_window(window, tr!(TemplatesTitle), 760, true, true);
    dialog.set_default_height(520);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);

    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.add_css_class("modal-header");
    header.append(&modal_badge(Icon::Template, false));
    let title = label(tr!(TemplatesTitle), "modal-title");
    title.set_xalign(0.0);
    title.set_valign(gtk::Align::Center);
    title.set_hexpand(true);
    header.append(&title);
    header.append(&modal_close_button(&dialog));
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&header));
    root.append(&handle);

    // Choice: lay out 1 to 3 equal-sized template cards per row with 12 px gutters.
    let grid = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .max_children_per_line(3)
        .min_children_per_line(1)
        .column_spacing(12)
        .row_spacing(12)
        .homogeneous(true)
        .build();
    grid.set_margin_top(14);
    grid.set_margin_bottom(14);
    grid.set_margin_start(14);
    grid.set_margin_end(14);

    for template in templates::ALL {
        let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        card.add_css_class("settings-card");
        let built = (template.build)();
        // Choice: preview each template inside a 210x130 drawing area using the `Load` scenario.
        let thumb_area = gtk::DrawingArea::builder()
            .content_width(210)
            .content_height(130)
            .halign(gtk::Align::Center)
            .build();
        let preview_surface = draw_preview_surface(&built, Scenario::Load).ok();
        thumb_area.set_draw_func(move |_, ctx, w, h| {
            // Paint the thumbnail only when the preview surface rendered successfully.
            if let Some(surface) = &preview_surface {
                // Choice: clamp dimensions to at least 1 px and center while preserving aspect ratio.
                let sw = f64::from(surface.width().max(1));
                let sh = f64::from(surface.height().max(1));
                let scale = (f64::from(w) / sw).min(f64::from(h) / sh);
                let ox = (f64::from(w) - sw * scale) * 0.5;
                let oy = (f64::from(h) - sh * scale) * 0.5;
                let _ = ctx.save();
                ctx.translate(ox, oy);
                ctx.scale(scale, scale);
                let _ = ctx.set_source_surface(surface, 0.0, 0.0);
                let _ = ctx.paint();
                let _ = ctx.restore();
            }
        });
        let title = wrapping_label(i18n::text(template.title), "section-title");
        let desc = wrapping_label(i18n::text(template.description), "secondary");
        let use_btn = gtk::Button::with_label(tr!(UseTemplate));
        use_btn.add_css_class("project-control");
        use_btn.add_css_class("export-target");
        let owner = window.downgrade();
        let edit = Rc::clone(editor);
        let dlg_ref = dialog.downgrade();
        let build = template.build;
        use_btn.connect_clicked(move |_| {
            // Confirm unsaved changes before replacing the current project with the template.
            if let Some(window) = owner.upgrade() {
                let edit_proceed = Rc::clone(&edit);
                let dlg_ref = dlg_ref.clone();
                confirm_unsaved_changes(&window, &edit, UnsavedPrompt::Switch, move || {
                    let project = Project::imported((build)());
                    edit_proceed.show_project(project);
                    edit_proceed.update_save_state();
                    // Close the template picker when it is still alive.
                    if let Some(d) = dlg_ref.upgrade() {
                        d.close();
                    }
                });
            }
        });
        card.append(&thumb_area);
        card.append(&title);
        card.append(&desc);
        card.append(&use_btn);
        grid.insert(&card, -1);
    }

    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .overlay_scrolling(false)
        .vexpand(true)
        .child(&grid)
        .build();
    root.append(&scroll);

    let footer = modal_footer();
    let close_btn = modal_button(tr!(Close), None);
    close_btn.set_receives_default(true);
    footer.append(&modal_spacer());
    footer.append(&close_btn);
    root.append(&footer);

    dialog.set_child(Some(&root));
    dialog.set_default_widget(Some(&close_btn));

    let dlg = dialog.downgrade();
    close_btn.connect_clicked(move |_| {
        // Close the dialog when it is still alive.
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    dialog.present();
}
