use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

use super::{Editor, Icon, Tile, icon, label, make_draggable, metric_appearance, wrapping_label};
use crate::i18n::tr;
use crate::theme::{Content, Element, Layer, LayerDrop, Shape, Theme};

pub(super) struct LayerTree {
    widget: gtk::Box,
    rows: RefCell<Vec<(Layer, gtk::Box)>>,
    collapsed: RefCell<HashSet<i32>>,
}

impl LayerTree {
    pub(super) fn new() -> Self {
        Self {
            widget: gtk::Box::new(gtk::Orientation::Vertical, 4),
            rows: RefCell::default(),
            collapsed: RefCell::default(),
        }
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        &self.widget
    }

    pub(super) fn reset_collapsed(&self) {
        self.collapsed.borrow_mut().clear();
    }

    pub(super) fn set_collapsed(&self, group: i32, collapsed: bool) {
        if collapsed {
            self.collapsed.borrow_mut().insert(group);
        } else {
            self.collapsed.borrow_mut().remove(&group);
        }
    }

    pub(super) fn refresh(&self, editor: &Rc<Editor>, theme: &Theme) {
        self.rows.borrow_mut().clear();
        while let Some(row) = self.widget.first_child() {
            self.widget.remove(&row);
        }

        let mut branches = HashMap::new();
        for item in theme.items.iter().rev() {
            let glyph = match item.content {
                Content::Label(_) => Icon::Text,
                Content::Metric(metric, _) => metric_appearance(metric).0,
                Content::Shape(Shape::Square, _) => Icon::ShapeSquare,
                Content::Shape(Shape::Circle, _) => Icon::ShapeCircle,
                Content::Shape(Shape::Line, _) => Icon::ShapeLine,
                Content::Image { .. } => Icon::Image,
                Content::CustomMetric(_) => Icon::Blocks,
            };
            let row = self.row(
                editor,
                theme,
                Layer::Item(item.element()),
                &item.layer_name(),
                glyph,
            );
            if let Some(group) = item.group {
                row.add_css_class("layer-child");
                branches
                    .entry(group)
                    .or_insert_with(|| self.branch(editor, theme, group, &theme.group_name(group)))
                    .append(&row);
            } else {
                self.widget.append(&row);
            }
        }
        self.collapsed
            .borrow_mut()
            .retain(|group| branches.contains_key(group));
        if !branches.is_empty() {
            let root = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            root.add_css_class("layer-root-drop");
            root.append(&icon(Icon::GoUp, 13));
            root.append(&label(tr!(DropOutsideGroup), "secondary"));
            connect_drop(editor, &root, None);
            self.widget.append(&root);
        }
        if let Some(background) = &theme.background {
            self.widget.append(&self.row(
                editor,
                theme,
                Layer::Item(Element::Background),
                background.layer_name(),
                Icon::Image,
            ));
        }
        if theme.is_empty() {
            self.widget
                .append(&wrapping_label(tr!(EmptyLayers), "secondary"));
        }
    }

    pub(super) fn update_selection(&self, theme: &Theme, selected: &[Element]) {
        let selected_groups: HashSet<_> = selected
            .iter()
            .filter_map(|&element| theme.group_of(element))
            .collect();
        let reference = selected.last().copied().filter(|_| selected.len() > 1);
        let reference_group = reference.and_then(|element| theme.group_of(element));
        let collapsed = self.collapsed.borrow();
        for (layer, row) in self.rows.borrow().iter() {
            let (active, reference) = match *layer {
                Layer::Item(element) => (selected.contains(&element), reference == Some(element)),
                Layer::Group(group) => (
                    selected_groups.contains(&group),
                    collapsed.contains(&group) && reference_group == Some(group),
                ),
            };
            set_class(row, "selected-layer", active);
            set_class(row, "reference-layer", reference);
        }
    }

