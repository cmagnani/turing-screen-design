use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::appearance::Palette;
use crate::export;
use crate::i18n::{self, Message, tr};
use crate::metric::Scenario;
use crate::project::{self, Project};
use crate::render::{CanvasMode, CanvasZoom, Viewport, draw_editor, item_font_size};
use crate::settings::{LanguageChoice, Preferences};
use crate::theme::{
    self, Axis, Color, Content, Edge, Element, GeometryField, Guides, Item, Layer, LayerDrop,
    Metric, ObjectOperation, Point, Presentation, Profile, Rect, ScreenFormat, Size, TextAlign,
    Theme, VerticalAlign, radial_text_rect,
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
    Label,
    Presentation(Presentation),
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
    project: RefCell<Project>,
    preferences: Cell<Preferences>,
    drag: RefCell<Option<Drag>>,
    save_timer: RefCell<Option<glib::SourceId>>,
    undo_action: gio::SimpleAction,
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
    save_status: glib::WeakRef<gtk::Label>,
    layers: LayerTree,
    status: glib::WeakRef<gtk::Label>,
}

impl Editor {
    fn save_preferences(
        &self,
        preferences: Preferences,
        css: &gtk::CssProvider,
    ) -> std::io::Result<()> {
        preferences.save()?;
        if self.preferences.replace(preferences).palette != preferences.palette {
            preferences.palette.apply(css);
        }
        Ok(())
    }

    fn viewport(&self, widget: &impl IsA<gtk::Widget>) -> Viewport {
        self.zoom.get().viewport(
            Size::new(widget.width(), widget.height()),
            self.project.borrow().theme.profile.size(),
        )
    }

    fn message(&self, message: &str, error: bool) {
        if let Some(status) = self.status.upgrade() {
            set_status(&status, message, error);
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

    fn save_soon(self: &Rc<Self>) {
        let project = self.project.borrow();
        self.undo_action
            .set_enabled(self.preview.get().is_none() && project.can_undo());
        if !project.is_dirty() {
            return;
        }
        drop(project);
        self.stop_save_timer();
        self.show_saved(tr!(Saving), None);
        let editor = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(Duration::from_millis(350), move || {
            if let Some(editor) = editor.upgrade() {
                editor.save_timer.borrow_mut().take();
                if editor.drag.borrow().is_none() {
                    editor.save_now();
                }
            }
        });
        *self.save_timer.borrow_mut() = Some(timer);
    }

    fn stop_save_timer(&self) {
        if let Some(timer) = self.save_timer.borrow_mut().take() {
            timer.remove();
        }
    }

    fn save_now(&self) -> bool {
        self.stop_save_timer();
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
                self.show_saved(&format!("{verb} · {name}"), Some(&saved.path));
                true
            }
            Ok(None) => true,
            Err(error) => {
                self.show_saved(tr!(SaveFailed), None);
                self.message(&tr!(SaveError, error = error), true);
                false
            }
        }
    }

