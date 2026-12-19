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
use crate::project::{self, Project};
use crate::render::{CanvasZoom, Viewport, draw_editor};
use crate::settings::{LanguageChoice, Preferences};
use crate::theme::{
    Axis, Color, Content, Edge, Element, GeometryField, Guides, Metric, ObjectOperation, Point,
    Presentation, Profile, Rect, ScreenFormat, Size, Theme,
};
use crate::theme_import;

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
    Layer(Element),
}

#[derive(Clone, Copy)]
enum ObjectCommand {
    Arrange(ObjectOperation),
    Distribute(Axis),
    Group,
    Ungroup,
}

struct Editor {
    project: RefCell<Project>,
    preferences: Cell<Preferences>,
    drag: RefCell<Option<Drag>>,
    save_timer: RefCell<Option<glib::SourceId>>,
    undo_action: gio::SimpleAction,
    group_action: gio::SimpleAction,
    ungroup_action: gio::SimpleAction,
    selection: RefCell<Vec<Element>>,
    object_controls: glib::WeakRef<gtk::Box>,
    distribute_menu: glib::WeakRef<gtk::MenuButton>,
    selection_hint: glib::WeakRef<gtk::Label>,
    geometry: [glib::WeakRef<gtk::Entry>; 4],
    aspect_lock: glib::WeakRef<gtk::ToggleButton>,
    temporary_aspect_lock: Cell<bool>,
    syncing_geometry: Cell<bool>,
    guides: Cell<Guides>,
    zoom: Cell<CanvasZoom>,
    zoom_level: glib::WeakRef<gtk::Label>,
    space_held: Cell<bool>,
    pan: Cell<Option<CanvasZoom>>,
    area: glib::WeakRef<gtk::DrawingArea>,
    empty: glib::WeakRef<gtk::Box>,
    profile: glib::WeakRef<gtk::Label>,
    profile_menu: glib::WeakRef<gtk::DropDown>,
    orientation_menu: glib::WeakRef<gtk::DropDown>,
    save_status: glib::WeakRef<gtk::Label>,
    layers: glib::WeakRef<gtk::Box>,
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
        self.undo_action.set_enabled(project.can_undo());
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
        match self.project.borrow_mut().save(&project::directory()) {
            Ok(Some(saved)) => {
                let name = saved.path.file_stem().unwrap_or_default().to_string_lossy();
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

    fn show_saved(&self, message: &str, path: Option<&Path>) {
        if let Some(status) = self.save_status.upgrade() {
            status.set_label(message);
            let path = path.map(|path| path.to_string_lossy());
            status.set_tooltip_text(path.as_deref());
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
        if let Some(path) = project.path() {
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            self.show_saved(&tr!(ProjectOpenedName, name = name), Some(path));
        } else {
            self.show_saved(tr!(NewProject), None);
        }
        let message = if path.is_some() {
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
        self.show_project(Project::imported(imported.theme));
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
        let directory = export::export(&self.project.borrow().theme, path)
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
        self.temporary_aspect_lock.set(true);
        self.zoom.set(CanvasZoom::default());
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
            empty.set_visible(theme.is_empty());
        }
        if let Some(layers) = self.layers.upgrade() {
            while let Some(row) = layers.first_child() {
                layers.remove(&row);
            }
            for item in theme.items.iter().rev() {
                let glyph = match item.content {
                    Content::Label(_) => "format-text-plaintext-symbolic",
                    Content::Metric(metric, _) => metric_appearance(metric).0,
                };
                layers.append(&layer_row(
                    self,
                    item.element(),
                    &item.name(),
                    glyph,
                    item.group,
                ));
            }
            if theme.background.is_some() {
                layers.append(&layer_row(
                    self,
                    Element::Background,
                    tr!(Background),
                    "image-x-generic-symbolic",
                    None,
                ));
            }
            if theme.is_empty() {
                layers.append(&wrapping_label(tr!(EmptyLayers), "secondary"));
            }
        }
        self.undo_action.set_enabled(project.can_undo());
        drop(project);
        for (menu, index) in [
            (&self.profile_menu, current.screen().index()),
            (&self.orientation_menu, u32::from(current.is_landscape())),
        ] {
            if let Some(menu) = menu.upgrade()
                && menu.selected() != index
            {
                menu.set_selected(index);
            }
        }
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
        if let Some(layers) = self.layers.upgrade() {
            let ordered = theme
                .items
                .iter()
                .rev()
                .map(|item| item.element())
                .chain(theme.background.as_ref().map(|_| Element::Background));
            let mut row = layers.first_child();
            for element in ordered {
                if let Some(widget) = row {
                    if selected.contains(&element) {
                        widget.add_css_class("selected-layer");
                    } else {
                        widget.remove_css_class("selected-layer");
                    }
                    if selected.len() > 1 && selected.last() == Some(&element) {
                        widget.add_css_class("reference-layer");
                    } else {
                        widget.remove_css_class("reference-layer");
                    }
                    row = widget.next_sibling();
                }
            }
        }
        let multiple = selected.len() > 1;
        let single_group = multiple && theme.is_single_group(&selected);
        self.group_action.set_enabled(multiple && !single_group);
        self.ungroup_action.set_enabled(
            selected
                .iter()
                .any(|&element| theme.group_of(element).is_some()),
        );
        if let Some(controls) = self.object_controls.upgrade() {
            controls.set_sensitive(multiple);
        }
        if let Some(menu) = self.distribute_menu.upgrade() {
            menu.set_sensitive(selected.len() >= 3);
        }
        if let Some(hint) = self.selection_hint.upgrade() {
            let reference = selected
                .last()
                .and_then(|element| theme.items.iter().find(|item| item.element() == *element));
            if multiple && let Some(reference) = reference {
                let text = if single_group {
                    tr!(GroupStatus, count = selected.len(), item = reference.name())
                } else {
                    tr!(
                        SelectionStatus,
                        count = selected.len(),
                        item = reference.name()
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
        self.draw();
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

pub fn build(app: &gtk::Application, preferences: Preferences) {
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
    let mark = icon("video-display-symbolic", 20);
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
    let orientations = orientation_menu();
    let zoom_level = label("", "secondary");
    zoom_level.set_width_chars(6);
    zoom_level.set_xalign(1.0);
    zoom_level.set_tooltip_text(Some(tr!(ZoomTooltip)));
    let undo = gio::SimpleAction::new("undo", None);
    let layers = gtk::Box::new(gtk::Orientation::Vertical, 5);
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

    let object_controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let distribute_menu = graphic_menu("view-dual-symbolic", tr!(Distribute));
    distribute_menu.set_tooltip_text(Some(tr!(DistributeHelp)));
    let selection_hint = label("", "secondary");
    selection_hint.set_ellipsize(gtk::pango::EllipsizeMode::End);
    selection_hint.set_max_width_chars(40);
    selection_hint.set_hexpand(true);
    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    toolbar.add_css_class("object-toolbar");
    let undo_button = graphic_button("edit-undo-symbolic", tr!(Undo), false);
    undo_button.set_tooltip_text(Some(tr!(UndoHelp)));
    undo_button.set_action_name(Some("win.undo"));
    toolbar.append(&undo_button);
    toolbar.append(&object_controls);

    let editor = Rc::new(Editor {
        project: RefCell::new(Project::new(preferences.profile)),
        preferences: Cell::new(preferences),
        drag: RefCell::new(None),
        save_timer: RefCell::new(None),
        undo_action: undo.clone(),
        group_action: gio::SimpleAction::new("group-selection", None),
        ungroup_action: gio::SimpleAction::new("ungroup-selection", None),
        selection: RefCell::new(Vec::new()),
        object_controls: object_controls.downgrade(),
        distribute_menu: distribute_menu.downgrade(),
        selection_hint: selection_hint.downgrade(),
        geometry: geometry.each_ref().map(|label| label.downgrade()),
        aspect_lock: aspect_lock.downgrade(),
        temporary_aspect_lock: Cell::new(true),
        syncing_geometry: Cell::new(false),
        guides: Cell::new(Guides::default()),
        zoom: Cell::new(CanvasZoom::default()),
        zoom_level: zoom_level.downgrade(),
        space_held: Cell::new(false),
        pan: Cell::new(None),
        area: area.downgrade(),
        empty: empty.downgrade(),
        profile: profile.downgrade(),
        profile_menu: profiles.downgrade(),
        orientation_menu: orientations.downgrade(),
        save_status: save_status.downgrade(),
        layers: layers.downgrade(),
        status: status.downgrade(),
    });
    let edit = editor.clone();
    profiles.connect_selected_notify(move |menu| {
        if let Some(screen) = ScreenFormat::all().nth(menu.selected() as usize) {
            let current = edit.project.borrow().theme.profile;
            edit.change_profile(Profile::new(screen, current.is_landscape()));
        }
    });
    let edit = editor.clone();
    orientations.connect_selected_notify(move |menu| {
        if menu.selected() < 2 {
            let current = edit.project.borrow().theme.profile;
            edit.change_profile(Profile::new(current.screen(), menu.selected() == 1));
        }
    });

    connect_project_actions(app, &window, &header, &editor, &undo);
    let export = graphic_button("document-save-symbolic", tr!(Export), true);
    export.add_css_class("export-target");
    export.set_tooltip_text(Some(tr!(ExportHelp)));
    connect_file_button(&export, &window, &editor, FileCommand::Export);
    let edit = editor.clone();
    add_file_drop(&export, &status, move |path, _, _| edit.export_to(&path));
    header.pack_end(&export);
    let open = graphic_button("folder-open-symbolic", tr!(Open), true);
    open.set_tooltip_text(Some(tr!(OpenHelp)));
    connect_file_button(&open, &window, &editor, FileCommand::Open);
    header.pack_end(&open);
    header.pack_end(&color_menu(&style, &editor));
    header.pack_end(&orientations);
    header.pack_end(&profiles);
    let preferences_button = graphic_button("preferences-system-symbolic", tr!(Settings), false);
    let edit = editor.clone();
    let owner = window.downgrade();
    let css = style.clone();
    preferences_button.connect_clicked(move |_| {
        if let Some(window) = owner.upgrade() {
            show_settings(&window, &edit, &css);
        }
    });
    header.pack_start(&preferences_button);

    let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.set_vexpand(true);
    add_object_controls(&editor, &object_controls, &distribute_menu);
    add_group_controls(&editor, &window, &object_controls);
    let workspace = build_workspace(&editor, &window, &area, &empty, &toolbar, &status);
    let footer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    footer.append(&profile);
    selection_hint.set_xalign(1.0);
    footer.append(&selection_hint);
    footer.append(&zoom_level);
    let fit = graphic_button("zoom-fit-best-symbolic", tr!(Fit), true);
    fit.set_tooltip_text(Some(tr!(FitHelp)));
    fit.set_focus_on_click(false);
    let edit = editor.clone();
    fit.connect_clicked(move |_| edit.set_zoom(CanvasZoom::default()));
    footer.append(&fit);
    workspace.append(&footer);
    body.append(&workspace);
    body.append(&build_inspector(&editor, &layers, &geometry, &aspect_lock));
    layout.append(&body);
    layout.append(&build_dock(&window, &editor, &status));
    editor.refresh();
    window.set_child(Some(&layout));
    window.present();
}

fn connect_project_actions(
    app: &gtk::Application,
    window: &gtk::ApplicationWindow,
    header: &gtk::HeaderBar,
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
    let new = graphic_button("document-new-symbolic", tr!(NewProject), false);
    let edit = editor.clone();
    new.connect_clicked(move |_| match edit.switch_project(None) {
        Ok(message) => edit.message(&message, false),
        Err(error) => edit.message(&error, true),
    });
    header.pack_start(&new);
    let projects = graphic_button("folder-symbolic", tr!(ProjectsFolder), false);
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
    header.pack_start(&projects);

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
                        FileCommand::Open if project::is_project(&path) => {
                            editor.switch_project(Some(&path))
                        }
                        FileCommand::Open => editor.import_theme(&path),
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
    let menu = graphic_menu("color-select-symbolic", tr!(Colors));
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

fn build_dock(
    window: &gtk::ApplicationWindow,
    editor: &Rc<Editor>,
    status: &gtk::Label,
) -> gtk::Box {
    use Metric::*;
    let dock = gtk::Box::new(gtk::Orientation::Vertical, 7);
    dock.add_css_class("module-dock");
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let name = section_heading("view-grid-symbolic", tr!(DraggableBlocks));
    name.set_hexpand(true);
    heading.append(&name);

    let pages: [(&str, &[Metric]); 5] = [
        (
            tr!(Essentials),
            &[Cpu, CpuTemperature, Ram, Gpu, DiskPercent, EthernetDownload],
        ),
        (
            tr!(CpuAndGpu),
            &[
                Cpu,
                CpuFrequency,
                CpuTemperature,
                CpuFan,
                Gpu,
                GpuTemperature,
                GpuFan,
            ],
        ),
        (
            tr!(MemoryAndDisk),
            &[
                Ram,
                RamUsed,
                RamFree,
                RamTotal,
                DiskPercent,
                DiskUsed,
                DiskFree,
                DiskTotal,
            ],
        ),
        (
            tr!(Network),
            &[EthernetDownload, EthernetUpload, WifiDownload, WifiUpload],
        ),
        (tr!(DateAndTime), &[Date, Time, Uptime]),
    ];
    let categories = gtk::DropDown::from_strings(&pages.map(|(title, _)| title));
    categories.set_tooltip_text(Some(tr!(BlockCategory)));
    heading.append(&categories);
    dock.append(&heading);
    let stack = gtk::Stack::new();
    for (index, (title, metrics)) in pages.into_iter().enumerate() {
        let tiles = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .activate_on_single_click(false)
            .homogeneous(true)
            .min_children_per_line(4)
            .max_children_per_line(8)
            .column_spacing(7)
            .row_spacing(6)
            .build();
        for &metric in metrics {
            let (glyph, tone) = metric_appearance(metric);
            tiles.append(&module_tile(
                metric.label(),
                glyph,
                tone,
                Tile::Metric(metric),
            ));
        }
        if index == 0 {
            tiles.append(&module_tile(
                tr!(Label),
                "format-text-plaintext-symbolic",
                "",
                Tile::Label,
            ));
            let background = gtk::Button::new();
            background.add_css_class("module-tile");
            background.set_child(Some(&module_face(
                tr!(Background),
                "image-x-generic-symbolic",
                "",
            )));
            background.set_tooltip_text(Some(tr!(BackgroundHelp)));
            connect_file_button(&background, window, editor, FileCommand::Background);
            tiles.append(&background);
        }
        stack.add_named(&tiles, Some(title));
    }
    let deck = stack.downgrade();
    categories.connect_selected_notify(move |picker| {
        if let Some(stack) = deck.upgrade()
            && let Some((title, _)) = pages.get(picker.selected() as usize)
        {
            stack.set_visible_child_name(title);
        }
    });
    dock.append(&stack);
    dock.append(status);
    dock
}

fn build_inspector(
    editor: &Rc<Editor>,
    layers: &gtk::Box,
    geometry: &[gtk::Entry; 4],
    aspect_lock: &gtk::ToggleButton,
) -> gtk::Box {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 9);
    panel.set_width_request(224);
    panel.set_hexpand(false);
    panel.add_css_class("inspector");
    panel.append(&section_heading("view-list-symbolic", tr!(Layers)));
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .min_content_height(60)
        .vexpand(true)
        .child(layers)
        .build();
    panel.append(&scroll);
    let trash = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    trash.add_css_class("trash-target");
    trash.append(&icon("user-trash-symbolic", 15));
    trash.append(&label(tr!(DropToDelete), "trash-label"));
    let target = gtk::DropTarget::new(Tile::static_type(), gdk::DragAction::COPY);
    let edit = editor.clone();
    target.connect_drop(move |_, value, _, _| {
        let Ok(Tile::Layer(element)) = value.get::<Tile>() else {
            return false;
        };
        edit.remove_elements(&[element]);
        true
    });
    trash.add_controller(target);
    panel.append(&trash);
    panel.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    panel.append(&section_heading(
        "preferences-system-symbolic",
        tr!(Appearance),
    ));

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
    panel.append(&formats);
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
    panel.append(&colors);

    panel.append(&section_heading(
        "document-page-setup-symbolic",
        tr!(Geometry),
    ));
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
    panel.append(&bounds);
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

fn add_object_controls(
    editor: &Rc<Editor>,
    controls: &gtk::Box,
    distribute_menu: &gtk::MenuButton,
) {
    use ObjectCommand::{Arrange, Distribute};
    use ObjectOperation::{Horizontal, SameHeight, SameSize, SameWidth, Vertical};
    for (menu_button, choices) in [
        (
            graphic_menu("format-justify-left-symbolic", tr!(Align)),
            &[
                (tr!(AlignLeft), Arrange(Horizontal(Edge::Start))),
                (tr!(CenterHorizontally), Arrange(Horizontal(Edge::Center))),
                (tr!(AlignRight), Arrange(Horizontal(Edge::End))),
                (tr!(AlignTop), Arrange(Vertical(Edge::Start))),
                (tr!(CenterVertically), Arrange(Vertical(Edge::Center))),
                (tr!(AlignBottom), Arrange(Vertical(Edge::End))),
            ][..],
        ),
        (
            graphic_menu("view-fullscreen-symbolic", tr!(SameSize)),
            &[
                (tr!(CopyWidth), Arrange(SameWidth)),
                (tr!(CopyHeight), Arrange(SameHeight)),
                (tr!(CopySize), Arrange(SameSize)),
            ][..],
        ),
        (
            distribute_menu.clone(),
            &[
                (tr!(Horizontally), Distribute(Axis::Horizontal)),
                (tr!(Vertically), Distribute(Axis::Vertical)),
            ][..],
        ),
    ] {
        let menu = gtk::Popover::new();
        menu.add_css_class("object-menu");
        let entries = gtk::Box::new(gtk::Orientation::Vertical, 0);
        for &(name, command) in choices {
            let button = gtk::Button::with_label(name);
            button.add_css_class("flat");
            let edit = Rc::downgrade(editor);
            let popup = menu.downgrade();
            button.connect_clicked(move |_| {
                if let Some(popup) = popup.upgrade() {
                    popup.popdown();
                }
                if let Some(editor) = edit.upgrade() {
                    editor.apply_object_command(command);
                }
            });
            entries.append(&button);
        }
        menu.set_child(Some(&entries));
        menu_button.set_popover(Some(&menu));
        controls.append(&menu_button);
    }
}

fn add_group_controls(editor: &Rc<Editor>, window: &gtk::ApplicationWindow, controls: &gtk::Box) {
    let entries = gio::Menu::new();
    for (action, command, name) in [
        (
            &editor.group_action,
            ObjectCommand::Group,
            tr!(GroupObjects),
        ),
        (&editor.ungroup_action, ObjectCommand::Ungroup, tr!(Ungroup)),
    ] {
        let edit = Rc::downgrade(editor);
        action.connect_activate(move |_, _| {
            if let Some(editor) = edit.upgrade() {
                editor.apply_object_command(command);
            }
        });
        window.add_action(action);
        entries.append(Some(name), Some(&format!("win.{}", action.name())));
    }
    let menu = gtk::PopoverMenu::from_model(Some(&entries));
    menu.add_css_class("object-menu");
    let button = graphic_menu("insert-link-symbolic", tr!(Group));
    button.set_popover(Some(&menu));
    controls.append(&button);
}

fn build_workspace(
    editor: &Rc<Editor>,
    window: &gtk::ApplicationWindow,
    area: &gtk::DrawingArea,
    empty: &gtk::Box,
    toolbar: &gtk::Box,
    status: &gtk::Label,
) -> gtk::Box {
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
    heading.append(toolbar);
    workspace.append(&heading);

    let preview = editor.clone();
    area.set_draw_func(move |_, context, width, height| {
        let project = preview.project.borrow();
        let theme = &project.theme;
        let viewport = preview
            .zoom
            .get()
            .viewport(Size::new(width, height), theme.profile.size());
        if let Err(error) = draw_editor(
            context,
            theme,
            viewport,
            &preview.selection.borrow(),
            preview.guides.get(),
        ) {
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
    let image = gtk::Image::from_icon_name("image-x-generic-symbolic");
    image.set_pixel_size(28);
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
        match edit.place_tile(tile, point, viewport.contains(point)) {
            Ok(selection) => {
                edit.select(selection);
                edit.refresh();
                if let Some(area) = edit.area.upgrade() {
                    area.grab_focus();
                }
                edit.save_soon();
                edit.message("", false);
                true
            }
            Err(error) => {
                edit.message(&error, true);
                false
            }
        }
    });
    canvas.add_controller(target);
    let edit = editor.clone();
    let canvas_ref = canvas.downgrade();
    add_file_drop(&canvas, status, move |path, x, y| {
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
    workspace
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
            let cursor = pointer
                .get()
                .unwrap_or((f64::from(area.width) / 2.0, f64::from(area.height) / 2.0));
            let screen = edit.project.borrow().theme.profile.size();
            edit.set_zoom(edit.zoom.get().scrolled(area, screen, cursor, dy));
        }
        glib::Propagation::Stop
    });
    canvas.add_controller(scroll);

    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let edit = editor.clone();
    let window_ref = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, state| {
        if key != gdk::Key::space
            || !(state & gtk::accelerator_get_default_mod_mask()).is_empty()
            || !motion.contains_pointer()
            || window_ref
                .upgrade()
                .and_then(|window| GtkWindowExt::focus(&window))
                .is_some_and(|focus| focus.is::<gtk::Editable>())
        {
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
            edit.pan.take();
        }
    });
}

fn connect_canvas_keys(area: &gtk::DrawingArea, editor: &Rc<Editor>) {
    let keys = gtk::EventControllerKey::new();
    let edit = editor.clone();
    keys.connect_key_pressed(move |_, key, _, state| {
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

fn layer_row(
    editor: &Rc<Editor>,
    element: Element,
    text: &str,
    glyph: &str,
    group: Option<i32>,
) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 7);
    row.add_css_class("layer-row");
    row.set_tooltip_text(Some(text));
    row.append(&icon(glyph, 15));
    let text = label(text, "layer-name");
    text.set_hexpand(true);
    text.set_ellipsize(gtk::pango::EllipsizeMode::End);
    text.set_max_width_chars(18);
    row.append(&text);
    if let Some(group) = group {
        let indicator = icon("insert-link-symbolic", 13);
        indicator.add_css_class("group-icon");
        indicator.set_tooltip_text(Some(&tr!(GroupId, group = group)));
        row.append(&indicator);
    }
    row.append(&gtk::Image::from_icon_name("list-drag-handle-symbolic"));
    make_draggable(&row, Tile::Layer(element));
    let click = gtk::GestureClick::new();
    let edit = editor.clone();
    click.connect_released(move |click, _, _, _| {
        if let Some(area) = edit.area.upgrade() {
            area.grab_focus();
        }
        if click
            .current_event_state()
            .contains(gdk::ModifierType::CONTROL_MASK)
        {
            edit.toggle_selection(element);
        } else {
            edit.select(Some(element));
        }
    });
    row.add_controller(click);
    let target = gtk::DropTarget::new(Tile::static_type(), gdk::DragAction::COPY);
    let edit = editor.clone();
    target.connect_drop(move |target, value, _, y| {
        let Ok(Tile::Layer(source @ Element::Item(_))) = value.get::<Tile>() else {
            return false;
        };
        let above = target
            .widget()
            .is_some_and(|row| y < f64::from(row.height()) / 2.0);
        edit.cancel_drag();
        edit.project
            .borrow_mut()
            .change(|theme| theme.reorder(source, element, above));
        edit.select(Some(source));
        edit.refresh();
        edit.save_soon();
        true
    });
    row.add_controller(target);
    row
}

fn metric_appearance(metric: Metric) -> (&'static str, &'static str) {
    use Metric::*;
    match metric {
        Cpu => ("emblem-system-symbolic", "tone-cpu"),
        CpuFrequency => ("power-profile-performance-symbolic", "tone-cpu"),
        Gpu => ("video-display-symbolic", "tone-gpu"),
        CpuTemperature | GpuTemperature => ("weather-clear-symbolic", "tone-temperature"),
        CpuFan | GpuFan => ("weather-windy-symbolic", "tone-temperature"),
        Ram | RamUsed | RamFree | RamTotal => ("media-flash-symbolic", "tone-memory"),
        DiskPercent | DiskUsed | DiskFree | DiskTotal => ("drive-harddisk-symbolic", "tone-disk"),
        EthernetDownload => ("network-receive-symbolic", "tone-network"),
        EthernetUpload => ("network-transmit-symbolic", "tone-network"),
        WifiDownload | WifiUpload => ("network-wireless-signal-excellent-symbolic", "tone-network"),
        Date => ("x-office-calendar-symbolic", ""),
        Time | Uptime => ("preferences-system-time-symbolic", ""),
    }
}

fn icon(name: &str, size: i32) -> gtk::Image {
    let image = gtk::Image::from_icon_name(name);
    image.set_pixel_size(size);
    image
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

fn graphic_label(glyph: &str, text: &str, show_text: bool) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.set_halign(gtk::Align::Center);
    content.append(&icon(glyph, 16));
    if show_text {
        content.append(&label(text, "control-label"));
    }
    content
}

fn graphic_button(glyph: &str, text: &str, show_text: bool) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("project-control");
    button.set_child(Some(&graphic_label(glyph, text, show_text)));
    button.set_tooltip_text(Some(text));
    button
}

fn graphic_menu(glyph: &str, text: &str) -> gtk::MenuButton {
    let menu = gtk::MenuButton::new();
    menu.set_always_show_arrow(true);
    menu.set_child(Some(&graphic_label(glyph, text, true)));
    menu.set_tooltip_text(Some(text));
    menu
}

fn section_heading(glyph: &str, text: &str) -> gtk::Box {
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

fn module_face(text: &str, glyph: &str, tone: &str) -> gtk::Box {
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

fn module_tile(text: &str, glyph: &str, tone: &str, tile: Tile) -> gtk::Box {
    let face = module_face(text, glyph, tone);
    face.set_valign(gtk::Align::Fill);
    face.add_css_class("module-tile");
    face.set_tooltip_text(Some(&tr!(DragOntoCanvas, text = text)));
    make_draggable(&face, tile);
    face
}

fn make_draggable(widget: &impl IsA<gtk::Widget>, tile: Tile) {
    widget.set_cursor_from_name(Some("grab"));
    let source = gtk::DragSource::builder()
        .actions(gdk::DragAction::COPY)
        .content(&gdk::ContentProvider::for_value(&tile.to_value()))
        .build();
    source.connect_drag_begin(|source, _| {
        if let Some(widget) = source.widget() {
            let preview = gtk::WidgetPaintable::new(Some(&widget));
            source.set_icon(Some(&preview), widget.width() / 2, widget.height() / 2);
        }
    });
    widget.add_controller(source);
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
) {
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
    widget.add_controller(target);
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
    label.set_tooltip_text((!message.is_empty()).then_some(message));
    if error {
        label.add_css_class("status-error");
    } else {
        label.remove_css_class("status-error");
    }
}