    fn branch(&self, editor: &Rc<Editor>, theme: &Theme, group: i32, title: &str) -> gtk::Box {
        let branch = gtk::Box::new(gtk::Orientation::Vertical, 3);
        branch.add_css_class("layer-branch");
        let row = self.row(editor, theme, Layer::Group(group), title, Icon::Folder);
        row.add_css_class("layer-group");
        let children = gtk::Box::new(gtk::Orientation::Vertical, 3);
        children.add_css_class("layer-children");
        let arrow = gtk::ToggleButton::new();
        arrow.add_css_class("layer-disclosure");
        let expanded = !self.collapsed.borrow().contains(&group);
        arrow.set_active(expanded);
        update_disclosure(&arrow, &children);
        let edit = Rc::downgrade(editor);
        let child_rows = children.clone();
        arrow.connect_toggled(move |arrow| {
            update_disclosure(arrow, &child_rows);
            if let Some(editor) = edit.upgrade() {
                editor.layers.set_collapsed(group, !arrow.is_active());
                editor.update_selection();
            }
        });
        row.prepend(&arrow);
        branch.append(&row);
        branch.append(&children);
        self.widget.append(&branch);
        children
    }

    fn row(&self, editor: &Rc<Editor>, theme: &Theme, layer: Layer, name: &str, glyph: Icon) -> gtk::Box {
        let hidden = !theme.is_layer_visible(layer);
        let locked = theme.is_layer_locked(layer);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        row.add_css_class("layer-row");
        set_class(&row, "layer-hidden", hidden);
        set_class(&row, "layer-locked", locked);
        row.set_focusable(true);
        row.append(&icon(glyph, 15));
        let name = label(name, "layer-name");
        name.set_hexpand(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        name.set_max_width_chars(14);
        let entry = gtk::Entry::builder()
            .width_chars(2)
            .max_width_chars(14)
            .max_length(80)
            .build();
        entry.add_css_class("layer-name-entry");
        let title = gtk::Stack::builder()
            .hexpand(true)
            .hhomogeneous(false)
            .vhomogeneous(false)
            .build();
        title.add_child(&name);
        title.add_child(&entry);
        title.set_visible_child(&name);
        row.append(&title);

        let vis_button = gtk::Button::new();
        vis_button.add_css_class("layer-action");
        vis_button.set_focus_on_click(false);
        vis_button.set_child(Some(&icon(
            if hidden { Icon::EyeOff } else { Icon::Eye },
            13,
        )));
        vis_button.set_tooltip_text(Some(if hidden {
            tr!(ShowLayer)
        } else {
            tr!(HideLayer)
        }));
        let edit_vis = Rc::downgrade(editor);
        vis_button.connect_clicked(move |_| {
            if let Some(editor) = edit_vis.upgrade() {
                editor.toggle_layer_visible(layer);
            }
        });
        row.append(&vis_button);

        let lock_button = gtk::Button::new();
        lock_button.add_css_class("layer-action");
        lock_button.set_focus_on_click(false);
        lock_button.set_child(Some(&icon(
            if locked { Icon::Lock } else { Icon::Unlock },
            13,
        )));
        lock_button.set_tooltip_text(Some(if locked {
            tr!(UnlockLayer)
        } else {
            tr!(LockLayer)
        }));
        let edit_lock = Rc::downgrade(editor);
        lock_button.connect_clicked(move |_| {
            if let Some(editor) = edit_lock.upgrade() {
                editor.toggle_layer_locked(layer);
            }
        });
        row.append(&lock_button);

        row.append(&icon(Icon::DragHandle, 15));
        row.set_has_tooltip(true);
        let name_ref = name.downgrade();
        row.connect_query_tooltip(move |_, _, _, _, tooltip| {
            if let Some(name) = name_ref.upgrade()
                && name.is_child_visible()
                && name.layout().is_ellipsized()
            {
                tooltip.set_text(Some(&name.label()));
                return true;
            }
            false
        });
        let drag = make_draggable(&row, Tile::Layer(layer));
        title.connect_visible_child_notify(move |title| {
            let editing = title
                .visible_child()
                .is_some_and(|child| child.is::<gtk::Entry>());
            drag.set_actions(if editing {
                gdk::DragAction::empty()
            } else {
                gdk::DragAction::MOVE
            });
        });
        connect_rename(editor, layer, &row, &title, &name, &entry);

        let rename = gtk::GestureClick::builder().button(1).build();
        let (title_ref, input_ref) = (title.downgrade(), entry.downgrade());
        rename.connect_pressed(move |click, count, _, _| {
            if count == 2
                && let (Some(name), Some(title), Some(entry)) = (
                    click.widget().and_downcast::<gtk::Label>(),
                    title_ref.upgrade(),
                    input_ref.upgrade(),
                )
            {
                click.set_state(gtk::EventSequenceState::Claimed);
                entry.set_text(&name.label());
                title.set_visible_child(&entry);
                entry.grab_focus();
                entry.select_region(0, -1);
            }
        });
        name.add_controller(rename);

        let click = gtk::GestureClick::builder().button(1).build();
        let edit = Rc::downgrade(editor);
        click.connect_released(move |click, count, _, _| {
            if count == 1
                && !entry.is_child_visible()
                && let Some(editor) = edit.upgrade()
            {
                if let Some(area) = editor.area.upgrade() {
                    area.grab_focus();
                }
                select_layer(&editor, layer, click.current_event_state());
            }
        });
        row.add_controller(click);
        let keys = gtk::EventControllerKey::new();
        let edit = Rc::downgrade(editor);
        keys.connect_key_pressed(move |keys, key, _, state| {
            if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space)
                && keys.widget().is_some_and(|row| row.has_focus())
                && let Some(editor) = edit.upgrade()
            {
                select_layer(&editor, layer, state);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        row.add_controller(keys);
        connect_drop(editor, &row, Some(layer));
        self.rows.borrow_mut().push((layer, row.clone()));
        row
    }
}

fn connect_rename(
    editor: &Rc<Editor>,
    layer: Layer,
    row: &gtk::Box,
    title: &gtk::Stack,
    name: &gtk::Label,
    entry: &gtk::Entry,
) {
    let edit = Rc::downgrade(editor);
    let row_ref = row.downgrade();
    let title_ref = title.downgrade();
    let name_ref = name.downgrade();
    entry.connect_activate(move |entry| {
        let (Some(editor), Some(row), Some(title), Some(name)) = (
            edit.upgrade(),
            row_ref.upgrade(),
            title_ref.upgrade(),
            name_ref.upgrade(),
        ) else {
            return;
        };
        let text = entry.text();
        let result = editor
            .project
            .borrow_mut()
            .edit(|theme| theme.rename_layer(layer, &text));
        if let Err(error) = result {
            editor.message(error, true);
            return;
        }
        if let Some(normalized) = editor.project.borrow().theme.layer_name(layer) {
            name.set_label(&normalized);
        } else {
            name.set_label(text.trim());
        }
        title.set_visible_child(&name);
        row.grab_focus();
        editor.update_selection();
        editor.update_save_state();
        editor.message("", false);
    });

    let focus = gtk::EventControllerFocus::new();
    let (title_ref, name_ref) = (title.downgrade(), name.downgrade());
    focus.connect_leave(move |_| {
        if let (Some(title), Some(name)) = (title_ref.upgrade(), name_ref.upgrade()) {
            title.set_visible_child(&name);
        }
    });
    entry.add_controller(focus);

    let keys = gtk::EventControllerKey::new();
    let (row_ref, title_ref, name_ref) = (row.downgrade(), title.downgrade(), name.downgrade());
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape
            && let (Some(row), Some(title), Some(name)) =
                (row_ref.upgrade(), title_ref.upgrade(), name_ref.upgrade())
        {
            title.set_visible_child(&name);
            row.grab_focus();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    entry.add_controller(keys);
}

fn select_layer(editor: &Editor, layer: Layer, state: gdk::ModifierType) {
    let element = editor.project.borrow().theme.layer_reference(layer);
    if let Some(element) = element {
        if state.contains(gdk::ModifierType::CONTROL_MASK) {
            editor.toggle_selection(element);
        } else {
            editor.select(Some(element));
        }
    }
}

fn update_disclosure(arrow: &gtk::ToggleButton, children: &gtk::Box) {
    let expanded = arrow.is_active();
    children.set_visible(expanded);
    arrow.set_child(Some(&icon(
        if expanded {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        },
        14,
    )));
    arrow.set_tooltip_text(Some(if expanded {
        tr!(CollapseLayers)
    } else {
        tr!(ExpandLayers)
    }));
}

fn set_class(widget: &impl IsA<gtk::Widget>, class: &str, enabled: bool) {
    if enabled {
        widget.add_css_class(class);
    } else {
        widget.remove_css_class(class);
    }
}

fn drop_destination(
    widget: &gtk::Widget,
    target: Option<Layer>,
    source: Layer,
    y: f64,
) -> Option<LayerDrop> {
    if source == Layer::Item(Element::Background)
        || target == Some(source)
        || (matches!(source, Layer::Group(_)) && widget.has_css_class("layer-child"))
    {
        return None;
    }
    let fraction = y / f64::from(widget.height().max(1));
    let onto = matches!(source, Layer::Item(_)) && (0.25..0.75).contains(&fraction);
    Some(match target {
        None | Some(Layer::Item(Element::Background)) => LayerDrop::Bottom,
        Some(Layer::Group(group)) if onto => LayerDrop::IntoGroup(group),
        Some(Layer::Item(element)) if onto => LayerDrop::OntoItem(element),
        Some(layer) if fraction < 0.5 => LayerDrop::Above(layer),
        Some(layer) => LayerDrop::Below(layer),
    })
}

fn mark_drop(widget: &gtk::Widget, destination: Option<LayerDrop>) {
    let edge = widget
        .parent()
        .filter(|parent| parent.has_css_class("layer-branch"))
        .unwrap_or_else(|| widget.clone());
    set_class(
        &edge,
        "layer-drop-above",
        matches!(destination, Some(LayerDrop::Above(_))),
    );
    set_class(
        &edge,
        "layer-drop-below",
        matches!(destination, Some(LayerDrop::Below(_))),
    );
    set_class(
        widget,
        "layer-drop-inside",
        matches!(
            destination,
            Some(LayerDrop::OntoItem(_) | LayerDrop::IntoGroup(_) | LayerDrop::Bottom)
        ),
    );
}

fn connect_drop(editor: &Rc<Editor>, row: &gtk::Box, layer: Option<Layer>) {
    let target = gtk::DropTarget::new(Tile::static_type(), gdk::DragAction::MOVE);
    target.set_preload(true);
    let highlight = move |target: &gtk::DropTarget, _: f64, y: f64| {
        let Some(widget) = target.widget() else {
            return gdk::DragAction::empty();
        };
        let Some(value) = target.value() else {
            return gdk::DragAction::MOVE;
        };
        let position = match value.get::<Tile>() {
            Ok(Tile::Layer(source)) => drop_destination(&widget, layer, source, y),
            _ => None,
        };
        mark_drop(&widget, position);
        position.map_or(gdk::DragAction::empty(), |_| gdk::DragAction::MOVE)
    };
    target.connect_enter(highlight);
    target.connect_motion(highlight);
    target.connect_leave(|target| {
        if let Some(widget) = target.widget() {
            mark_drop(&widget, None);
        }
    });
    let edit = Rc::downgrade(editor);
    target.connect_drop(move |target, value, _, y| {
        let Some(widget) = target.widget() else {
            return false;
        };
        mark_drop(&widget, None);
        let (Ok(Tile::Layer(source)), Some(editor)) = (value.get::<Tile>(), edit.upgrade()) else {
            return false;
        };
        drop_destination(&widget, layer, source, y)
            .is_some_and(|destination| editor.move_layer(source, destination))
    });
    row.add_controller(target);
}
