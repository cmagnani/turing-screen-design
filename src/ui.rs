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
    fn save_preferences(&self, preferences: Preferences) -> std::io::Result<()> {
        preferences.save()?;
        let previous = self.preferences.replace(preferences.clone()).palette;
        if previous != preferences.palette {
            let next = gtk::CssProvider::new();
            preferences.palette.apply(&next);
            if let Some(display) = gdk::Display::default() {
                gtk::style_context_add_provider_for_display(
                    &display,
                    &next,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
                let old = self.style.replace(next);
                gtk::style_context_remove_provider_for_display(&display, &old);
            } else {
                *self.style.borrow_mut() = next;
            }
            if let Some(window) = self.window.upgrade() {
                window.remove_css_class(&format!("palette-{}", previous.key()));
                window.add_css_class(&format!("palette-{}", preferences.palette.key()));
                window.queue_draw();
            }
            if let Some(workspace) = self.workspace.upgrade() {
                workspace.queue_draw();
            }
            self.draw();
        }
        Ok(())
    }

    fn record_recent_path(&self, path: &Path) {
        let mut prefs = self.preferences.borrow().clone();
        prefs.record_recent(path);
        let _ = self.save_preferences(prefs);
    }

    fn sync_live_timer(self: &Rc<Self>) {
        let want_live = self.preview.get() == Some(Scenario::Live);
        if !want_live {
            self.stop_live_timer();
            return;
        }
        if self.live_timer.borrow().is_some() {
            return;
        }
        let first = self.live_collector.borrow_mut().sample();
        *self.live_snapshot.borrow_mut() = Some(first);
        self.draw();
        let edit = Rc::downgrade(self);
        let id = glib::timeout_add_seconds_local(1, move || {
            let Some(edit) = edit.upgrade() else {
                return glib::ControlFlow::Break;
            };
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

    fn stop_live_timer(&self) {
        if let Some(id) = self.live_timer.borrow_mut().take() {
            id.remove();
        }
    }

    fn save_as_project(&self, new_name: &str) -> Result<String, String> {
        self.cancel_drag();
        let result = self
            .project
            .borrow_mut()
            .save_as(&project::directory(), new_name);
        match result {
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
            Err(error) => Err(error.to_string()),
        }
    }

    fn install_and_test_python(self: &Rc<Self>) {
        let Some(root) = self.preferences.borrow().turing_python_path.clone() else {
            self.message(tr!(PythonMissingPath), true);
            return;
        };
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
        let staging = match tempfile::Builder::new()
            .prefix("turing-install-")
            .tempdir()
        {
            Ok(dir) => dir,
            Err(error) => {
                self.message(&tr!(ExportError, error = error), true);
                return;
            }
        };
        let staged_dir = match export::export(&theme, staging.path(), name.as_deref()) {
            Ok(dir) => dir,
            Err(error) => {
                self.message(&tr!(ExportError, error = error), true);
                return;
            }
        };
        let folder_name = staged_dir
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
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
            let result = gio::spawn_blocking(move || {
                python_bridge::run_install_and_test(request, staging)
            })
            .await
            .unwrap_or_else(|_| Err(LaunchError::simple(tr!(PythonElevationCancelled))));
            if let Some(editor) = editor.upgrade() {
                match result {
                    Ok(msg) => editor.message(&msg, false),
                    Err(err) => {
                        editor.message_with_details(&err.message, err.details.as_deref(), true)
                    }
                }
            }
        });
    }

    fn viewport(&self, widget: &impl IsA<gtk::Widget>) -> Viewport {
        self.zoom.get().viewport(
            Size::new(widget.width(), widget.height()),
            self.project.borrow().theme.profile.size(),
        )
    }

    fn message(&self, message: &str, error: bool) {
        self.message_with_details(message, None, error);
    }

    fn message_with_details(&self, message: &str, details: Option<&str>, error: bool) {
        if let Some(status) = self.status.upgrade() {
            set_status_with_tooltip(&status, message, details, error);
        }
    }

    fn draw(&self) {
        if let Some(area) = self.area.upgrade() {
            area.queue_draw();
        }
    }

    fn update_zoom_level(&self) {
        if let (Some(area), Some(label)) = (self.area.upgrade(), self.zoom_level.upgrade())
            && area.width() > 0
            && area.height() > 0
        {
            let percent = (self.viewport(&area).scale * 100.0).round() as u32;
            label.set_label(&tr!(ZoomPercent, percent = percent));
        }
    }

    fn set_zoom(&self, zoom: CanvasZoom) {
        self.zoom.set(zoom);
        self.update_zoom_level();
        self.draw();
    }

    fn scroll_zoom(&self, area: Size, cursor: Option<(f64, f64)>, delta: f64) {
        let center = (f64::from(area.width) / 2.0, f64::from(area.height) / 2.0);
        let screen = self.project.borrow().theme.profile.size();
        self.set_zoom(
            self.zoom
                .get()
                .scrolled(area, screen, cursor.unwrap_or(center), delta),
        );
    }

    fn set_space_held(&self, held: bool) {
        if self.space_held.replace(held) != held
            && self.drag.borrow().is_none()
            && let Some(area) = self.area.upgrade()
        {
            area.set_cursor_from_name((held && self.zoom.get().is_zoomed_in()).then_some("grab"));
        }
    }

    pub(super) fn update_save_state(&self) {
        let project = self.project.borrow();
        let dirty = project.is_dirty();
        let can_save = project.can_save();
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
        if let Some(label) = self.project_name.upgrade() {
            label.set_label(&display_name);
            label.set_tooltip_text(tooltip.as_deref());
        }
        if let Some(indicator) = self.modified_indicator.upgrade() {
            indicator.set_visible(dirty);
        }
        if let Some(window) = self.window.upgrade() {
            let window_title = if dirty {
                format!(
                    "{display_name} {} — Turing Screen Design",
                    tr!(ModifiedSuffix)
                )
            } else if has_name {
                format!("{display_name} — Turing Screen Design")
            } else {
                String::from("Turing Screen Design")
            };
            window.set_title(Some(&window_title));
        }
    }

    fn save_now(&self) -> bool {
        self.cancel_drag();
        let result = self.project.borrow_mut().save(&project::directory());
        match result {
            Ok(Some(saved)) => {
                let name = self.project.borrow().name().unwrap_or_else(|| {
                    saved
                        .path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
                let verb = if saved.copied {
                    tr!(CopySaved)
                } else {
                    tr!(Saved)
                };
                self.record_recent_path(&saved.path);
                self.update_save_state();
                self.message(&format!("{verb} · {name}"), false);
                true
            }
            Ok(None) => {
                self.update_save_state();
                true
            }
            Err(error) => {
                self.update_save_state();
                self.message(&tr!(SaveError, error = error), true);
                false
            }
        }
    }

    fn rename_project(&self, new_name: &str) -> Result<String, String> {
        self.cancel_drag();
        let result = self
            .project
            .borrow_mut()
            .rename(&project::directory(), new_name);
        match result {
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
            Err(error) => Err(
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::InvalidData | std::io::ErrorKind::AlreadyExists
                ) {
                    error.to_string()
                } else {
                    tr!(RenameError, error = error)
                },
            ),
        }
    }

    fn exit_preview(&self) {
        self.stop_live_timer();
        if let Some(button) = self.preview_button.upgrade()
            && button.is_active()
        {
            button.set_active(false);
        }
    }

    fn open_path(self: &Rc<Self>, path: &Path) -> Result<String, String> {
        if project::is_project(path) {
            self.switch_project(Some(path))
        } else {
            self.import_theme(path)
        }
    }

    fn switch_project(self: &Rc<Self>, path: Option<&Path>) -> Result<String, String> {
        self.cancel_drag();
        let project = match path {
            Some(path) => Project::open(path).map_err(|error| tr!(OpenError, error = error))?,
            None => Project::new(self.preferences.borrow().profile),
        };
        let detached = path.is_some() && project.path().is_none();
        if let Some(saved_path) = project.path() {
            self.record_recent_path(saved_path);
        }
        let message = if detached {
            tr!(ThemeImported)
        } else if path.is_some() {
            tr!(ProjectOpened)
        } else {
            ""
        };
        self.show_project(project);
        Ok(message.into())
    }

    fn import_theme(self: &Rc<Self>, path: &Path) -> Result<String, String> {
        let imported = theme_import::load(path)?;
        self.cancel_drag();
        let project = Project::from_imported(imported.theme, imported.name);
        self.show_project(project);
        Ok(if imported.skipped == 0 {
            tr!(ThemeImported).into()
        } else {
            tr!(ThemeImportedSkipped, count = imported.skipped)
        })
    }

    fn export_to(self: &Rc<Self>, path: &Path) -> Result<String, String> {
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

    fn load_image_layer(self: &Rc<Self>, path: &Path, center: Option<Point>) -> Result<String, String> {
        self.cancel_drag();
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

    fn show_project(self: &Rc<Self>, project: Project) {
        *self.project.borrow_mut() = project;
        self.selection.borrow_mut().clear();
        self.layers.reset_collapsed();
        self.temporary_aspect_lock.set(true);
        self.zoom.set(CanvasZoom::default());
        self.exit_preview();
        self.refresh();
    }

    fn undo(self: &Rc<Self>) {
        self.apply_history_step(true);
    }

    fn redo(self: &Rc<Self>) {
        self.apply_history_step(false);
    }

    fn apply_history_step(self: &Rc<Self>, is_undo: bool) {
        self.cancel_drag();
        let mut project = self.project.borrow_mut();
        let profile = project.theme.profile;
        let changed = if is_undo {
            project.undo()
        } else {
            project.redo()
        };
        if !changed {
            return;
        }
        if project.theme.profile != profile {
            self.zoom.set(CanvasZoom::default());
        }
        let mut selected = self.selection.borrow_mut();
        let mut restored = Vec::new();
        let mut seen = HashSet::new();
        for &element in selected.iter().rev() {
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
        if *selected != restored {
            self.temporary_aspect_lock.set(true);
        }
        *selected = restored;
        drop(selected);
        drop(project);
        self.refresh();
        self.update_save_state();
        self.message(if is_undo { tr!(ChangeUndone) } else { tr!(Redo) }, false);
    }

    fn copy_selection(&self) {
        let selected = self.selection.borrow();
        let items = self.project.borrow().theme.extract_items(&selected);
        if items.is_empty() {
            return;
        }
        if let Ok(encoded) = project::encode_clipboard_items(&items)
            && let Some(display) = gdk::Display::default()
        {
            display.clipboard().set_text(&encoded);
        }
        *self.clipboard_items.borrow_mut() = items;
        self.message(tr!(CopiedSelection), false);
    }

    fn cut_selection(self: &Rc<Self>) {
        self.copy_selection();
        let selected = self.selection.borrow().clone();
        if !selected.is_empty() {
            self.remove_elements(&selected);
        }
    }

    fn paste_clipboard(self: &Rc<Self>) {
        if self.preview.get().is_some() {
            return;
        }
        let editor = Rc::clone(self);
        if let Some(display) = gdk::Display::default() {
            display.clipboard().read_text_async(
                gio::Cancellable::NONE,
                move |result| {
                    let items = result
                        .ok()
                        .flatten()
                        .and_then(|text| project::decode_clipboard_items(text.as_str()).ok())
                        .filter(|items| !items.is_empty())
                        .unwrap_or_else(|| editor.clipboard_items.borrow().clone());
                    if items.is_empty() {
                        return;
                    }
                    let mut pasted = Vec::new();
                    editor.project.borrow_mut().change(|theme| {
                        pasted = theme.paste_items(&items, Point { x: 12, y: 12 });
                    });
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

    fn copy_style(&self) {
        let selected = self.selection.borrow();
        let project = self.project.borrow();
        let snapshot = inspected_blocks(&project.theme, &selected)
            .last()
            .and_then(|&element| project.theme.item(element))
            .map(Item::style_snapshot);
        if let Some(snapshot) = snapshot {
            *self.clipboard_style.borrow_mut() = Some(snapshot);
            self.message(tr!(CopiedStyle), false);
        }
    }

    fn paste_style(self: &Rc<Self>) {
        if self.preview.get().is_some() {
            return;
        }
        let Some(snapshot) = self.clipboard_style.borrow().clone() else {
            self.message(tr!(NoStyleCopied), true);
            return;
        };
        let selected = self.selection.borrow().clone();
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

    fn toggle_layer_visible(self: &Rc<Self>, layer: Layer) {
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

    fn toggle_layer_locked(self: &Rc<Self>, layer: Layer) {
        if self.preview.get().is_some() {
            return;
        }
        self.cancel_drag();
        let target = !self.project.borrow().theme.is_layer_locked(layer);
        self.project.borrow_mut().change(|theme| {
            theme.set_layer_locked(layer, target);
        });
        if target {
            let mut selected = self.selection.borrow_mut();
            let theme = &self.project.borrow().theme;
            selected.retain(|&el| !theme.is_element_locked(el));
        }
        self.refresh();
        self.update_save_state();
    }

    fn cancel_drag(&self) {
        self.marquee.set(None);
        if self.pan.take().is_some()
            && let Some(area) = self.area.upgrade()
        {
            area.set_cursor_from_name(None);
        }
        if let Some(drag) = self.drag.borrow_mut().take() {
            if let DragKind::MoveResize { before, .. } = drag.kind {
                self.project.borrow_mut().theme = *before;
            }
            self.guides.set(Guides::default());
            if let Some(area) = self.area.upgrade() {
                area.set_cursor_from_name(None);
            }
            self.update_selection();
        }
    }

    fn change_profile(self: &Rc<Self>, profile: Profile) {
        if self.project.borrow().theme.profile == profile {
            return;
        }
        self.cancel_drag();
        self.project
            .borrow_mut()
            .change(|theme| theme.change_profile(profile));
        self.zoom.set(CanvasZoom::default());
        self.refresh();
        self.update_save_state();
    }

    fn refresh(self: &Rc<Self>) {
        let project = self.project.borrow();
        let theme = &project.theme;
        let current = theme.profile;
        let size = current.size();
        if let Some(profile) = self.profile.upgrade() {
            profile.set_label(&format!("{} × {} px", size.width, size.height));
            let visible = theme.profile.visible_size();
            let detail = (visible != size)
                .then(|| tr!(VisibleArea, width = visible.width, height = visible.height));
            profile.set_tooltip_text(detail.as_deref());
        }
        if let Some(empty) = self.empty.upgrade() {
            empty.set_visible(self.preview.get().is_none() && theme.is_empty());
        }
        self.layers.refresh(self, theme);
        self.blocks.update_palette(theme, self);
        drop(project);
        let screen_index = current.screen().index();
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

    fn select(&self, selection: Option<Element>) {
        self.temporary_aspect_lock.set(true);
        *self.selection.borrow_mut() = selection.map_or_else(Vec::new, |element| {
            self.project.borrow().theme.selection_unit(element)
        });
        self.update_selection();
    }

    fn toggle_selection(&self, element: Element) {
        if element == Element::Background {
            self.select(Some(element));
            return;
        }
        let unit = self.project.borrow().theme.selection_unit(element);
        let mut selected = self.selection.borrow_mut();
        selected.retain(|&selected| selected != Element::Background);
        if selected.contains(&element) {
            selected.retain(|member| !unit.contains(member));
        } else {
            selected.extend(unit);
        }
        self.temporary_aspect_lock.set(true);
        drop(selected);
        self.update_selection();
    }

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
        self.distribute_action
            .set_enabled(editing && selected.len() >= 3);
        self.group_action
            .set_enabled(editing && multiple && !single_group);
        self.ungroup_action.set_enabled(
            editing
                && selected
                    .iter()
                    .any(|&element| theme.group_of(element).is_some()),
        );
        if let Some(hint) = self.selection_hint.upgrade() {
            let reference = selected
                .last()
                .and_then(|element| theme.items.iter().find(|item| item.element() == *element));
            if multiple && let Some(reference) = reference {
                let text = if single_group {
                    tr!(
                        GroupStatus,
                        count = selected.len(),
                        item = reference.layer_name()
                    )
                } else {
                    tr!(
                        SelectionStatus,
                        count = selected.len(),
                        item = reference.layer_name()
                    )
                };
                hint.set_label(&text);
                hint.set_tooltip_text(Some(&text));
            } else {
                hint.set_label(tr!(MultiSelection));
                hint.set_tooltip_text(None);
            }
        }
        self.update_geometry(theme, &selected);
        self.blocks.update(theme, &inspected_blocks(theme, &selected));
        self.checks.update(theme);
        self.draw();
    }

    fn set_draw_color(self: &Rc<Self>, color: Color) {
        self.draw_color.set(color);
        if self.preview.get().is_some() {
            return;
        }
        let selected: Vec<Element> = self
            .selection
            .borrow()
            .iter()
            .copied()
            .filter(|element| matches!(element, Element::Item(_)))
            .collect();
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
            Ok(()) => {
                self.refresh();
                self.update_save_state();
                self.message("", false);
            }
            Err(error) => {
                self.update_selection();
                self.message(&error, true);
            }
        }
    }

    fn set_draw_filled(self: &Rc<Self>, filled: bool) {
        self.draw_filled.set(filled);
        if self.preview.get().is_some() {
            return;
        }
        let selected: Vec<Element> = {
            let project = self.project.borrow();
            self.selection
                .borrow()
                .iter()
                .copied()
                .filter(|&element| {
                    project
                        .theme
                        .item(element)
                        .is_some_and(Item::has_shape_fill)
                })
                .collect()
        };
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
            Ok(()) => {
                self.refresh();
                self.update_save_state();
                self.message("", false);
            }
            Err(error) => {
                self.update_selection();
                self.message(&error, true);
            }
        }
    }

    fn set_draw_line_width(self: &Rc<Self>, width: i32) {
        let width = width.clamp(1, MAX_SHAPE_LINE_WIDTH);
        self.draw_line_width.set(width);
        if self.preview.get().is_some() {
            return;
        }
        let selected: Vec<Element> = {
            let project = self.project.borrow();
            self.selection
                .borrow()
                .iter()
                .copied()
                .filter(|&element| {
                    project
                        .theme
                        .item(element)
                        .is_some_and(|item| matches!(item.content, Content::Shape(..)))
                })
                .collect()
        };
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
            Ok(()) => {
                self.refresh();
                self.update_save_state();
                self.message("", false);
            }
            Err(error) => {
                self.update_selection();
                self.message(&error, true);
            }
        }
    }

    fn set_draw_alpha(self: &Rc<Self>, alpha: u8) {
        self.draw_alpha.set(alpha);
        if self.preview.get().is_some() {
            return;
        }
        self.edit_blocks(|theme, element| theme.set_shape_alpha(element, alpha));
    }

    fn set_draw_corner_radius(self: &Rc<Self>, radius: i32) {
        let radius = radius.clamp(0, MAX_CORNER_RADIUS);
        self.draw_corner_radius.set(radius);
        if self.preview.get().is_some() {
            return;
        }
        self.edit_blocks(|theme, element| theme.set_shape_corner_radius(element, radius));
    }

    fn edit_blocks(
        self: &Rc<Self>,
        mut change: impl FnMut(&mut Theme, Element) -> Result<(), String>,
    ) {
        if self.blocks.syncing.get() || self.preview.get().is_some() {
            return;
        }
        self.cancel_drag();
        let result = {
            let mut project = self.project.borrow_mut();
            let elements: Vec<_> = inspected_blocks(&project.theme, &self.selection.borrow())
                .into_iter()
                .filter(|&el| !project.theme.is_element_locked(el))
                .collect();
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
            Ok(()) => {
                self.refresh();
                self.update_save_state();
                self.message("", false);
            }
            Err(error) => {
                self.update_selection();
                self.message(&error, true);
            }
        }
    }

    fn select_issue(&self, index: usize) {
        let Some(elements) = self
            .checks
            .issues
            .borrow()
            .get(index)
            .map(|issue| issue.elements.clone())
        else {
            return;
        };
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
        self.temporary_aspect_lock.set(true);
        *self.selection.borrow_mut() = elements;
        self.checks.button.popdown();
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
            if span_x > width || span_y > height {
                self.set_zoom(CanvasZoom::default());
            } else if left < 0.0 || top < 0.0 || left + span_x > width || top + span_y > height {
                self.set_zoom(self.zoom.get().centered(screen, bounds.center()));
            }
            area.grab_focus();
        }
        self.update_selection();
    }

    fn update_geometry(&self, theme: &Theme, selected: &[Element]) {
        let bounds = theme.selection_bounds(selected);
        self.syncing_geometry.set(true);
        for ((field, _, _), reference) in GEOMETRY_FIELDS.into_iter().zip(&self.geometry) {
            if let Some(entry) = reference.upgrade() {
                let text = bounds.map_or_else(String::new, |rect| field.value(rect).to_string());
                if entry.text() != text {
                    entry.set_text(&text);
                }
                entry.set_sensitive(bounds.is_some());
            }
        }
        if let Some(toggle) = self.aspect_lock.upgrade() {
            let locked = bounds.is_some() && self.aspect_locked(theme, selected);
            toggle.set_active(locked);
            toggle.set_sensitive(bounds.is_some());
            toggle.set_tooltip_text(Some(if locked {
                tr!(UnlockAspect)
            } else {
                tr!(LockAspect)
            }));
        }
        self.syncing_geometry.set(false);
    }

    fn aspect_locked(&self, theme: &Theme, selection: &[Element]) -> bool {
        theme
            .aspect_lock(selection)
            .unwrap_or_else(|| self.temporary_aspect_lock.get())
    }

    fn set_aspect_lock(self: &Rc<Self>, locked: bool) {
        if self.syncing_geometry.get() {
            return;
        }
        self.cancel_drag();
        let selection = self.selection.borrow();
        let mut project = self.project.borrow_mut();
        let saved_in_project = project.theme.aspect_lock(&selection).is_some();
        if saved_in_project {
            project.change(|theme| theme.set_aspect_lock(&selection, locked));
        } else {
            self.temporary_aspect_lock.set(locked);
        }
        drop(project);
        drop(selection);
        self.update_selection();
        if saved_in_project {
            self.update_save_state();
        }
    }

    fn commit_geometry(self: &Rc<Self>, entry: &gtk::Entry, field: GeometryField) {
        if self.syncing_geometry.get() || !entry.is_sensitive() {
            return;
        }
        let bounds = self
            .project
            .borrow()
            .theme
            .selection_bounds(&self.selection.borrow());
        let Some(bounds) = bounds else {
            return;
        };
        let text = entry.text();
        let Ok(value) = text.trim().parse::<i32>() else {
            self.update_selection();
            self.message(tr!(EnterPixelInteger), true);
            return;
        };
        if value == field.value(bounds) {
            let canonical = value.to_string();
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
            Ok(()) => {
                self.update_save_state();
                self.message("", false);
            }
            Err(error) => self.message(error, true),
        }
    }

    fn apply_object_command(self: &Rc<Self>, command: ObjectCommand) {
        self.cancel_drag();
        let result = self.project.borrow_mut().edit(|theme| {
            let selected = self.selection.borrow();
            match command {
                ObjectCommand::Arrange(operation) => theme.arrange(&selected, operation),
                ObjectCommand::Distribute(axis) => theme.distribute(&selected, axis),
                ObjectCommand::Group => theme.group_selection(&selected),
                ObjectCommand::Ungroup => {
                    theme.ungroup_selection(&selected);
                    Ok(())
                }
            }
        });
        match result {
            Ok(()) => {
                if matches!(command, ObjectCommand::Group | ObjectCommand::Ungroup) {
                    self.refresh();
                    if let Some(area) = self.area.upgrade() {
                        area.grab_focus();
                    }
                } else {
                    self.update_selection();
                }
                self.update_save_state();
                self.message("", false);
            }
            Err(error) => self.message(error, true),
        }
    }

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
        self.temporary_aspect_lock.set(true);
        self.refresh();
        self.update_save_state();
        self.message(
            if elements.len() == 1 {
                tr!(LayerDeleted)
            } else {
                tr!(SelectionDeleted)
            },
            false,
        );
    }

    fn move_layer(self: &Rc<Self>, source: Layer, destination: LayerDrop) -> bool {
        self.cancel_drag();
        let selection = self.project.borrow_mut().edit(|theme| {
            if !theme.move_layer(source, destination) {
                return Err(());
            }
            let reference = theme.layer_reference(source).ok_or(())?;
            Ok((theme.selection_unit(reference), theme.group_of(reference)))
        });
        let Ok((selection, group)) = selection else {
            return false;
        };
        if matches!(source, Layer::Item(_))
            && let Some(group) = group
        {
            self.layers.set_collapsed(group, false);
        }
        self.temporary_aspect_lock.set(true);
        *self.selection.borrow_mut() = selection;
        self.refresh();
        self.update_save_state();
        self.message("", false);
        true
    }

    fn duplicate_selection(self: &Rc<Self>) {
        let result = self
            .project
            .borrow_mut()
            .edit(|theme| theme.duplicate_selection(&self.selection.borrow()));
        match result {
            Ok(copies) => {
                *self.selection.borrow_mut() = copies;
                self.refresh();
                self.update_save_state();
                self.message(tr!(SelectionDuplicated), false);
            }
            Err(error) => self.message(error, true),
        }
    }

    fn insert_tile(self: &Rc<Self>, tile: Tile, point: Point, inside: bool) -> bool {
        if self.preview.get().is_some() {
            return false;
        }
        match self.place_tile(tile, point, inside) {
            Ok(selection) => {
                self.select(selection);
                self.refresh();
                if let Some(area) = self.area.upgrade() {
                    area.grab_focus();
                }
                self.update_save_state();
                self.message("", false);
                true
            }
            Err(error) => {
                self.message(&error, true);
                false
            }
        }
    }

    fn place_tile(
        &self,
        tile: Tile,
        point: Point,
        inside: bool,
    ) -> Result<Option<Element>, String> {
        if !inside {
            return Err(tr!(DropInside).into());
        }
        self.cancel_drag();
        let prefs = self.preferences.borrow().clone();
        let placed = self.project.borrow_mut().edit(|theme| match tile {
            Tile::Metric(metric) => {
                let count = theme.items.len();
                let element = theme.place_metric(metric, point);
                if theme.items.len() > count {
                    theme.apply_defaults(element, prefs.font, prefs.font_size, prefs.color);
                }
                Ok(element)
            }
            Tile::CustomMetric => {
                let element = theme.place_custom_metric(CustomSensor::default(), point);
                theme.apply_defaults(element, prefs.font, prefs.font_size, prefs.color);
                Ok(element)
            }
            Tile::Label => {
                let element = theme.place_label(tr!(Label).into(), point);
                theme.apply_defaults(element, prefs.font, prefs.font_size, prefs.color);
                Ok(element)
            }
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
            Tile::Color(color) => {
                let selected = theme.element_at(point).ok_or(tr!(DropColor))?;
                theme.apply_color(selected, color)?;
                Ok(selected)
            }
            Tile::Layer(_) => Err(tr!(DropLayerInList).to_owned()),
        })?;
        Ok(Some(placed))
    }
}

fn inspected_blocks(_theme: &Theme, selected: &[Element]) -> Vec<Element> {
    selected
        .iter()
        .copied()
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
    fn new() -> Self {
        let button = gtk::MenuButton::new();
        button.add_css_class("theme-checks");
        button.set_tooltip_text(Some(tr!(ThemeChecks)));
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .build();
        list.add_css_class("theme-check-list");
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .max_content_height(270)
            .propagate_natural_height(true)
            .child(&list)
            .build();
        let contents = gtk::Box::new(gtk::Orientation::Vertical, 6);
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

    fn update(&self, theme: &Theme) {
        let issues: Vec<_> = export::issues(theme).collect();
        if self.button.child().is_some() && *self.issues.borrow() == issues {
            return;
        }

        let (glyph, caption) = match issues.len() {
            0 => (Icon::Check, tr!(ChecksReady).to_owned()),
            _ if theme.is_empty() => (Icon::Warning, tr!(ChecksEmpty).to_owned()),
            1 => (Icon::Warning, tr!(ChecksOne).to_owned()),
            count => (Icon::Warning, tr!(ChecksCount, count = count)),
        };
        let content = graphic_label(glyph, &caption, true);
        if !issues.is_empty() {
            content.add_css_class("status-error");
        }
        self.button.set_child(Some(&content));

        while let Some(row) = self.list.row_at_index(0) {
            self.list.remove(&row);
        }
        if issues.is_empty() {
            self.add_message(tr!(ChecksReadyDetail), false);
        }
        for issue in &issues {
            self.add_message(&issue.message, !issue.elements.is_empty());
        }
        self.affected.replace(
            issues
                .iter()
                .flat_map(|issue| issue.elements.iter().copied())
                .collect(),
        );
        self.issues.replace(issues);
    }

    fn add_message(&self, message: &str, selectable: bool) {
        let text = wrapping_label(message, "check-message");
        text.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        text.set_max_width_chars(40);
        let row = gtk::ListBoxRow::builder()
            .activatable(selectable)
            .focusable(selectable)
            .selectable(false)
            .child(&text)
            .build();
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
    fn new() -> Self {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 6);
        panel.append(&section_heading(Icon::Settings, tr!(BlockSettings)));
        let hint = wrapping_label(tr!(BlockSettingsHint), "secondary");
        panel.append(&hint);
        let name = label("", "section-title");
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        panel.append(&name);

        let text_row = gtk::Box::new(gtk::Orientation::Vertical, 3);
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

        let font_size = gtk::SpinButton::with_range(1.0, 128.0, 1.0);
        font_size.set_width_chars(3);
        let font_size_row = Self::field_row(tr!(BlockFontSize), &font_size);
        panel.append(&font_size_row);

        let horizontal_anchor = gtk::DropDown::from_strings(&TextAlign::ALL.map(TextAlign::label));
        horizontal_anchor.set_hexpand(true);
        let vertical_anchor =
            gtk::DropDown::from_strings(&VerticalAlign::ALL.map(VerticalAlign::label));
        vertical_anchor.set_hexpand(true);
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
        palette_row.set_visible(false);
        panel.append(&palette_row);

        let shape_filled = gtk::CheckButton::with_label(tr!(ShapeFilled));
        panel.append(&shape_filled);
        let line_width = gtk::SpinButton::with_range(1.0, f64::from(MAX_SHAPE_LINE_WIDTH), 1.0);
        line_width.set_width_chars(3);
        let line_width_row = Self::field_row(tr!(ShapeLineWidth), &line_width);
        panel.append(&line_width_row);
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
        let min_size = gtk::SpinButton::with_range(0.0, 64.0, 1.0);
        min_size.set_width_chars(3);
        let min_size_row = Self::field_row(tr!(MinTextSize), &min_size);
        advanced_body.append(&min_size_row);
        let interval = gtk::SpinButton::with_range(1.0, 3600.0, 1.0);
        interval.set_width_chars(4);
        let interval_row = Self::field_row(tr!(IntervalSeconds), &interval);
        advanced_body.append(&interval_row);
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

    fn field_row(caption: &str, input: &impl IsA<gtk::Widget>) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let caption = label(caption, "secondary");
        caption.set_hexpand(true);
        caption.set_mnemonic_widget(Some(input));
        row.append(&caption);
        row.append(input);
        row
    }

    fn connect(&self, editor: &Rc<Editor>) {
        let edit = Rc::downgrade(editor);
        self.entry.connect_activate(move |entry| {
            if let Some(editor) = edit.upgrade() {
                editor.edit_blocks(|theme, element| theme.set_label_text(element, &entry.text()));
            }
        });
        let focus = gtk::EventControllerFocus::new();
        let edit = Rc::downgrade(editor);
        let entry = self.entry.downgrade();
        focus.connect_leave(move |_| {
            let (Some(editor), Some(entry)) = (edit.upgrade(), entry.upgrade()) else {
                return;
            };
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
                        Content::Label(current) => current.as_str() != text.as_str(),
                        Content::Metric(..)
                        | Content::CustomMetric(_)
                        | Content::Shape(..)
                        | Content::Image { .. } => false,
                    })
            };
            if changed {
                editor.edit_blocks(|theme, element| theme.set_label_text(element, &text));
            }
        });
        self.entry.add_controller(focus);
        let keys = gtk::EventControllerKey::new();
        let edit = Rc::downgrade(editor);
        keys.connect_key_pressed(move |_, key, _, _| {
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
            if let Some(entry) = entry.upgrade() {
                entry.emit_activate();
            }
        });
        let edit = Rc::downgrade(editor);
        self.custom_name.connect_activate(move |entry| {
            if let Some(editor) = edit.upgrade() {
                let text = entry.text();
                editor.edit_blocks(|theme, element| theme.set_custom_sensor_name(element, &text));
            }
        });
        let edit = Rc::downgrade(editor);
        self.custom_sample.connect_activate(move |entry| {
            if let Some(editor) = edit.upgrade() {
                let text = entry.text();
                editor.edit_blocks(|theme, element| theme.set_custom_sensor_sample(element, &text));
            }
        });
        let edit = Rc::downgrade(editor);
        self.custom_style.connect_selected_notify(move |picker| {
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
            if let Some(editor) = edit.upgrade()
                && let Some(metric) = editor.blocks.metric.get()
                && let Some(style) = compatible_styles(metric).nth(picker.selected() as usize)
            {
                editor.edit_blocks(|theme, element| theme.apply_presentation(element, style));
            }
        });
        let edit = Rc::downgrade(editor);
        self.fonts.connect_selected_notify(move |picker| {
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
            let Some(editor) = edit.upgrade() else {
                return;
            };
            if editor.blocks.syncing.get() {
                return;
            }
            let size = spin.value_as_int().clamp(1, 128);
            editor.edit_blocks(|theme, element| theme.set_font_size(element, Some(size)));
        });
        let edit = Rc::downgrade(editor);
        self.horizontal_anchor.connect_selected_notify(move |picker| {
            if let Some(editor) = edit.upgrade()
                && let Some(&align) = TextAlign::ALL.get(picker.selected() as usize)
            {
                editor.edit_blocks(|theme, element| theme.set_alignment(element, align));
            }
        });
        let edit = Rc::downgrade(editor);
        self.vertical_anchor.connect_selected_notify(move |picker| {
            if let Some(editor) = edit.upgrade()
                && let Some(&align) = VerticalAlign::ALL.get(picker.selected() as usize)
            {
                editor.edit_blocks(|theme, element| theme.set_vertical_alignment(element, align));
            }
        });
        let edit = Rc::downgrade(editor);
        self.color.connect_color_set(move |button| {
            if let Some(editor) = edit.upgrade() {
                let color = rgba_to_color(&button.rgba());
                editor.edit_blocks(|theme, element| theme.apply_color(element, color));
            }
        });
        let edit = Rc::downgrade(editor);
        self.eyedropper.connect_toggled(move |button| {
            if let Some(editor) = edit.upgrade() {
                let active = button.is_active();
                editor.eyedropper_active.set(active);
                if let Some(area) = editor.area.upgrade() {
                    area.set_cursor_from_name(active.then_some("crosshair"));
                }
                if active {
                    editor.message(tr!(EyedropperHelp), false);
                }
            }
        });
        let edit = Rc::downgrade(editor);
        self.shape_filled.connect_toggled(move |button| {
            if let Some(editor) = edit.upgrade() {
                editor.edit_blocks(|theme, element| {
                    theme.set_shape_filled(element, button.is_active())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.line_width.connect_value_changed(move |spin| {
            let Some(editor) = edit.upgrade() else {
                return;
            };
            if editor.blocks.syncing.get() {
                return;
            }
            let width = spin.value_as_int().clamp(1, MAX_SHAPE_LINE_WIDTH);
            editor.edit_blocks(|theme, element| theme.set_shape_line_width(element, width));
        });
        let edit = Rc::downgrade(editor);
        self.opacity.connect_value_changed(move |spin| {
            if let Some(editor) = edit.upgrade() {
                if editor.blocks.syncing.get() {
                    return;
                }
                let alpha = (spin.value().clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8;
                editor.edit_blocks(|theme, element| {
                    let is_image = theme
                        .item(element)
                        .is_some_and(|i| matches!(i.content, Content::Image { .. }));
                    if is_image {
                        theme.set_image_opacity(element, alpha)
                    } else {
                        theme.set_shape_alpha(element, alpha)
                    }
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.corner_radius.connect_value_changed(move |spin| {
            if let Some(editor) = edit.upgrade() {
                if editor.blocks.syncing.get() {
                    return;
                }
                let radius = spin.value_as_int().clamp(0, MAX_CORNER_RADIUS);
                editor.edit_blocks(|theme, element| theme.set_shape_corner_radius(element, radius));
            }
        });
        let edit = Rc::downgrade(editor);
        self.show_background.connect_toggled(move |button| {
            if let Some(editor) = edit.upgrade() {
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.show_background = button.is_active();
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.show_metric_label.connect_toggled(move |button| {
            if let Some(editor) = edit.upgrade() {
                editor.edit_blocks(|theme, element| {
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
            if let Some(editor) = edit.upgrade() {
                let show = button.is_active();
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.options.show_unit = Some(show);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.min_size.connect_value_changed(move |spin| {
            if let Some(editor) = edit.upgrade() {
                let val = spin.value_as_int().clamp(0, 64);
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.options.min_size = (val > 0).then_some(val);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.interval.connect_value_changed(move |spin| {
            if let Some(editor) = edit.upgrade() {
                let val = spin.value_as_int().clamp(1, 3600);
                editor.edit_blocks(|theme, element| {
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
                if let Some(editor) = edit.upgrade() {
                    let min = editor.blocks.range_min.value();
                    let max = editor.blocks.range_max.value();
                    if max > min && (max - min).is_finite() {
                        editor.edit_blocks(|theme, element| {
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
            if let Some(editor) = edit.upgrade() {
                let text = entry.text().trim().to_owned();
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.options.metric_label_text = (!text.is_empty()).then(|| text.clone());
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.metric_label_color.connect_color_set(move |btn| {
            if let Some(editor) = edit.upgrade() {
                let c = rgba_to_color(&btn.rgba());
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.options.metric_label_color = Some(c);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.block_bg_color.connect_color_set(move |btn| {
            if let Some(editor) = edit.upgrade() {
                let c = rgba_to_color(&btn.rgba());
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.options.block_background_color = Some(c);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.format_entry.connect_activate(move |entry| {
            if let Some(editor) = edit.upgrade() {
                let text = entry.text().trim().to_owned();
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.options.format = (!text.is_empty()).then(|| text.clone());
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.bar_outline.connect_toggled(move |btn| {
            if let Some(editor) = edit.upgrade() {
                let active = btn.is_active();
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.options.bar_outline = active;
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.bar_reverse.connect_toggled(move |btn| {
            if let Some(editor) = edit.upgrade() {
                let active = btn.is_active();
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.options.reverse_direction = Some(active);
                    }
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.bar_track_color.connect_color_set(move |btn| {
            if let Some(editor) = edit.upgrade() {
                let c = rgba_to_color(&btn.rgba());
                editor.edit_blocks(|theme, element| {
                    if let Some(item) = theme.item_mut(element) {
                        item.options.bar_track_color = Some(c);
                    }
                    Ok(())
                });
            }
        });
        for (btn, start, end) in [
            (&self.radial_preset_360, 270, 269),
            (&self.radial_preset_270, 135, 45),
            (&self.radial_preset_180, 180, 0),
        ] {
            let edit = Rc::downgrade(editor);
            btn.connect_clicked(move |_| {
                if let Some(editor) = edit.upgrade() {
                    editor.edit_blocks(|theme, element| {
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
            let start = b.radial_start.value_as_int().clamp(0, 360);
            let end = b.radial_end.value_as_int().clamp(0, 360);
            let width = b.radial_width.value_as_int().clamp(1, 64);
            let angle_steps = b.radial_angle_steps.value_as_int().clamp(1, 120);
            let angle_sep = b.radial_angle_sep.value_as_int().clamp(0, 90);
            let clockwise = b.radial_clockwise.is_active();
            let bar_decoration = if b.radial_rounded_caps.is_active() {
                RadialDecoration::Ellipse
            } else {
                RadialDecoration::None
            };
            let show_text = b.radial_show_text.is_active();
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
                        custom_bbox: if bbox_raw.trim().is_empty() {
                            None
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
                if let Some(editor) = edit.upgrade() {
                    apply_radial(&editor);
                }
            });
        }
        let edit = Rc::downgrade(editor);
        self.radial_custom_bbox.connect_activate(move |_| {
            if let Some(editor) = edit.upgrade() {
                apply_radial(&editor);
            }
        });
        for color_btn in [&self.radial_font_color, &self.radial_track_color] {
            let edit = Rc::downgrade(editor);
            color_btn.connect_color_set(move |_| {
                if let Some(editor) = edit.upgrade() {
                    apply_radial(&editor);
                }
            });
        }
        let apply_history = |editor: &Rc<Editor>| {
            let b = &editor.blocks;
            let length = b.history_length.value_as_int().clamp(2, 10_000);
            let autoscale = b.history_autoscale.is_active();
            let line_width = b.history_line_width.value_as_int().clamp(1, 128);
            let axis_color = b
                .history_show_axes
                .is_active()
                .then(|| rgba_to_color(&b.history_axis_color.rgba()));
            editor.edit_blocks(|theme, element| {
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
                if let Some(editor) = edit.upgrade() {
                    apply_history(&editor);
                }
            });
        }
        for check in [&self.history_autoscale, &self.history_show_axes] {
            let edit = Rc::downgrade(editor);
            check.connect_toggled(move |_| {
                if let Some(editor) = edit.upgrade() {
                    apply_history(&editor);
                }
            });
        }
        {
            let edit = Rc::downgrade(editor);
            self.history_axis_color.connect_color_set(move |_| {
                if let Some(editor) = edit.upgrade() {
                    apply_history(&editor);
                }
            });
        }
        self.sync_palette_hook(editor);
    }

    fn sync_palette_hook(&self, editor: &Rc<Editor>) {
        // Store editor reference implicitly via swatch button rebuild in update_palette.
        let _ = editor;
    }

    fn update_palette(&self, theme: &Theme, editor: &Rc<Editor>) {
        let key = theme
            .background
            .as_ref()
            .map(|bg| bg.image.as_ptr() as usize);
        if *self.palette_key.borrow() == key {
            return;
        }
        *self.palette_key.borrow_mut() = key;
        while let Some(child) = self.palette_swatches.first_child() {
            self.palette_swatches.remove(&child);
        }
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
                if let Some(editor) = edit.upgrade() {
                    if editor.selection.borrow().is_empty() {
                        editor.set_draw_color(color);
                    } else {
                        editor.edit_blocks(|theme, element| theme.apply_color(element, color));
                    }
                }
            });
            self.palette_swatches.append(&swatch);
        }
    }

    fn update(&self, theme: &Theme, elements: &[Element]) {
        self.syncing.set(true);
        let items: Vec<&Item> = elements
            .iter()
            .filter_map(|&el| theme.item(el))
            .collect();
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
        let metric = if let Some(Content::Metric(metric, _)) = content {
            Some(*metric)
        } else {
            None
        };
        let shape = if let Some(Content::Shape(shape, _)) = content {
            Some(*shape)
        } else {
            None
        };
        self.style_row.set_visible(metric.is_some());
        self.name.set_visible(multi || metric.is_some() || shape.is_some());
        if multi {
            self.name
                .set_label(&tr!(MultipleBlocksSelected, count = items.len()));
        }
        let previous = self.metric.replace(metric);
        match content {
            Some(Content::Label(text)) => {
                if self.entry.text() != text.as_str() {
                    self.entry.set_text(text);
                }
            }
            Some(Content::Metric(metric, style)) => {
                self.name.set_label(metric.label());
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
            Some(Content::Shape(shape, style)) => {
                self.name.set_label(shape.label());
                self.shape_filled.set_active(style.filled);
                self.line_width
                    .set_value(f64::from(style.line_width.clamp(1, MAX_SHAPE_LINE_WIDTH)));
                self.opacity
                    .set_value((f64::from(style.alpha) / 255.0 * 100.0).round());
                self.corner_radius
                    .set_value(f64::from(style.corner_radius.clamp(0, MAX_CORNER_RADIUS)));
            }
            Some(Content::Image { opacity, .. }) => {
                self.name.set_label(tr!(ImageLayer));
                self.opacity
                    .set_value((f64::from(*opacity) / 255.0 * 100.0).round());
            }
            Some(Content::CustomMetric(sensor)) => {
                self.name.set_label(&sensor.name);
                if self.custom_name.text() != sensor.name.as_str() {
                    self.custom_name.set_text(&sensor.name);
                }
                if self.custom_sample.text() != sensor.sample.as_str() {
                    self.custom_sample.set_text(&sensor.sample);
                }
                if let Some(idx) = Presentation::ALL
                    .iter()
                    .position(|&p| p == sensor.presentation)
                {
                    self.custom_style.set_selected(idx as u32);
                }
            }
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
                    desired_paths.push(current_font.to_owned());
                    desired_paths.len() - 1
                });
            if *self.font_paths.borrow() != desired_paths {
                let mut labels: Vec<&str> = theme::FONTS.iter().map(|font| font.label).collect();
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
            self.font_size
                .set_value(f64::from(displayed_size.clamp(1, 128)));

            if let Some(index) = TextAlign::ALL
                .iter()
                .position(|&align| align == item.alignment())
            {
                self.horizontal_anchor.set_selected(index as u32);
            }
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
            self.min_size
                .set_value(f64::from(item.min_size().unwrap_or(0).clamp(0, 64)));
            let default_interval = match item.content {
                Content::Metric(m, _) => m.default_interval(),
                _ => 1,
            };
            self.interval.set_value(f64::from(
                item.interval().unwrap_or(default_interval).clamp(1, 3600),
            ));
            if let Content::Metric(m, _) = item.content {
                let (min, max) = item.range(m);
                self.range_min.set_value(min);
                self.range_max.set_value(max);
            }
            self.metric_label_entry
                .set_text(item.metric_label_text().unwrap_or(""));
            self.metric_label_color.set_rgba(&color_to_rgba(
                item.metric_label_color().unwrap_or(crate::render::METRIC_LABEL),
            ));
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
            if self.radial_custom_bbox.text().as_str() != bbox_text {
                self.radial_custom_bbox.set_text(&bbox_text);
            }
            self.radial_font_color
                .set_rgba(&color_to_rgba(radial.font_color.unwrap_or(item.color)));
            self.radial_track_visible
                .set_active(radial.bar_background.is_some());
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
            self.history_axis_color
                .set_rgba(&color_to_rgba(history.axis_color.unwrap_or(item.color)));
        }
        self.syncing.set(false);
    }
}

fn color_to_rgba(color: Color) -> gdk::RGBA {
    let [r, g, b] = color.map(|c| f32::from(c) / 255.0);
    gdk::RGBA::new(r, g, b, 1.0)
}

fn rgba_to_color(rgba: &gdk::RGBA) -> Color {
    [rgba.red(), rgba.green(), rgba.blue()].map(|c| (c * 255.0).round() as u8)
}

fn font_item_factory(ellipsize: bool) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, object| {
        let Some(item) = object.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let widget = gtk::Label::builder().xalign(0.0).build();
        if ellipsize {
            widget.set_ellipsize(gtk::pango::EllipsizeMode::End);
            widget.set_max_width_chars(18);
        }
        item.set_child(Some(&widget));
    });
    factory.connect_bind(|_, object| {
        let Some(item) = object.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        if let Some(label) = item.child().and_downcast::<gtk::Label>()
            && let Some(string) = item.item().and_downcast::<gtk::StringObject>()
        {
            label.set_label(&string.string());
        }
    });
    factory
}

fn current_auto_size(item: &Item) -> i32 {
    match &item.content {
        Content::Label(text) => item_font_size(item, text, item.rect, 28),
        Content::Metric(metric, Presentation::Value) => item_font_size(
            item,
            metric.fitting_text(),
            item.metric_value_rect(Presentation::Value),
            30,
        ),
        Content::Metric(metric, Presentation::Radial) => item_font_size(
            item,
            metric.fitting_text(),
            radial_text_rect(item.metric_value_rect(Presentation::Radial)),
            23,
        ),
        Content::Metric(..) | Content::CustomMetric(_) | Content::Shape(..) | Content::Image { .. } => 16,
    }
}

fn compatible_styles(metric: Metric) -> impl Iterator<Item = Presentation> {
    Presentation::ALL
        .into_iter()
        .filter(move |&style| metric.supports(style))
}

pub fn build(app: &gtk::Application, preferences: Preferences, initial_path: Option<&Path>) {
    let style = gtk::CssProvider::new();
    preferences.palette.apply(&style);
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("GTK display"),
        &style,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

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
        if let Some(editor) = edit.upgrade() {
            editor.select_issue(row.index() as usize);
        }
    });
    let edit = editor.clone();
    profiles.connect_selected_notify(move |menu| {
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
                Some("portrait") => false,
                Some("landscape") => true,
                _ => return,
            };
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
        button.set_tooltip_text(Some(if active {
            tr!(HideObjectOutlines)
        } else {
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
    let step_index = GridSettings::STEPS
        .iter()
        .position(|&s| s == initial_grid.step)
        .unwrap_or(1) as u32;
    grid_step.set_selected(step_index);
    show_grid.connect_toggled({
        let edit = Rc::downgrade(&editor);
        move |button| {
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
        let drop_actions = if active {
            gdk::DragAction::empty()
        } else {
            gdk::DragAction::COPY
        };
        tile_drop.set_actions(drop_actions);
        file_drop.set_actions(drop_actions);
        scenario.set_visible(active);
        empty.set_visible(!active && edit.project.borrow().theme.is_empty());
        edit.update_selection();
    });
    editor.refresh();
    if let Some(path) = initial_path {
        match editor.open_path(path) {
            Ok(message) => editor.message(&message, false),
            Err(error) => editor.message(&error, true),
        }
    }
    window.set_child(Some(&layout));
    update_monitor.refresh();
    window.present();
}

fn ribbon_button(glyph: Icon, text: &str) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("project-control");
    button.add_css_class("ribbon-command");
    button.set_child(Some(&ribbon::command_face(glyph, text, true)));
    button.set_tooltip_text(Some(text));
    button
}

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
    let owner = window.downgrade();
    let edit = Rc::clone(editor);
    rename.connect_clicked(move |_| {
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
    add_file_drop(&export, status, move |path, _, _| editor.export_to(&path));
    controls.append(&export);
}

fn set_preview_button(button: &gtk::ToggleButton, active: bool, large: bool) {
    let (glyph, caption) = if active {
        (Icon::Edit, tr!(ClosePreview))
    } else {
        (Icon::Preview, tr!(OpenPreview))
    };
    if large {
        button.set_child(Some(&ribbon::command_face(glyph, caption, true)));
    } else {
        button.set_child(Some(&icon(glyph, 16)));
    }
    button.set_tooltip_text(Some(caption));
}

fn ribbon_preview_button(toggle: &gtk::ToggleButton) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();
    button.add_css_class("project-control");
    button.add_css_class("ribbon-command");
    button.add_css_class("ribbon-preview");
    set_preview_button(&button, false, true);
    toggle
        .bind_property("active", &button, "active")
        .bidirectional()
        .sync_create()
        .build();
    button
}

fn zoom_controls(editor: &Rc<Editor>, level: &gtk::Label) -> gtk::Box {
    let step = |symbol: &str, tooltip: &str, delta| {
        let button = gtk::Button::with_label(symbol);
        button.add_css_class("project-control");
        button.add_css_class("zoom-step");
        button.set_tooltip_text(Some(tooltip));
        button.set_focus_on_click(false);
        let editor = Rc::downgrade(editor);
        button.connect_clicked(move |_| {
            if let Some(editor) = editor.upgrade()
                && let Some(area) = editor.area.upgrade()
            {
                editor.scroll_zoom(Size::new(area.width(), area.height()), None, delta);
            }
        });
        button
    };
    level.set_width_chars(6);
    level.set_xalign(0.5);
    level.set_tooltip_text(Some(tr!(ZoomTooltip)));
    let stepper = gtk::Box::new(gtk::Orientation::Horizontal, 3);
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
    if card_layout {
        dialog.add_css_class("modal-cards");
    }
    let empty_titlebar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    empty_titlebar.add_css_class("modal-hidden-titlebar");
    dialog.set_titlebar(Some(&empty_titlebar));

    let keys = gtk::EventControllerKey::new();
    let dlg = dialog.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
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

pub(super) fn modal_close_button(dialog: &gtk::Window) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("modal-close");
    button.set_focus_on_click(false);
    button.set_valign(gtk::Align::Start);
    button.set_tooltip_text(Some(tr!(Close)));
    button.set_child(Some(&icon(Icon::Close, 14)));
    let dlg = dialog.downgrade();
    button.connect_clicked(move |_| {
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    button
}

fn modal_badge(glyph: Icon, warning: bool) -> gtk::Box {
    let badge = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    badge.set_halign(gtk::Align::Center);
    badge.set_valign(gtk::Align::Start);
    badge.add_css_class("modal-badge");
    badge.add_css_class(if warning {
        "modal-badge-warning"
    } else {
        "modal-badge-accent"
    });
    let mark = icon(glyph, 19);
    mark.set_halign(gtk::Align::Center);
    mark.set_valign(gtk::Align::Center);
    mark.set_hexpand(true);
    mark.set_vexpand(true);
    badge.append(&mark);
    badge
}

pub(super) fn modal_button(text: &str, variant: Option<&str>) -> gtk::Button {
    let button = gtk::Button::with_label(text);
    button.add_css_class("project-control");
    if let Some(class) = variant {
        button.add_css_class(class);
    }
    button.set_focus_on_click(false);
    button
}

pub(super) fn modal_footer() -> gtk::Box {
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.add_css_class("modal-footer");
    footer
}

fn modal_spacer() -> gtk::Box {
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    spacer
}

fn confirm_unsaved_changes(
    window: &gtk::ApplicationWindow,
    editor: &Rc<Editor>,
    prompt: UnsavedPrompt,
    on_proceed: impl FnOnce() + 'static,
) {
    editor.cancel_drag();
    if !editor.project.borrow().is_dirty() {
        on_proceed();
        return;
    }
    let (question, discard_label) = match prompt {
        UnsavedPrompt::Close => (tr!(UnsavedCloseQuestion), tr!(CloseWithoutSaving)),
        UnsavedPrompt::Switch => (tr!(UnsavedSwitchQuestion), tr!(ContinueWithoutSaving)),
    };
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
    message.set_max_width_chars(40);
    message.set_xalign(0.0);
    text_col.append(&message);
    body.append(&text_col);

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
    dialog.set_default_widget(Some(&save_btn));

    let on_proceed = Rc::new(Cell::new(Some(on_proceed)));
    let dlg = dialog.downgrade();
    let proceed = Rc::clone(&on_proceed);
    discard_btn.connect_clicked(move |_| {
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
        if let Some(action) = proceed.take() {
            action();
        }
    });
    let dlg = dialog.downgrade();
    cancel_btn.connect_clicked(move |_| {
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    let dlg = dialog.downgrade();
    let editor = Rc::clone(editor);
    save_btn.connect_clicked(move |_| {
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
        if editor.save_now()
            && let Some(action) = on_proceed.take()
        {
            action();
        }
    });

    dialog.present();
    save_btn.grab_focus();
}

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
        if let Some(editor) = edit.upgrade() {
            editor.save_now();
        }
    });
    window.add_action(save);
    app.set_accels_for_action("win.save", &["<Primary>s"]);

    let edit = Rc::downgrade(editor);
    let owner = window.downgrade();
    save_as.connect_activate(move |_, _| {
        if let (Some(editor), Some(window)) = (edit.upgrade(), owner.upgrade()) {
            show_save_as_dialog(&window, &editor);
        }
    });
    window.add_action(save_as);
    app.set_accels_for_action("win.save-as", &["<Primary><Shift>s"]);

    let edit = Rc::downgrade(editor);
    undo.connect_activate(move |_, _| {
        if let Some(editor) = edit.upgrade() {
            editor.undo();
        }
    });
    window.add_action(undo);
    app.set_accels_for_action("win.undo", &["<Primary>z"]);

    let edit = Rc::downgrade(editor);
    redo.connect_activate(move |_, _| {
        if let Some(editor) = edit.upgrade() {
            editor.redo();
        }
    });
    window.add_action(redo);
    app.set_accels_for_action("win.redo", &["<Primary><Shift>z", "<Primary>y"]);
    let new = ribbon_button(Icon::NewDocument, tr!(NewProject));
    let owner = window.downgrade();
    let edit = editor.clone();
    new.connect_clicked(move |_| {
        let Some(window) = owner.upgrade() else {
            return;
        };
        let edit_proceed = Rc::clone(&edit);
        confirm_unsaved_changes(&window, &edit, UnsavedPrompt::Switch, move || {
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
        if let Err(error) = result {
            edit.message(&tr!(ProjectFolderError, error = error), true);
        }
    });
    controls.append(&projects);

    let edit = editor.clone();
    let discard = Rc::new(Cell::new(false));
    window.connect_close_request(move |window| {
        edit.cancel_drag();
        if discard.get() || !edit.project.borrow().is_dirty() {
            return glib::Propagation::Proceed;
        }
        let owner = window.downgrade();
        let discard = discard.clone();
        confirm_unsaved_changes(window, &edit, UnsavedPrompt::Close, move || {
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

fn connect_file_button(
    button: &gtk::Button,
    window: &gtk::ApplicationWindow,
    editor: &Rc<Editor>,
    command: FileCommand,
) {
    let owner = window.downgrade();
    let editor = Rc::downgrade(editor);
    button.connect_clicked(move |_| {
        let Some(window) = owner.upgrade() else {
            return;
        };
        let (title, accept, action) = match command {
            FileCommand::Open => (
                tr!(OpenThemeOrProject),
                tr!(Open),
                gtk::FileChooserAction::Open,
            ),
            FileCommand::Background => (
                tr!(ChooseBackground),
                tr!(UseImage),
                gtk::FileChooserAction::Open,
            ),
            FileCommand::ImageLayer => (
                tr!(InsertImage),
                tr!(UseImage),
                gtk::FileChooserAction::Open,
            ),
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
        match command {
            FileCommand::Open => {
                filter.set_name(Some(tr!(ThemeProjectFilter)));
                for suffix in ["yaml", "yml", project::EXTENSION] {
                    filter.add_suffix(suffix);
                }
                chooser.add_filter(&filter);
            }
            FileCommand::Background => {
                filter.set_name(Some(tr!(ImageFilter)));
                filter.add_mime_type("image/png");
                filter.add_mime_type("image/jpeg");
                chooser.add_filter(&filter);
            }
            FileCommand::ImageLayer => {
                filter.set_name(Some(tr!(ImageLayerFilter)));
                filter.add_mime_type("image/png");
                filter.add_mime_type("image/jpeg");
                filter.add_mime_type("image/svg+xml");
                chooser.add_filter(&filter);
            }
            FileCommand::Export => {}
        }
        let editor = editor.clone();
        let owner = window.downgrade();
        glib::spawn_future_local(async move {
            if chooser.run_future().await != gtk::ResponseType::Accept {
                return;
            }
            if let Some(editor) = editor.upgrade() {
                let path = match chooser.file().and_then(|file| file.path()) {
                    Some(path) => path,
                    None => {
                        editor.message(tr!(ChooseLocalPath), true);
                        return;
                    }
                };
                match command {
                    FileCommand::Open => {
                        let Some(window) = owner.upgrade() else {
                            return;
                        };
                        let edit_proceed = Rc::clone(&editor);
                        confirm_unsaved_changes(&window, &editor, UnsavedPrompt::Switch, move || {
                            match edit_proceed.open_path(&path) {
                                Ok(message) => edit_proceed.message(&message, false),
                                Err(error) => edit_proceed.message(&error, true),
                            }
                        });
                    }
                    FileCommand::Background => match editor.load_background(&path) {
                        Ok(message) => editor.message(&message, false),
                        Err(error) => editor.message(&error, true),
                    },
                    FileCommand::ImageLayer => match editor.load_image_layer(&path, None) {
                        Ok(message) => editor.message(&message, false),
                        Err(error) => editor.message(&error, true),
                    },
                    FileCommand::Export => match editor.export_to(&path) {
                        Ok(message) => editor.message(&message, false),
                        Err(error) => editor.message(&error, true),
                    },
                }
            }
        });
    });
}

fn screen_menu() -> gtk::DropDown {
    let titles = ScreenFormat::all()
        .map(ScreenFormat::title)
        .collect::<Vec<_>>();
    let names = titles.iter().map(String::as_str).collect::<Vec<_>>();
    let menu = gtk::DropDown::from_strings(&names);
    menu.set_expression(Some(gtk::PropertyExpression::new(
        gtk::StringObject::static_type(),
        None::<gtk::Expression>,
        "string",
    )));
    menu.set_enable_search(true);
    menu.set_tooltip_text(Some(tr!(ScreenSize)));
    menu
}

fn orientation_menu() -> gtk::DropDown {
    let menu = gtk::DropDown::from_strings(&[tr!(Portrait), tr!(Landscape)]);
    menu.set_tooltip_text(Some(tr!(ScreenOrientation)));
    menu
}

fn show_rename_project(window: &gtk::ApplicationWindow, editor: &Rc<Editor>) {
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
    let handle = gtk::WindowHandle::new();
    handle.set_child(Some(&header_row));
    body.append(&handle);

    let current_name = editor.project.borrow().name().unwrap_or_default();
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
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    let dlg = dialog.downgrade();
    let edit = Rc::clone(editor);
    let input = entry.clone();
    rename_btn.connect_clicked(move |_| {
        match edit.rename_project(&input.text()) {
            Ok(name) => {
                edit.message(&tr!(ProjectRenamed, name = name), false);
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
    entry.select_region(0, -1);
}

fn show_settings(window: &gtk::ApplicationWindow, editor: &Rc<Editor>) {
    let defaults = editor.preferences.borrow().clone();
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
    font.set_selected(
        theme::FONTS
            .iter()
            .position(|choice| choice.path == defaults.font)
            .unwrap_or(0) as u32,
    );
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
        if let Some(preview) = preview_ref.upgrade() {
            preview.queue_draw();
        }
    });
    let preview_ref = preview.downgrade();
    font_size.connect_value_changed(move |_| {
        if let Some(preview) = preview_ref.upgrade() {
            preview.queue_draw();
        }
    });
    let preview_ref = preview.downgrade();
    color.connect_color_set(move |_| {
        if let Some(preview) = preview_ref.upgrade() {
            preview.queue_draw();
        }
    });
    let preview_ref = preview.downgrade();
    color.connect_rgba_notify(move |_| {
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
        if let Err(error) = editor.save_preferences(preferences) {
            status.set_label(&tr!(SettingsSaveError, error = error));
            status.set_visible(true);
            return;
        }
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    dialog.present();
}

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
            if !option.is_active() {
                return;
            }
            if let Some(editor) = edit.upgrade() {
                let mut preferences = editor.preferences.borrow().clone();
                if preferences.palette == color {
                    return;
                }
                preferences.palette = color;
                match editor.save_preferences(preferences) {
                    Ok(()) => {
                        if let Some(popup) = popover.upgrade() {
                            popup.popdown();
                        }
                    }
                    Err(error) => editor.message(&tr!(SettingsSaveError, error = error), true),
                }
            }
        });
        options.push(option.clone());
        if group.is_none() {
            group = Some(option);
        }
    }
    let edit = Rc::downgrade(editor);
    popup.connect_show(move |_| {
        if let Some(editor) = edit.upgrade() {
            for (option, palette) in options.iter().zip(Palette::ALL) {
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

fn build_inspector(
    editor: &Rc<Editor>,
    geometry: &[gtk::Entry; 4],
    aspect_lock: &gtk::ToggleButton,
) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 9);
    panel.set_width_request(240);
    panel.set_hexpand(false);
    panel.add_css_class("inspector");
    let layer_panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    layer_panel.append(&section_heading(Icon::Layers, tr!(Layers)));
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
        let Ok(Tile::Layer(layer)) = value.get::<Tile>() else {
            return false;
        };
        let elements = match layer {
            Layer::Item(element) => vec![element],
            Layer::Group(group) => edit.project.borrow().theme.group_elements(group),
        };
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
        bounds.attach(&cell, ((index % 2) * 2) as i32, (index / 2) as i32, 1, 1);
    }
    let edit = Rc::downgrade(editor);
    aspect_lock.connect_toggled(move |button| {
        if let Some(glyph) = button.child() {
            glyph.queue_draw();
        }
        if let Some(editor) = edit.upgrade() {
            editor.set_aspect_lock(button.is_active());
        }
    });
    bounds.attach(aspect_lock, 1, 1, 1, 1);
    properties.append(&bounds);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(150)
        .overlay_scrolling(false)
        .child(&properties)
        .build();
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
        if toggle.upgrade().is_some_and(|button| button.is_active()) {
            context.line_to(12.0, 8.5);
        }
        context.move_to(9.0, 11.5);
        context.line_to(9.0, 12.5);
        if let Err(error) = context.stroke() {
            eprintln!("{}", tr!(IconError, error = error));
        }
    });
    button
}

fn connect_geometry_input(input: &gtk::Entry, editor: &Rc<Editor>, field: GeometryField) {
    let edit = Rc::downgrade(editor);
    input.connect_activate(move |entry| {
        if let Some(editor) = edit.upgrade() {
            editor.commit_geometry(entry, field);
        }
    });
    let focus = gtk::EventControllerFocus::new();
    let edit = Rc::downgrade(editor);
    let entry = input.downgrade();
    focus.connect_leave(move |_| {
        if let (Some(editor), Some(entry)) = (edit.upgrade(), entry.upgrade()) {
            editor.commit_geometry(&entry, field);
        }
    });
    input.add_controller(focus);

    let keys = gtk::EventControllerKey::new();
    let edit = Rc::downgrade(editor);
    keys.connect_key_pressed(move |_, key, _, _| {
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

fn connect_object_actions(editor: &Rc<Editor>, window: &gtk::ApplicationWindow) {
    for (action, commands) in [
        (&editor.align_action, ALIGN_COMMANDS),
        (&editor.size_action, SIZE_COMMANDS),
        (&editor.distribute_action, DISTRIBUTE_COMMANDS),
    ] {
        let editor = Rc::downgrade(editor);
        action.connect_activate(move |_, parameter| {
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
            if let Some(editor) = editor.upgrade() {
                editor.apply_object_command(command);
            }
        });
        window.add_action(action);
    }
}

fn arrange_controls(editor: &Editor, [align, size, distribute, group]: [i32; 4]) -> [gtk::Grid; 4] {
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

fn arrange_grid(buttons: impl IntoIterator<Item = gtk::Button>, columns: i32) -> gtk::Grid {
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
            Some(scenario) => CanvasMode::Preview(scenario),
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
    let image = icon(Icon::Image, 28);
    empty.append(&image);
    empty.append(&label(tr!(DropImageOrItem), "empty-text"));
    let empty_templates = graphic_button(Icon::Template, tr!(Templates), true);
    empty_templates.connect_clicked({
        let owner = window.downgrade();
        let edit = Rc::clone(editor);
        move |_| {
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
        if edit.preview.get().is_some() {
            return Err(tr!(ExitPreviewToEdit).into());
        }
        let canvas = canvas_ref.upgrade().ok_or(tr!(CanvasClosed))?;
        if project::is_project(&path) || theme_import::is_theme(&path) {
            if edit.project.borrow().is_dirty() {
                let Some(window) = owner.upgrade() else {
                    return Err(tr!(CanvasClosed).into());
                };
                let edit_proceed = Rc::clone(&edit);
                confirm_unsaved_changes(&window, &edit, UnsavedPrompt::Switch, move || {
                    match edit_proceed.open_path(&path) {
                        Ok(message) => edit_proceed.message(&message, false),
                        Err(error) => edit_proceed.message(&error, true),
                    }
                });
                return Ok(String::new());
            }
            return edit.open_path(&path);
        }
        let viewport = edit.viewport(&canvas);
        let point = viewport.pointer(x, y);
        if !viewport.contains(point) {
            return Err(tr!(DropFileInside).into());
        }
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
        {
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
    fn cursor(self, active: bool) -> &'static str {
        match self {
            Self::Move(..) if active => "grabbing",
            Self::Move(..) => "grab",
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
    scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
    let edit = editor.clone();
    scroll.connect_scroll(move |controller, _, dy| {
        if dy == 0.0
            || !controller
                .current_event_state()
                .contains(gdk::ModifierType::CONTROL_MASK)
        {
            return glib::Propagation::Proceed;
        }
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
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let edit = editor.clone();
    let window_ref = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        if key != gdk::Key::space || !(state & gtk::accelerator_get_default_mod_mask()).is_empty() {
            return glib::Propagation::Proceed;
        }
        let canvas_focused = match window_ref
            .upgrade()
            .and_then(|window| GtkWindowExt::focus(&window))
        {
            None => motion.contains_pointer(),
            Some(focus) => edit
                .area
                .upgrade()
                .is_some_and(|area| focus == area.upcast::<gtk::Widget>()),
        };
        if !canvas_focused {
            return glib::Propagation::Proceed;
        }
        if edit.pan.get().is_none() {
            edit.set_space_held(true);
        }
        glib::Propagation::Stop
    });
    let edit = editor.clone();
    keys.connect_key_released(move |_, key, _, _| {
        if key == gdk::Key::space {
            edit.set_space_held(false);
        }
    });
    window.add_controller(keys);
    let edit = editor.clone();
    window.connect_is_active_notify(move |window| {
        if !window.is_active() {
            edit.set_space_held(false);
            if edit.pan.take().is_some()
                && let Some(area) = edit.area.upgrade()
            {
                area.set_cursor_from_name(None);
            }
        }
    });
}

fn connect_canvas_keys(area: &gtk::DrawingArea, editor: &Rc<Editor>) {
    let keys = gtk::EventControllerKey::new();
    let edit = editor.clone();
    keys.connect_key_pressed(move |_, key, _, state| {
        if edit.preview.get().is_some() {
            return glib::Propagation::Proceed;
        }
        let modifiers = state & gtk::accelerator_get_default_mod_mask();
        if edit.drag.borrow().is_some() {
            return glib::Propagation::Proceed;
        }
        if modifiers.is_empty() && key == gdk::Key::Escape && edit.eyedropper_active.get() {
            edit.eyedropper_active.set(false);
            edit.blocks.eyedropper.set_active(false);
            if let Some(area) = edit.area.upgrade() {
                area.set_cursor_from_name(None);
            }
            edit.message("", false);
            return glib::Propagation::Stop;
        }
        if modifiers == gdk::ModifierType::CONTROL_MASK && matches!(key, gdk::Key::d | gdk::Key::D)
        {
            if edit.selection.borrow().is_empty() {
                return glib::Propagation::Proceed;
            }
            edit.duplicate_selection();
            return glib::Propagation::Stop;
        }
        if modifiers == gdk::ModifierType::CONTROL_MASK && matches!(key, gdk::Key::c | gdk::Key::C)
        {
            edit.copy_selection();
            return glib::Propagation::Stop;
        }
        if modifiers == gdk::ModifierType::CONTROL_MASK && matches!(key, gdk::Key::x | gdk::Key::X)
        {
            edit.cut_selection();
            return glib::Propagation::Stop;
        }
        if modifiers == gdk::ModifierType::CONTROL_MASK && matches!(key, gdk::Key::v | gdk::Key::V)
        {
            edit.paste_clipboard();
            return glib::Propagation::Stop;
        }
        if modifiers == (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK)
            && matches!(key, gdk::Key::c | gdk::Key::C)
        {
            edit.copy_style();
            return glib::Propagation::Stop;
        }
        if modifiers == (gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK)
            && matches!(key, gdk::Key::v | gdk::Key::V)
        {
            edit.paste_style();
            return glib::Propagation::Stop;
        }
        if modifiers.is_empty() && matches!(key, gdk::Key::Delete | gdk::Key::KP_Delete) {
            let selection = edit.selection.borrow().clone();
            if selection.is_empty() {
                return glib::Propagation::Proceed;
            }
            edit.remove_elements(&selection);
            return glib::Propagation::Stop;
        }
        let step = if modifiers == gdk::ModifierType::SHIFT_MASK {
            10
        } else if modifiers.is_empty() {
            1
        } else {
            return glib::Propagation::Proceed;
        };
        let delta = match key {
            gdk::Key::Left | gdk::Key::KP_Left => Point { x: -step, y: 0 },
            gdk::Key::Right | gdk::Key::KP_Right => Point { x: step, y: 0 },
            gdk::Key::Up | gdk::Key::KP_Up => Point { x: 0, y: -step },
            gdk::Key::Down | gdk::Key::KP_Down => Point { x: 0, y: step },
            _ => return glib::Propagation::Proceed,
        };
        let selection = edit.selection.borrow();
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

fn connect_movement(area: &gtk::DrawingArea, editor: &Rc<Editor>) {
    let gesture = gtk::GestureDrag::builder().button(1).build();
    let edit = editor.clone();
    gesture.connect_drag_begin(move |gesture, x, y| {
        let Some(widget) = gesture.widget() else {
            return;
        };
        widget.grab_focus();
        if edit.space_held.get() {
            let zoom = edit.zoom.get();
            edit.pan.set(Some(zoom));
            widget.set_cursor_from_name(zoom.is_zoomed_in().then_some("grabbing"));
            return;
        }
        if edit.preview.get().is_some() {
            return;
        }
        let viewport = edit.viewport(&widget);
        let point = viewport.pointer(x, y);
        if edit.eyedropper_active.get() {
            let sampled = sample_theme_pixel(&edit.project.borrow().theme, point);
            edit.eyedropper_active.set(false);
            edit.blocks.eyedropper.set_active(false);
            widget.set_cursor_from_name(None);
            if let Some(color) = sampled {
                if edit.selection.borrow().is_empty() {
                    edit.set_draw_color(color);
                } else {
                    edit.edit_blocks(|theme, element| theme.apply_color(element, color));
                }
            }
            return;
        }
        let project = edit.project.borrow();
        if gesture
            .current_event_state()
            .contains(gdk::ModifierType::CONTROL_MASK)
        {
            let target = viewport
                .contains(point)
                .then(|| project.theme.element_at(point))
                .flatten();
            drop(project);
            if let Some(element) = target {
                edit.toggle_selection(element);
            }
            return;
        }
        let selected = edit.selection.borrow();
        let hit = pick(&project.theme, &selected, viewport, point);
        let clicked = match hit {
            Some(CanvasHit::Move(element, _)) if !selected.contains(&element) => Some(element),
            _ => None,
        };
        let drag = match hit {
            Some(hit) => {
                let members = clicked.map_or_else(
                    || selected.clone(),
                    |element| project.theme.selection_unit(element),
                );
                let group = if members.len() > 1 {
                    project.theme.element_rects(&members)
                } else {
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
            None => {
                let additive = gesture
                    .current_event_state()
                    .intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK);
                Drag {
                    scale: viewport.scale,
                    kind: DragKind::Marquee {
                        origin: point,
                        base_selection: if additive {
                            selected.clone()
                        } else {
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
        if clicked.is_some() || hit.is_none() {
            edit.select(clicked);
        }
        widget.set_cursor_from_name(hit.map(|hit| hit.cursor(true)));
    });
    let edit = editor.clone();
    gesture.connect_drag_update(move |gesture, offset_x, offset_y| {
        if let Some(zoom) = edit.pan.get() {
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
        if let Some(drag) = edit.drag.borrow().as_ref() {
            let delta = Point::rounded(offset_x / drag.scale, offset_y / drag.scale);
            match &drag.kind {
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
                    let w = (origin.x - end.x).abs().max(1);
                    let h = (origin.y - end.y).abs().max(1);
                    let rect = Rect::new(x, y, w, h);
                    edit.marquee.set(Some(rect));
                    let mut found = if *additive {
                        base_selection
                            .iter()
                            .copied()
                            .filter(|&el| el != Element::Background)
                            .collect::<Vec<_>>()
                    } else {
                        Vec::new()
                    };
                    for el in edit.project.borrow().theme.elements_in_rect(rect) {
                        if !found.contains(&el) {
                            found.push(el);
                        }
                    }
                    *edit.selection.borrow_mut() = found;
                    edit.update_selection();
                    edit.draw();
                }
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
                        CanvasHit::ResizeGroup(bounds) => {
                            theme.resize_group(bounds, group, delta, *aspect_locked)
                        }
                        CanvasHit::ResizeElement(element, original) => {
                            theme.resize_element(element, original, delta, *aspect_locked)
                        }
                        CanvasHit::Move(..) if !group.is_empty() => {
                            theme.move_group(group, delta)
                        }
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
        if edit.pan.take().is_some() {
            if let Some(widget) = gesture.widget() {
                let grab = edit.space_held.get() && edit.zoom.get().is_zoomed_in();
                widget.set_cursor_from_name(grab.then_some("grab"));
            }
            return;
        }
        edit.marquee.set(None);
        if let Some(drag) = edit.drag.borrow_mut().take()
            && let DragKind::MoveResize {
                hit, group, before, ..
            } = drag.kind
        {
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
        if edit.drag.borrow().is_none()
            && edit.pan.get().is_none()
            && let Some(widget) = controller.widget()
        {
            if edit.space_held.get() {
                widget.set_cursor_from_name(edit.zoom.get().is_zoomed_in().then_some("grab"));
                return;
            }
            if edit.preview.get().is_some() {
                widget.set_cursor_from_name(None);
                return;
            }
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

fn pick(
    theme: &Theme,
    selection: &[Element],
    viewport: Viewport,
    point: Point,
) -> Option<CanvasHit> {
    if let Some(bounds) = theme.selected_group_bounds(selection)
        && viewport.group_handle(bounds).contains(point)
    {
        return Some(CanvasHit::ResizeGroup(bounds));
    }
    if !viewport.contains(point) {
        return None;
    }
    if let [element] = selection
        && let Some(rect) = theme.rect(*element)
        && rect.handle(viewport.handle_size()).contains(point)
    {
        return Some(CanvasHit::ResizeElement(*element, rect));
    }
    let element = theme.element_at(point)?;
    Some(CanvasHit::Move(element, theme.rect(element)?))
}

fn metric_appearance(metric: Metric) -> (Icon, &'static str) {
    use Metric::*;
    match metric {
        Cpu | CpuLoad1 | CpuLoad5 | CpuLoad15 => (Icon::Cpu, "tone-cpu"),
        CpuFrequency => (Icon::CpuFrequency, "tone-cpu"),
        Gpu => (Icon::Gpu, "tone-gpu"),
        GpuMemoryUsed | GpuMemoryTotal | GpuMemoryPercent => (Icon::GpuMemory, "tone-gpu"),
        GpuFrequency | GpuFps => (Icon::CpuFrequency, "tone-gpu"),
        CpuTemperature | GpuTemperature | WeatherTemperature | WeatherTemperatureFelt => {
            (Icon::Temperature, "tone-temperature")
        }
        CpuFan | GpuFan => (Icon::Fan, "tone-temperature"),
        Ram | RamUsed | RamFree | RamTotal | SwapPercent => {
            (Icon::Memory, "tone-memory")
        }
        DiskPercent | DiskUsed | DiskFree | DiskTotal => (Icon::Disk, "tone-disk"),
        EthernetDownload | EthernetDownloaded | Ping => (Icon::NetworkDownload, "tone-network"),
        EthernetUpload | EthernetUploaded => (Icon::NetworkUpload, "tone-network"),
        WifiDownload | WifiDownloaded => (Icon::WifiDownload, "tone-network"),
        WifiUpload | WifiUploaded => (Icon::WifiUpload, "tone-network"),
        Date => (Icon::Calendar, ""),
        Time | WeatherUpdateTime => (Icon::Clock, ""),
        Uptime | UptimeSeconds => (Icon::Uptime, ""),
        WeatherHumidity | WeatherDescription => (Icon::Info, ""),
    }
}

fn icon(glyph: Icon, size: i32) -> gtk::DrawingArea {
    icons::widget(glyph, size)
}

fn graphic_label(glyph: Icon, text: &str, show_text: bool) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.set_halign(gtk::Align::Center);
    content.append(&icon(glyph, 16));
    if show_text {
        content.append(&label(text, "control-label"));
    }
    content
}

fn graphic_button(glyph: Icon, text: &str, show_text: bool) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("project-control");
    button.set_child(Some(&graphic_label(glyph, text, show_text)));
    button.set_tooltip_text(Some(text));
    button
}

fn graphic_menu(glyph: Icon, text: &str) -> gtk::MenuButton {
    let menu = gtk::MenuButton::new();
    menu.set_always_show_arrow(true);
    menu.set_child(Some(&graphic_label(glyph, text, true)));
    menu.set_tooltip_text(Some(text));
    menu
}

fn section_heading(glyph: Icon, text: &str) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let mark = icon(glyph, 15);
    mark.add_css_class("section-icon");
    content.append(&mark);
    content.append(&label(text, "section-title"));
    content
}

fn centered_label(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.5).build()
}

fn module_face(text: &str, glyph: Icon, tone: &str) -> gtk::Box {
    let face = gtk::Box::new(gtk::Orientation::Vertical, 4);
    face.set_valign(gtk::Align::Center);
    let mark = icon(glyph, 24);
    mark.set_halign(gtk::Align::Center);
    mark.add_css_class("module-icon");
    if !tone.is_empty() {
        mark.add_css_class(tone);
    }
    face.append(&mark);
    let text = centered_label(text);
    text.set_ellipsize(gtk::pango::EllipsizeMode::End);
    text.set_max_width_chars(17);
    face.append(&text);
    face
}

fn make_draggable(widget: &impl IsA<gtk::Widget>, tile: Tile) -> gtk::DragSource {
    widget.set_cursor_from_name(Some("grab"));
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
        if let Some(widget) = source.widget() {
            let preview = gtk::WidgetPaintable::new(Some(&widget));
            source.set_icon(Some(&preview), widget.width() / 2, widget.height() / 2);
        }
    });
    widget.add_controller(source.clone());
    source
}

fn wrapping_label(text: &str, class: &str) -> gtk::Label {
    let widget = label(text, class);
    widget.set_wrap(true);
    widget.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    widget.set_max_width_chars(28);
    widget
}

const URI_LIST: &str = "text/uri-list";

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
                        Ok((stream, _)) => read_dropped_path(stream)
                            .await
                            .and_then(|path| handle(path, x, y)),
                        Err(error) if error.matches(gio::IOErrorEnum::Cancelled) => {
                            Err(tr!(NoDroppedPath).into())
                        }
                        Err(error) => Err(tr!(DropError, error = error)),
                    };
                    let action = match result {
                        Ok(message) => {
                            set_status(&status, &message, false);
                            gdk::DragAction::COPY
                        }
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

async fn read_dropped_path(stream: gio::InputStream) -> Result<PathBuf, String> {
    let (buffer, len, read_error) = stream
        .read_all_future(vec![0; 64 * 1024], glib::Priority::DEFAULT)
        .await
        .map_err(|(_, error)| tr!(DropError, error = error))?;
    if let Some(error) = read_error {
        return Err(tr!(DropError, error = error));
    }
    if len == buffer.len() {
        return Err(tr!(DropTooLarge).into());
    }
    let uri_list =
        std::str::from_utf8(&buffer[..len]).map_err(|_| tr!(UnreadableDrop).to_owned())?;
    let uris = glib::Uri::list_extract_uris(uri_list);
    let [uri] = uris.as_slice() else {
        return Err(tr!(DropOneFile).into());
    };
    gio::File::for_uri(uri)
        .path()
        .ok_or_else(|| tr!(DropLocalFile).into())
}

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(0.0).build();
    label.add_css_class(class);
    label
}

fn set_status(label: &gtk::Label, message: &str, error: bool) {
    set_status_with_tooltip(label, message, None, error);
}

fn set_status_with_tooltip(label: &gtk::Label, message: &str, tooltip: Option<&str>, error: bool) {
    label.set_label(message);
    label.set_visible(!message.is_empty());
    let tooltip_text = tooltip
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .or_else(|| (!message.is_empty()).then(|| message.to_owned()));
    label.set_tooltip_text(tooltip_text.as_deref());
    if error {
        label.add_css_class("status-error");
    } else {
        label.remove_css_class("status-error");
    }
}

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
            let Some(edit) = edit.upgrade() else {
                return;
            };
            syncing.set(true);
            let project = edit.project.borrow();
            match project.theme.backdrop {
                BackdropFill::Solid(c) => {
                    mode.set_selected(0);
                    color1.set_rgba(&color_to_rgba(c));
                    color2_row.set_visible(false);
                    angle_row.set_visible(false);
                }
                BackdropFill::LinearGradient { start, end, angle: a } => {
                    mode.set_selected(1);
                    color1.set_rgba(&color_to_rgba(start));
                    color2.set_rgba(&color_to_rgba(end));
                    angle.set_value(f64::from(a));
                    color2_row.set_visible(true);
                    angle_row.set_visible(true);
                }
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
            if syncing.get() {
                return;
            }
            let Some(edit) = edit.upgrade() else {
                return;
            };
            let c1 = rgba_to_color(&color1.rgba());
            let c2 = rgba_to_color(&color2.rgba());
            let a = angle.value_as_int().rem_euclid(360);
            let fill = match mode.selected() {
                1 => {
                    color2_row.set_visible(true);
                    angle_row.set_visible(true);
                    BackdropFill::LinearGradient {
                        start: c1,
                        end: c2,
                        angle: a,
                    }
                }
                2 => {
                    color2_row.set_visible(true);
                    angle_row.set_visible(false);
                    BackdropFill::RadialGradient {
                        inner: c1,
                        outer: c2,
                    }
                }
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
            if syncing.get() {
                return;
            }
            if let Some(edit) = edit.upgrade() {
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
            if syncing.get() {
                return;
            }
            if let Some(edit) = edit.upgrade() {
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

fn parse_custom_bbox(text: &str) -> Option<[i32; 4]> {
    let parts: Vec<i32> = text
        .split(',')
        .map(|s| s.trim().parse::<i32>().ok())
        .collect::<Option<Vec<_>>>()?;
    let [x1, y1, x2, y2] = parts.as_slice() else {
        return None;
    };
    (*x1 >= 0 && *y1 >= 0 && *x2 > *x1 && *y2 > *y1).then_some([*x1, *y1, *x2, *y2])
}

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
            let Some(edit) = edit.upgrade() else {
                return;
            };
            syncing.set(true);
            let project = edit.project.borrow();
            author_entry.set_text(project.theme.author.as_deref().unwrap_or(""));
            rgb_led_enabled.set_active(project.theme.rgb_led.is_some());
            rgb_led_color.set_sensitive(project.theme.rgb_led.is_some());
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
            if syncing.get() {
                return;
            }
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
            if syncing.get() {
                return;
            }
            let enabled = rgb_led_enabled.is_active();
            rgb_led_color.set_sensitive(enabled);
            let color = enabled.then(|| rgba_to_color(&rgb_led_color.rgba()));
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

fn show_save_as_dialog(window: &gtk::ApplicationWindow, editor: &Rc<Editor>) {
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
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    let dlg = dialog.downgrade();
    let edit = Rc::clone(editor);
    let input = entry.clone();
    save_btn.connect_clicked(move |_| {
        match edit.save_as_project(&input.text()) {
            Ok(msg) => {
                edit.message(&msg, false);
                if let Some(dialog) = dlg.upgrade() {
                    dialog.close();
                }
            }
            Err(err) => {
                status.set_label(&err);
                status.set_visible(true);
            }
        }
    });

    dialog.present();
    entry.grab_focus();
    entry.select_region(0, -1);
}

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
        while let Some(child) = list.first_child() {
            list.remove(&child);
        }
        let Some(edit) = edit.upgrade() else {
            return;
        };
        let recents: Vec<PathBuf> = edit
            .preferences
            .borrow()
            .recent_projects
            .iter()
            .filter(|p| p.is_file())
            .cloned()
            .collect();
        if recents.is_empty() {
            list.append(&label(tr!(NoRecentProjects), "secondary"));
            return;
        }
        for path in recents {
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
                if let Some(p) = popover.upgrade() {
                    p.popdown();
                }
                if let Some(window) = owner.upgrade() {
                    let edit_proceed = Rc::clone(&edit);
                    let path = path.clone();
                    confirm_unsaved_changes(&window, &edit, UnsavedPrompt::Switch, move || {
                        match edit_proceed.open_path(&path) {
                            Ok(msg) => edit_proceed.message(&msg, false),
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

fn show_templates_dialog(window: &gtk::ApplicationWindow, editor: &Rc<Editor>) {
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
        let thumb_area = gtk::DrawingArea::builder()
            .content_width(210)
            .content_height(130)
            .halign(gtk::Align::Center)
            .build();
        let preview_surface = draw_preview_surface(&built, Scenario::Load).ok();
        thumb_area.set_draw_func(move |_, ctx, w, h| {
            if let Some(surface) = &preview_surface {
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
            if let Some(window) = owner.upgrade() {
                let edit_proceed = Rc::clone(&edit);
                let dlg_ref = dlg_ref.clone();
                confirm_unsaved_changes(&window, &edit, UnsavedPrompt::Switch, move || {
                    let project = Project::imported((build)());
                    edit_proceed.show_project(project);
                    edit_proceed.update_save_state();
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
        if let Some(dialog) = dlg.upgrade() {
            dialog.close();
        }
    });
    dialog.present();
}