    fn rename_project(&self, new_name: &str) -> Result<String, String> {
        self.cancel_drag();
        self.stop_save_timer();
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
                self.show_saved(&format!("{} · {name}", tr!(Saved)), Some(&path));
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

    fn show_saved(&self, message: &str, path: Option<&Path>) {
        if let Some(status) = self.save_status.upgrade() {
            status.set_label(message);
            let path = path.map(|path| path.to_string_lossy());
            status.set_tooltip_text(path.as_deref());
        }
    }

    fn exit_preview(&self) {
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
        if !self.save_now() {
            return Err(tr!(CurrentProjectUnsaved).into());
        }
        let project = match path {
            Some(path) => Project::open(path).map_err(|error| tr!(OpenError, error = error))?,
            None => Project::new(self.preferences.get().profile),
        };
        let detached = path.is_some() && project.path().is_none();
        if let Some(name) = project.name() {
            self.show_saved(&tr!(ProjectOpenedName, name = name), project.path());
        } else {
            self.show_saved(tr!(NewProject), None);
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
        if !self.save_now() {
            return Err(tr!(CurrentProjectUnsaved).into());
        }
        let mut project = Project::imported(imported.theme);
        project.set_name(imported.name);
        self.show_project(project);
        self.save_soon();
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
        self.save_soon();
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
        self.save_soon();
        Ok(tr!(BackgroundLoaded).into())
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
        self.cancel_drag();
        let mut project = self.project.borrow_mut();
        let profile = project.theme.profile;
        if !project.undo() {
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
        self.save_soon();
        self.message(tr!(ChangeUndone), false);
    }

    fn cancel_drag(&self) {
        if self.pan.take().is_some()
            && let Some(area) = self.area.upgrade()
        {
            area.set_cursor_from_name(None);
        }
        if let Some(drag) = self.drag.borrow_mut().take() {
            self.project.borrow_mut().theme = drag.before;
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
        self.save_soon();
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
        self.blocks.update(theme, inspected_block(theme, &selected));
        self.checks.update(theme);
        self.draw();
    }

    fn edit_block(self: &Rc<Self>, change: impl FnOnce(&mut Theme, Element) -> Result<(), String>) {
        if self.blocks.syncing.get() || self.preview.get().is_some() {
            return;
        }
        self.cancel_drag();
        let result = {
            let mut project = self.project.borrow_mut();
            let Some(element) = inspected_block(&project.theme, &self.selection.borrow()) else {
                return;
            };
            project.edit(|theme| change(theme, element))
        };
        match result {
            Ok(()) => {
                self.refresh();
                self.save_soon();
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
            self.save_soon();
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
                self.save_soon();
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
                self.save_soon();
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
        self.save_soon();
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
        self.save_soon();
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
                self.save_soon();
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
                self.save_soon();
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
        let placed = self.project.borrow_mut().edit(|theme| match tile {
            Tile::Metric(metric) => Ok(theme.place_metric(metric, point)),
            Tile::Label => Ok(theme.place_label(tr!(Label).into(), point)),
            Tile::Color(color) => {
                let selected = theme.element_at(point).ok_or(tr!(DropColor))?;
                theme.apply_color(selected, color)?;
                Ok(selected)
            }
            Tile::Presentation(presentation) => {
                let selected = theme.element_at(point).ok_or(tr!(DropStyleOnMetric))?;
                theme.apply_presentation(selected, presentation)?;
                Ok(selected)
            }
            Tile::Layer(_) => Err(tr!(DropLayerInList).to_owned()),
        })?;
        Ok(Some(placed))
    }
}

fn inspected_block(theme: &Theme, selected: &[Element]) -> Option<Element> {
    match selected {
        [block @ Element::Item(_)] => Some(*block),
        [.., block] if theme.is_single_group(selected) => Some(*block),
        _ => None,
    }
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
    style_row: gtk::Box,
    styles: gtk::DropDown,
    font_row: gtk::Box,
    fonts: gtk::DropDown,
    font_paths: RefCell<Vec<String>>,
    font_size_row: gtk::Box,
    font_size_auto: gtk::ToggleButton,
    font_size: gtk::SpinButton,
    anchor_row: gtk::Box,
    horizontal_anchor: gtk::DropDown,
    vertical_anchor: gtk::DropDown,
    color_row: gtk::Box,
    color: gtk::ColorButton,
    show_background: gtk::CheckButton,
    show_metric_label: gtk::CheckButton,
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

        let font_size_auto = gtk::ToggleButton::with_label(tr!(FontSizeAuto));
        font_size_auto.add_css_class("project-control");
        font_size_auto.set_tooltip_text(Some(tr!(FontSizeAutoHelp)));
        font_size_auto.set_focus_on_click(false);
        let font_size = gtk::SpinButton::with_range(1.0, 128.0, 1.0);
        font_size.set_width_chars(3);
        let size_controls = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        size_controls.append(&font_size_auto);
        size_controls.append(&font_size);
        let font_size_row = Self::field_row(tr!(BlockFontSize), &size_controls);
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
        let color_row = Self::field_row(tr!(BlockColor), &color);
        panel.append(&color_row);
        let show_background = gtk::CheckButton::with_label(tr!(ShowBlockBackground));
        let show_metric_label = gtk::CheckButton::with_label(tr!(ShowMetricLabel));
        panel.append(&show_background);
        panel.append(&show_metric_label);

        Self {
            panel,
            hint,
            name,
            text_row,
            entry,
            apply,
            style_row,
            styles,
            font_row,
            fonts,
            font_paths: RefCell::new(font_paths),
            font_size_row,
            font_size_auto,
            font_size,
            anchor_row,
            horizontal_anchor,
            vertical_anchor,
            color_row,
            color,
            show_background,
            show_metric_label,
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
                editor.edit_block(|theme, element| theme.set_label_text(element, &entry.text()));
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
                inspected_block(&project.theme, &selected)
                    .and_then(|element| project.theme.item(element))
                    .is_some_and(|item| match &item.content {
                        Content::Label(current) => current.as_str() != text.as_str(),
                        Content::Metric(..) => false,
                    })
            };
            if changed {
                editor.edit_block(|theme, element| theme.set_label_text(element, &text));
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
        self.styles.connect_selected_notify(move |picker| {
            if let Some(editor) = edit.upgrade()
                && let Some(metric) = editor.blocks.metric.get()
                && let Some(style) = compatible_styles(metric).nth(picker.selected() as usize)
            {
                editor.edit_block(|theme, element| theme.apply_presentation(element, style));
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
                editor.edit_block(|theme, element| theme.set_font(element, Some(&path)));
            }
        });
        let edit = Rc::downgrade(editor);
        let size_spin = self.font_size.downgrade();
        self.font_size_auto.connect_toggled(move |button| {
            let Some(editor) = edit.upgrade() else {
                return;
            };
            if editor.blocks.syncing.get() {
                return;
            }
            if button.is_active() {
                editor.edit_block(|theme, element| theme.set_font_size(element, None));
            } else if let Some(spin) = size_spin.upgrade() {
                let size = spin.value_as_int().clamp(1, 128);
                editor.edit_block(|theme, element| theme.set_font_size(element, Some(size)));
            }
        });
        let edit = Rc::downgrade(editor);
        let auto_toggle = self.font_size_auto.downgrade();
        self.font_size.connect_value_changed(move |spin| {
            let (Some(editor), Some(auto)) = (edit.upgrade(), auto_toggle.upgrade()) else {
                return;
            };
            if editor.blocks.syncing.get() || auto.is_active() {
                return;
            }
            let size = spin.value_as_int().clamp(1, 128);
            editor.edit_block(|theme, element| theme.set_font_size(element, Some(size)));
        });
        let edit = Rc::downgrade(editor);
        self.horizontal_anchor.connect_selected_notify(move |picker| {
            if let Some(editor) = edit.upgrade()
                && let Some(&align) = TextAlign::ALL.get(picker.selected() as usize)
            {
                editor.edit_block(|theme, element| theme.set_alignment(element, align));
            }
        });
        let edit = Rc::downgrade(editor);
        self.vertical_anchor.connect_selected_notify(move |picker| {
            if let Some(editor) = edit.upgrade()
                && let Some(&align) = VerticalAlign::ALL.get(picker.selected() as usize)
            {
                editor.edit_block(|theme, element| theme.set_vertical_alignment(element, align));
            }
        });
        let edit = Rc::downgrade(editor);
        self.color.connect_color_set(move |button| {
            if let Some(editor) = edit.upgrade() {
                let rgba = button.rgba();
                let color = [rgba.red(), rgba.green(), rgba.blue()]
                    .map(|channel| (channel * 255.0).round() as u8);
                editor.edit_block(|theme, element| theme.apply_color(element, color));
            }
        });
        let edit = Rc::downgrade(editor);
        self.show_background.connect_toggled(move |button| {
            if let Some(editor) = edit.upgrade() {
                editor.edit_block(|theme, element| {
                    let item = theme.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
                    item.show_background = button.is_active();
                    Ok(())
                });
            }
        });
        let edit = Rc::downgrade(editor);
        self.show_metric_label.connect_toggled(move |button| {
            if let Some(editor) = edit.upgrade() {
                editor.edit_block(|theme, element| {
                    let item = theme.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
                    item.show_metric_label = button.is_active();
                    Ok(())
                });
            }
        });
    }

    fn update(&self, theme: &Theme, element: Option<Element>) {
        self.syncing.set(true);
        let item = element.and_then(|element| theme.item(element));
        self.hint.set_visible(item.is_none());
        self.font_row.set_visible(item.is_some_and(Item::has_font));
        self.font_size_row
            .set_visible(item.is_some_and(Item::has_font_size));
        self.anchor_row.set_visible(item.is_some());
        self.color_row.set_visible(item.is_some());
        self.show_background
            .set_visible(item.is_some_and(|item| item.has_block_background()));
        self.show_metric_label
            .set_visible(item.is_some_and(|item| item.has_metric_label()));
        let content = item.map(|item| &item.content);
        self.text_row
            .set_visible(matches!(content, Some(Content::Label(_))));
        let metric = if let Some(Content::Metric(metric, _)) = content {
            Some(*metric)
        } else {
            None
        };
        self.style_row.set_visible(metric.is_some());
        self.name.set_visible(metric.is_some());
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
            None => {}
        }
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

            let explicit = item.explicit_font_size();
            self.font_size_auto.set_active(explicit.is_none());
            self.font_size.set_sensitive(explicit.is_some());
            let displayed_size = explicit.unwrap_or_else(|| current_auto_size(item));
            self.font_size.set_value(f64::from(displayed_size.clamp(1, 128)));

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
            let [red, green, blue] = item.color.map(|channel| f32::from(channel) / 255.0);
            self.color.set_rgba(&gdk::RGBA::new(red, green, blue, 1.0));
        }
        self.syncing.set(false);
    }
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
        Content::Metric(..) => 16,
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
    let title = label("Turing Screen Design", "brand-title");
    let save_status = label(tr!(NewProject), "save-status");
    save_status.set_ellipsize(gtk::pango::EllipsizeMode::End);
    save_status.set_max_width_chars(23);
    let titles = gtk::Box::new(gtk::Orientation::Vertical, 0);
    titles.append(&title);
    titles.append(&save_status);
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
    let undo = gio::SimpleAction::new("undo", None);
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
    let undo_button = graphic_button(Icon::Undo, tr!(Undo), false);
    undo_button.set_tooltip_text(Some(tr!(UndoHelp)));
    undo_button.set_action_name(Some("win.undo"));

    let preview_button = gtk::ToggleButton::new();
    preview_button.add_css_class("project-control");
    set_preview_button(&preview_button, false, false);

    let editor = Rc::new(Editor {
        project: RefCell::new(Project::new(preferences.profile)),
        preferences: Cell::new(preferences),
        drag: RefCell::new(None),
        save_timer: RefCell::new(None),
        undo_action: undo.clone(),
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
        save_status: save_status.downgrade(),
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
    connect_project_actions(app, &window, &files, &editor, &undo);
    append_open_export(&files, &window, &editor, &status);
    let preferences_button = ribbon_button(Icon::Settings, tr!(Settings));
    let edit = editor.clone();
    let owner = window.downgrade();
    let css = style.clone();
    preferences_button.connect_clicked(move |_| {
        if let Some(window) = owner.upgrade() {
            show_settings(&window, &edit, &css);
        }
    });
    let preferences_controls = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    preferences_controls.add_css_class("ribbon-menus");
    preferences_controls.append(&color_menu(&style, &editor));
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
    quick.append(&undo_button);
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
    ribbon.add_page(
        "home",
        tr!(RibbonHome),
        &[
            ribbon::group(tr!(RibbonProject), &home_files),
            ribbon::group(tr!(RibbonInsert), &home_insert),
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
    ribbon.add_page(
        "view",
        tr!(RibbonView),
        &[
            ribbon::group(tr!(RibbonScreen), &screen),
            ribbon::group(tr!(RibbonZoom), &zoom_controls(&editor, &zoom_level)),
            ribbon::group(tr!(Canvas), &outlines_button),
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
    let (workspace, tile_drop, file_drop) =
        build_workspace(&editor, &window, &area, &empty, &status);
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

fn connect_project_actions(
    app: &gtk::Application,
    window: &gtk::ApplicationWindow,
    controls: &gtk::Box,
    editor: &Rc<Editor>,
    undo: &gio::SimpleAction,
) {
    let edit = Rc::downgrade(editor);
    undo.connect_activate(move |_, _| {
        if let Some(editor) = edit.upgrade() {
            editor.undo();
        }
    });
    window.add_action(undo);
    app.set_accels_for_action("win.undo", &["<Primary>z"]);
    let new = ribbon_button(Icon::NewDocument, tr!(NewProject));
    let edit = editor.clone();
    new.connect_clicked(move |_| match edit.switch_project(None) {
        Ok(message) => edit.message(&message, false),
        Err(error) => edit.message(&error, true),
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
        if discard.get() || edit.save_now() {
            return glib::Propagation::Proceed;
        }
        let dialog = gtk::MessageDialog::builder()
            .transient_for(window)
            .modal(true)
            .message_type(gtk::MessageType::Error)
            .text(tr!(ProjectUnsaved))
            .secondary_text(tr!(UnsavedQuestion))
            .build();
        dialog.add_button(tr!(ReturnToProject), gtk::ResponseType::Cancel);
        dialog.add_button(tr!(CloseWithoutSaving), gtk::ResponseType::Reject);
        dialog.set_default_response(gtk::ResponseType::Cancel);
        let window = window.downgrade();
        let discard = discard.clone();
        dialog.connect_response(move |dialog, response| {
            dialog.close();
            if response == gtk::ResponseType::Reject
                && let Some(window) = window.upgrade()
            {
                discard.set(true);
                window.close();
            }
        });
        dialog.present();
        glib::Propagation::Stop
    });
}

#[derive(Clone, Copy)]
enum FileCommand {
    Open,
    Background,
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
            FileCommand::Export => {}
        }
        let editor = editor.clone();
        glib::spawn_future_local(async move {
            if chooser.run_future().await != gtk::ResponseType::Accept {
                return;
            }
            if let Some(editor) = editor.upgrade() {
                let result = chooser
                    .file()
                    .and_then(|file| file.path())
                    .ok_or_else(|| tr!(ChooseLocalPath).to_owned())
                    .and_then(|path| match command {
                        FileCommand::Open => editor.open_path(&path),
                        FileCommand::Background => editor.load_background(&path),
                        FileCommand::Export => editor.export_to(&path),
                    });
                match result {
                    Ok(message) => editor.message(&message, false),
                    Err(error) => editor.message(&error, true),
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
    let dialog = gtk::Dialog::builder()
        .title(tr!(RenameProjectTitle))
        .transient_for(window)
        .modal(true)
        .default_width(380)
        .resizable(false)
        .build();
    dialog.add_css_class("editor");
    dialog.add_button(tr!(Cancel), gtk::ResponseType::Cancel);
    dialog
        .add_button(tr!(RenameProject), gtk::ResponseType::Accept)
        .add_css_class("suggested-action");
    dialog.set_default_response(gtk::ResponseType::Accept);

    let current_name = editor.project.borrow().name().unwrap_or_default();
    let entry = gtk::Entry::builder()
        .text(&current_name)
        .activates_default(true)
        .max_length(100)
        .build();
    let caption = label(tr!(ProjectNameLabel), "section-title");
    caption.set_xalign(0.0);
    caption.set_mnemonic_widget(Some(&entry));
    let status = wrapping_label("", "status-error");
    status.set_visible(false);

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(18)
        .margin_bottom(12)
        .margin_start(20)
        .margin_end(20)
        .build();
    content.append(&caption);
    content.append(&entry);
    content.append(&status);
    dialog.content_area().append(&content);

    let edit = Rc::clone(editor);
    let entry_focus = entry.clone();
    dialog.connect_response(move |dialog, response| {
        if response == gtk::ResponseType::Accept {
            match edit.rename_project(&entry.text()) {
                Ok(name) => edit.message(&tr!(ProjectRenamed, name = name), false),
                Err(error) => {
                    status.set_label(&error);
                    status.set_visible(true);
                    return;
                }
            }
        }
        dialog.close();
    });
    dialog.present();
    entry_focus.grab_focus();
    entry_focus.select_region(0, -1);
}

fn show_settings(window: &gtk::ApplicationWindow, editor: &Rc<Editor>, style: &gtk::CssProvider) {
    let defaults = editor.preferences.get();
    let dialog = gtk::Dialog::builder()
        .title(tr!(Settings))
        .transient_for(window)
        .modal(true)
        .default_width(430)
        .resizable(false)
        .build();
    dialog.add_css_class("editor");
    dialog.add_button(tr!(Cancel), gtk::ResponseType::Cancel);
    dialog
        .add_button(tr!(SaveSettings), gtk::ResponseType::Accept)
        .add_css_class("suggested-action");
    dialog.set_default_response(gtk::ResponseType::Accept);

    let language = gtk::DropDown::from_strings(&LanguageChoice::ALL.map(LanguageChoice::label));
    language.set_selected(defaults.language as u32);
    let palette = gtk::DropDown::from_strings(&Palette::ALL.map(Palette::label));
    palette.set_selected(defaults.palette as u32);
    let screen = screen_menu();
    screen.set_selected(defaults.profile.screen().index());
    let orientation = orientation_menu();
    orientation.set_selected(u32::from(defaults.profile.is_landscape()));

    let rows = gtk::Grid::builder()
        .column_spacing(20)
        .row_spacing(10)
        .margin_top(18)
        .margin_bottom(12)
        .margin_start(20)
        .margin_end(20)
        .build();
    for (row, (title, control)) in [
        (tr!(Language), &language),
        (tr!(ColorTheme), &palette),
        (tr!(DefaultScreen), &screen),
        (tr!(DefaultOrientation), &orientation),
    ]
    .into_iter()
    .enumerate()
    {
        let caption = label(title, "section-title");
        caption.set_mnemonic_widget(Some(control));
        control.set_hexpand(true);
        rows.attach(&caption, 0, row as i32, 1, 1);
        rows.attach(control, 1, row as i32, 1, 1);
    }
    let note = wrapping_label(tr!(SettingsHelp), "secondary");
    note.set_margin_top(5);
    rows.attach(&note, 0, 4, 2, 1);
    let status = wrapping_label("", "status-error");
    status.set_visible(false);
    rows.attach(&status, 0, 5, 2, 1);
    dialog.content_area().append(&rows);

    let editor = editor.clone();
    let css = style.clone();
    dialog.connect_response(move |dialog, response| {
        if response == gtk::ResponseType::Accept {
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
            };
            if let Err(error) = editor.save_preferences(preferences, &css) {
                status.set_label(&tr!(SettingsSaveError, error = error));
                status.set_visible(true);
                return;
            }
        }
        dialog.close();
    });
    dialog.present();
}

fn color_menu(style: &gtk::CssProvider, editor: &Rc<Editor>) -> gtk::MenuButton {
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
        option.set_active(color == editor.preferences.get().palette);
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
        let provider = style.clone();
        let edit = Rc::downgrade(editor);
        let popover = popup.downgrade();
        option.connect_toggled(move |option| {
            if !option.is_active() {
                return;
            }
            if let Some(editor) = edit.upgrade() {
                let mut preferences = editor.preferences.get();
                if preferences.palette == color {
                    return;
                }
                preferences.palette = color;
                match editor.save_preferences(preferences, &provider) {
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
                if palette == editor.preferences.get().palette {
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
    panel.set_width_request(224);
    panel.set_hexpand(false);
    panel.add_css_class("inspector");
    let layer_panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
    layer_panel.append(&section_heading(Icon::Layers, tr!(Layers)));
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(60)
        .vexpand(true)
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

    let drag_styles = gtk::Expander::new(Some(tr!(DragAppearance)));
    let swatches = gtk::Box::new(gtk::Orientation::Vertical, 6);
    swatches.set_margin_top(6);
    drag_styles.set_child(Some(&swatches));

    let formats = gtk::Grid::builder()
        .row_spacing(5)
        .column_spacing(5)
        .column_homogeneous(true)
        .build();
    for (index, presentation) in Presentation::ALL.into_iter().enumerate() {
        let tile = gtk::Box::new(gtk::Orientation::Vertical, 2);
        tile.add_css_class("format-tile");
        tile.append(&format_icon(presentation));
        tile.append(&centered_label(presentation.label()));
        tile.set_tooltip_text(Some(tr!(DropMetricStyle)));
        make_draggable(&tile, Tile::Presentation(presentation));
        formats.attach(&tile, (index % 2) as i32, (index / 2) as i32, 1, 1);
    }
    swatches.append(&formats);
    let colors = gtk::Box::new(gtk::Orientation::Horizontal, 7);
    for (class, name, color) in [
        ("ice", tr!(White), [230, 242, 255]),
        ("blue", tr!(Blue), [142, 175, 255]),
        ("mint", tr!(Mint), [119, 227, 189]),
        ("gold", tr!(Gold), [255, 202, 123]),
        ("rose", tr!(Pink), [255, 157, 179]),
    ] {
        let swatch = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        swatch.add_css_class("swatch");
        swatch.add_css_class(class);
        swatch.set_tooltip_text(Some(name));
        make_draggable(&swatch, Tile::Color(color));
        colors.append(&swatch);
    }
    swatches.append(&colors);
    properties.append(&drag_styles);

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
    editor: &Rc<Editor>,
    window: &gtk::ApplicationWindow,
    area: &gtk::DrawingArea,
    empty: &gtk::Box,
    status: &gtk::Label,
) -> (gtk::Box, gtk::DropTarget, gtk::DropTargetAsync) {
    let workspace = gtk::Box::new(gtk::Orientation::Vertical, 7);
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
        let mode = match preview.preview.get() {
            Some(scenario) => CanvasMode::Preview(scenario),
            None => CanvasMode::Editing {
                selected: &selection,
                guides: preview.guides.get(),
                issues: &affected,
                outlines: preview.show_outlines.get(),
            },
        };
        if let Err(error) = draw_editor(context, theme, viewport, mode) {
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
    empty.set_can_target(false);
    empty.set_halign(gtk::Align::Center);
    empty.set_valign(gtk::Align::Center);
    empty.add_css_class("empty");
    let image = icon(Icon::Image, 28);
    empty.append(&image);
    empty.append(&label(tr!(DropImageOrItem), "empty-text"));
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
    let canvas_ref = canvas.downgrade();
    let file_target = add_file_drop(&canvas, status, move |path, x, y| {
        if edit.preview.get().is_some() {
            return Err(tr!(ExitPreviewToEdit).into());
        }
        let canvas = canvas_ref.upgrade().ok_or(tr!(CanvasClosed))?;
        if project::is_project(&path) {
            return edit.switch_project(Some(&path));
        }
        if theme_import::is_theme(&path) {
            return edit.import_theme(&path);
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
            return edit.load_background(&path);
        }
        edit.cancel_drag();
        let selection = edit
            .project
            .borrow_mut()
            .edit(|theme| theme.drop_label(&path, point))?;
        edit.select(Some(selection));
        edit.refresh();
        edit.save_soon();
        Ok(tr!(LabelLoaded).into())
    });
    canvas.set_vexpand(true);
    workspace.append(&canvas);
    (workspace, target, file_target)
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
    hit: CanvasHit,
    scale: f64,
    group: Vec<(Element, Rect)>,
    aspect_locked: bool,
    before: Theme,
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
        if modifiers == gdk::ModifierType::CONTROL_MASK && matches!(key, gdk::Key::d | gdk::Key::D)
        {
            if edit.selection.borrow().is_empty() {
                return glib::Propagation::Proceed;
            }
            edit.duplicate_selection();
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
        edit.save_soon();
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
        *edit.drag.borrow_mut() = hit.map(|hit| {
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
                hit,
                scale: viewport.scale,
                group,
                aspect_locked: edit.aspect_locked(&project.theme, &members),
                before: project.theme.clone(),
            }
        });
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
            let mut project = edit.project.borrow_mut();
            let theme = &mut project.theme;
            match drag.hit {
                CanvasHit::ResizeGroup(bounds) => {
                    theme.resize_group(bounds, &drag.group, delta, drag.aspect_locked)
                }
                CanvasHit::ResizeElement(element, original) => {
                    theme.resize_element(element, original, delta, drag.aspect_locked)
                }
                CanvasHit::Move(..) if !drag.group.is_empty() => {
                    theme.move_group(&drag.group, delta)
                }
                CanvasHit::Move(element, mut rect) => {
                    rect.position.x += delta.x;
                    rect.position.y += delta.y;
                    edit.guides.set(theme.move_element(element, rect));
                }
            }
            edit.update_geometry(theme, &edit.selection.borrow());
            edit.checks.update(theme);
            edit.draw();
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
        if let Some(drag) = edit.drag.borrow_mut().take() {
            if let CanvasHit::Move(element, _) = drag.hit
                && !drag.group.is_empty()
                && dx.abs() < 1.0
                && dy.abs() < 1.0
            {
                edit.select(Some(element));
            }
            edit.project.borrow_mut().record(drag.before);
        }
        edit.guides.set(Guides::default());
        edit.draw();
        edit.save_soon();
        if let Some(widget) = gesture.widget() {
            widget.set_cursor_from_name(None);
        }
    });
    let edit = editor.clone();
    gesture.connect_cancel(move |_, _| {
        edit.cancel_drag();
        edit.save_soon();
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
        Cpu => (Icon::Cpu, "tone-cpu"),
        CpuFrequency => (Icon::CpuFrequency, "tone-cpu"),
        Gpu => (Icon::Gpu, "tone-gpu"),
        GpuMemoryUsed => (Icon::GpuMemory, "tone-gpu"),
        CpuTemperature | GpuTemperature => (Icon::Temperature, "tone-temperature"),
        CpuFan | GpuFan => (Icon::Fan, "tone-temperature"),
        Ram | RamUsed | RamFree | RamTotal => (Icon::Memory, "tone-memory"),
        DiskPercent | DiskUsed | DiskFree | DiskTotal => (Icon::Disk, "tone-disk"),
        EthernetDownload => (Icon::NetworkDownload, "tone-network"),
        EthernetUpload => (Icon::NetworkUpload, "tone-network"),
        WifiDownload => (Icon::WifiDownload, "tone-network"),
        WifiUpload => (Icon::WifiUpload, "tone-network"),
        Date => (Icon::Calendar, ""),
        Time => (Icon::Clock, ""),
        Uptime => (Icon::Uptime, ""),
    }
}

fn icon(glyph: Icon, size: i32) -> gtk::DrawingArea {
    icons::widget(glyph, size)
}

fn format_icon(presentation: Presentation) -> gtk::DrawingArea {
    let glyph = gtk::DrawingArea::builder()
        .content_width(18)
        .content_height(18)
        .halign(gtk::Align::Center)
        .build();
    glyph.add_css_class("format-glyph");
    glyph.set_draw_func(move |area, context, width, height| {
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
        match presentation {
            Presentation::Value => {
                for x in [7.0, 12.0] {
                    context.move_to(x + 1.0, 3.0);
                    context.line_to(x - 1.0, 15.0);
                }
                for y in [6.8, 11.2] {
                    context.move_to(3.0, y);
                    context.line_to(15.0, y);
                }
            }
            Presentation::Bar => {
                context.rectangle(2.0, 5.0, 14.0, 8.0);
                context.move_to(4.5, 9.0);
                context.line_to(10.5, 9.0);
            }
            Presentation::Radial => {
                context.arc(9.0, 9.0, 5.6, 0.0, std::f64::consts::TAU);
            }
            Presentation::History => {
                context.move_to(2.0, 12.5);
                context.line_to(6.0, 8.0);
                context.line_to(10.5, 11.0);
                context.line_to(16.0, 4.0);
            }
        }
        if let Err(error) = context.stroke() {
            eprintln!("{}", tr!(IconError, error = error));
        }
    });
    glyph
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
    label.set_label(message);
    label.set_visible(!message.is_empty());
    label.set_tooltip_text((!message.is_empty()).then_some(message));
    if error {
        label.add_css_class("status-error");
    } else {
        label.remove_css_class("status-error");
    }
}
