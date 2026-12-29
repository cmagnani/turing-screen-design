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
    /// Creates an empty `LayerTree` widget with no rows or collapsed groups.
    pub(super) fn new() -> Self {
        Self {
            widget: gtk::Box::new(gtk::Orientation::Vertical, 4),
            rows: RefCell::default(),
            collapsed: RefCell::default(),
        }
    }

    /// Returns a reference to the root `gtk::Box` holding all layer rows.
    pub(super) fn widget(&self) -> &gtk::Box {
        &self.widget
    }

    /// Clears all collapsed group IDs stored on `self`.
    pub(super) fn reset_collapsed(&self) {
        self.collapsed.borrow_mut().clear();
    }

    /// Marks `group` as collapsed or expanded inside `self`.
    /// - `group`: identifier of the layer group whose disclosure state changed.
    /// - `collapsed`: `true` to collapse the group, or `false` to expand it.
    pub(super) fn set_collapsed(&self, group: i32, collapsed: bool) {
        // Track collapsed group IDs in the set and remove them when expanded.
        if collapsed {
            self.collapsed.borrow_mut().insert(group);
        } else {
            // Remove the group ID so it renders expanded on refresh.
            self.collapsed.borrow_mut().remove(&group);
        }
    }

    /// Rebuilds the layer rows in `self` from `theme` and connects interactions to `editor`.
    /// - `editor`: shared editor controller handling layer actions and reordering.
    /// - `theme`: theme whose items, groups, and background populate the tree.
    pub(super) fn refresh(&self, editor: &Rc<Editor>, theme: &Theme) {
        self.rows.borrow_mut().clear();
        // Remove all existing row widgets before rebuilding from the latest theme state.
        while let Some(row) = self.widget.first_child() {
            self.widget.remove(&row);
        }

        let mut branches = HashMap::new();
        // Choice: iterate in reverse so top-most rendered canvas items appear first in the list.
        for item in theme.items.iter().rev() {
            let glyph = match item.content {
                // Use the text icon for static labels.
                Content::Label(_) => Icon::Text,
                // Reuse each metric's configured appearance icon.
                Content::Metric(metric, _) => metric_appearance(metric).0,
                // Map each primitive shape to its matching icon.
                Content::Shape(Shape::Square, _) => Icon::ShapeSquare,
                Content::Shape(Shape::Circle, _) => Icon::ShapeCircle,
                Content::Shape(Shape::Line, _) => Icon::ShapeLine,
                // Use the image icon for image items.
                Content::Image { .. } => Icon::Image,
                // Use the blocks icon for custom metrics.
                Content::CustomMetric(_) => Icon::Blocks,
            };
            let row = self.row(
                editor,
                theme,
                Layer::Item(item.element()),
                &item.layer_name(),
                glyph,
            );
            // Nest grouped items inside their group branch container.
            if let Some(group) = item.group {
                row.add_css_class("layer-child");
                branches
                    .entry(group)
                    .or_insert_with(|| self.branch(editor, theme, group, &theme.group_name(group)))
                    .append(&row);
            } else {
                // Append ungrouped items directly to the root list.
                self.widget.append(&row);
            }
        }
        // Prune collapsed group IDs that no longer exist in the current theme.
        self.collapsed
            .borrow_mut()
            .retain(|group| branches.contains_key(group));
        // Provide an explicit drop target for moving items back outside any group.
        if !branches.is_empty() {
            let root = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            root.add_css_class("layer-root-drop");
            root.append(&icon(Icon::GoUp, 13));
            root.append(&label(tr!(DropOutsideGroup), "secondary"));
            connect_drop(editor, &root, None);
            self.widget.append(&root);
        }
        // Place the background row at the bottom when a background image is configured.
        if let Some(background) = &theme.background {
            self.widget.append(&self.row(
                editor,
                theme,
                Layer::Item(Element::Background),
                background.layer_name(),
                Icon::Image,
            ));
        }
        // Show an empty-state hint when the theme contains no layers.
        if theme.is_empty() {
            self.widget
                .append(&wrapping_label(tr!(EmptyLayers), "secondary"));
        }
    }

    /// Updates selection and reference-layer CSS classes across all tracked rows in `self`.
    /// - `theme`: theme queried to resolve group membership for selected elements.
    /// - `selected`: currently selected canvas elements in selection order.
    pub(super) fn update_selection(&self, theme: &Theme, selected: &[Element]) {
        let selected_groups: HashSet<_> = selected
            .iter()
            .filter_map(|&element| theme.group_of(element))
            .collect();
        // Choice: treat the last element of a multi-selection as the reference layer.
        let reference = selected.last().copied().filter(|_| selected.len() > 1);
        let reference_group = reference.and_then(|element| theme.group_of(element));
        let collapsed = self.collapsed.borrow();
        for (layer, row) in self.rows.borrow().iter() {
            let (active, reference) = match *layer {
                // Mark item rows active when selected and reference when matching the last selection.
                Layer::Item(element) => (selected.contains(&element), reference == Some(element)),
                // Highlight a group row if it contains a selected item, and as reference when collapsed around it.
                Layer::Group(group) => (
                    selected_groups.contains(&group),
                    collapsed.contains(&group) && reference_group == Some(group),
                ),
            };
            set_class(row, "selected-layer", active);
            set_class(row, "reference-layer", reference);
        }
    }

    /// Builds a collapsible group branch inside `self` and returns its child-rows container.
    /// - `editor`: shared editor controller notified when the group expands or collapses.
    /// - `theme`: theme queried for the group row's visibility and lock state.
    /// - `group`: identifier of the group represented by this branch.
    /// - `title`: display name rendered on the group header row.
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
            // Persist the new disclosure state and refresh selection highlights if the editor lives.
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

    /// Builds a single interactive layer row, tracks it in `self`, and attaches action handlers.
    /// - `editor`: shared editor controller receiving row actions and drag-and-drop moves.
    /// - `theme`: theme queried for the layer's visibility and lock flags.
    /// - `layer`: item or group represented by this row.
    /// - `name`: initial display name shown in the row label.
    /// - `glyph`: icon shown at the start of the row.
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
        // Choice: cap the displayed label at 14 characters and reveal long names via tooltip.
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
            // Pick the closed-eye icon when hidden and open-eye when visible.
            if hidden { Icon::EyeOff } else { Icon::Eye },
            13,
        )));
        vis_button.set_tooltip_text(Some(if hidden {
            // Offer to show a hidden layer.
            tr!(ShowLayer)
        } else {
            // Offer to hide a visible layer.
            tr!(HideLayer)
        }));
        let edit_vis = Rc::downgrade(editor);
        vis_button.connect_clicked(move |_| {
            // Toggle layer visibility if the editor is still alive.
            if let Some(editor) = edit_vis.upgrade() {
                editor.toggle_layer_visible(layer);
            }
        });
        row.append(&vis_button);

        let lock_button = gtk::Button::new();
        lock_button.add_css_class("layer-action");
        lock_button.set_focus_on_click(false);
        lock_button.set_child(Some(&icon(
            // Pick the padlock icon matching the current lock state.
            if locked { Icon::Lock } else { Icon::Unlock },
            13,
        )));
        lock_button.set_tooltip_text(Some(if locked {
            // Offer to unlock a locked layer.
            tr!(UnlockLayer)
        } else {
            // Offer to lock an unlocked layer.
            tr!(LockLayer)
        }));
        let edit_lock = Rc::downgrade(editor);
        lock_button.connect_clicked(move |_| {
            // Toggle layer lock state if the editor is still alive.
            if let Some(editor) = edit_lock.upgrade() {
                editor.toggle_layer_locked(layer);
            }
        });
        row.append(&lock_button);

        row.append(&icon(Icon::DragHandle, 15));
        row.set_has_tooltip(true);
        let name_ref = name.downgrade();
        row.connect_query_tooltip(move |_, _, _, _, tooltip| {
            // Show the full layer name only when the static label is visible and ellipsized.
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
            // Choice: disable dragging while renaming so pointer drags select text in the entry.
            drag.set_actions(if editing {
                // Disable drag actions while the rename entry is active.
                gdk::DragAction::empty()
            } else {
                // Allow move drags when showing the static layer label.
                gdk::DragAction::MOVE
            });
        });
        connect_rename(editor, layer, &row, &title, &name, &entry);

        let rename = gtk::GestureClick::builder().button(1).build();
        let (title_ref, input_ref) = (title.downgrade(), entry.downgrade());
        rename.connect_pressed(move |click, count, _, _| {
            // Enter inline rename mode on a double-click if all widgets remain alive.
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
            // Select the layer on a single click when not renaming inline.
            if count == 1
                && !entry.is_child_visible()
                && let Some(editor) = edit.upgrade()
            {
                // Return keyboard focus to the canvas so canvas shortcuts apply immediately.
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
            // Select the focused row when pressing Enter or Space.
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

/// Attaches inline rename commit, focus-loss, and Escape handlers to `entry`.
/// - `editor`: shared editor controller applying the rename edit and UI updates.
/// - `layer`: layer being renamed.
/// - `row`: row widget that regains focus when editing ends.
/// - `title`: stack switching between the static `name` label and `entry`.
/// - `name`: label displaying the committed layer name.
/// - `entry`: editable text input used during inline renaming.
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
        // Ignore activation if the editor or row widgets were already destroyed.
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
        // Report validation errors and keep the entry open for corrections.
        if let Err(error) = result {
            editor.message(error, true);
            return;
        }
        // Display the normalized layer name from the theme when available.
        if let Some(normalized) = editor.project.borrow().theme.layer_name(layer) {
            name.set_label(&normalized);
        } else {
            // Fall back to the trimmed user input if no theme name is returned.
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
        // Cancel inline renaming and show the label again when focus leaves the entry.
        if let (Some(title), Some(name)) = (title_ref.upgrade(), name_ref.upgrade()) {
            title.set_visible_child(&name);
        }
    });
    entry.add_controller(focus);

    let keys = gtk::EventControllerKey::new();
    let (row_ref, title_ref, name_ref) = (row.downgrade(), title.downgrade(), name.downgrade());
    keys.connect_key_pressed(move |_, key, _, _| {
        // Cancel inline renaming and return focus to the row on Escape.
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

/// Selects `layer` in `editor`, toggling multi-selection when Control is held.
/// - `editor`: editor controller whose selection state is updated.
/// - `layer`: layer whose reference element is targeted.
/// - `state`: modifier key state from the activating event.
fn select_layer(editor: &Editor, layer: Layer, state: gdk::ModifierType) {
    let element = editor.project.borrow().theme.layer_reference(layer);
    // Do nothing if the layer has no selectable reference element.
    if let Some(element) = element {
        // Toggle membership when Control is held; otherwise replace the selection.
        if state.contains(gdk::ModifierType::CONTROL_MASK) {
            editor.toggle_selection(element);
        } else {
            // Select only the clicked layer's reference element.
            editor.select(Some(element));
        }
    }
}

/// Updates child visibility, chevron icon, and tooltip for a group disclosure button.
/// - `arrow`: toggle button reflecting whether the group is expanded.
/// - `children`: box containing the group's child layer rows.
fn update_disclosure(arrow: &gtk::ToggleButton, children: &gtk::Box) {
    let expanded = arrow.is_active();
    children.set_visible(expanded);
    arrow.set_child(Some(&icon(
        // Show a downward chevron when expanded and right-pointing when collapsed.
        if expanded {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        },
        14,
    )));
    arrow.set_tooltip_text(Some(if expanded {
        // Offer to collapse an expanded group.
        tr!(CollapseLayers)
    } else {
        // Offer to expand a collapsed group.
        tr!(ExpandLayers)
    }));
}

/// Adds or removes CSS `class` on `widget` based on `enabled`.
/// - `widget`: GTK widget whose CSS class list is updated.
/// - `class`: CSS class name to toggle.
/// - `enabled`: `true` to add `class`, or `false` to remove it.
fn set_class(widget: &impl IsA<gtk::Widget>, class: &str, enabled: bool) {
    // Add the class when enabled and remove it otherwise.
    if enabled {
        widget.add_css_class(class);
    } else {
        // Ensure the class is absent when disabled.
        widget.remove_css_class(class);
    }
}

/// Computes the `LayerDrop` destination when dropping `source` onto `widget` at offset `y`.
/// - `widget`: target widget receiving the drop pointer position.
/// - `target`: layer represented by `widget`, or `None` for the root drop zone.
/// - `source`: layer currently being dragged.
/// - `y`: pointer Y coordinate relative to `widget`.
fn drop_destination(
    widget: &gtk::Widget,
    target: Option<Layer>,
    source: Layer,
    y: f64,
) -> Option<LayerDrop> {
    // Reject dragging the background, self-drops, and nesting groups inside child rows.
    if source == Layer::Item(Element::Background)
        || target == Some(source)
        || (matches!(source, Layer::Group(_)) && widget.has_css_class("layer-child"))
    {
        return None;
    }
    // Choice: clamp widget height to at least 1 px and reserve the middle 50% (0.25..0.75) for dropping inside/onto.
    let fraction = y / f64::from(widget.height().max(1));
    let onto = matches!(source, Layer::Item(_)) && (0.25..0.75).contains(&fraction);
    Some(match target {
        // Root drop zones and the background row always move the layer to the bottom.
        None | Some(Layer::Item(Element::Background)) => LayerDrop::Bottom,
        // Dropping an item on a group's middle band moves it into that group.
        Some(Layer::Group(group)) if onto => LayerDrop::IntoGroup(group),
        // Dropping an item on another item's middle band groups or nests it onto that item.
        Some(Layer::Item(element)) if onto => LayerDrop::OntoItem(element),
        // Dropping in the upper half places the source above the target layer.
        Some(layer) if fraction < 0.5 => LayerDrop::Above(layer),
        // Dropping in the lower half places the source below the target layer.
        Some(layer) => LayerDrop::Below(layer),
    })
}

/// Updates CSS drop-indicator classes on `widget` or its branch container for `destination`.
/// - `widget`: hovered drop target widget.
/// - `destination`: computed drop target, or `None` to clear all indicators.
fn mark_drop(widget: &gtk::Widget, destination: Option<LayerDrop>) {
    // Choice: place above/below edge indicators on the enclosing branch when hovering a group row.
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

/// Attaches a drag-and-drop controller to `row` that highlights targets and moves layers via `editor`.
/// - `editor`: shared editor controller applying layer reordering operations.
/// - `row`: widget accepting dragged `Tile::Layer` payloads.
/// - `layer`: layer represented by `row`, or `None` for the root drop zone.
fn connect_drop(editor: &Rc<Editor>, row: &gtk::Box, layer: Option<Layer>) {
    let target = gtk::DropTarget::new(Tile::static_type(), gdk::DragAction::MOVE);
    target.set_preload(true);
    let highlight = move |target: &gtk::DropTarget, _: f64, y: f64| {
        // Refuse drags if the target widget is no longer attached.
        let Some(widget) = target.widget() else {
            return gdk::DragAction::empty();
        };
        // Choice: keep accepting the move while preload data has not arrived yet.
        let Some(value) = target.value() else {
            return gdk::DragAction::MOVE;
        };
        let position = match value.get::<Tile>() {
            // Compute the drop preview only for layer drag payloads.
            Ok(Tile::Layer(source)) => drop_destination(&widget, layer, source, y),
            // Ignore non-layer drag payloads.
            _ => None,
        };
        mark_drop(&widget, position);
        position.map_or(gdk::DragAction::empty(), |_| gdk::DragAction::MOVE)
    };
    target.connect_enter(highlight);
    target.connect_motion(highlight);
    target.connect_leave(|target| {
        // Clear drop indicators when the pointer exits the target widget.
        if let Some(widget) = target.widget() {
            mark_drop(&widget, None);
        }
    });
    let edit = Rc::downgrade(editor);
    target.connect_drop(move |target, value, _, y| {
        // Abort if the target widget is gone.
        let Some(widget) = target.widget() else {
            return false;
        };
        mark_drop(&widget, None);
        // Reject drops that are not layer payloads or when the editor has been dropped.
        let (Ok(Tile::Layer(source)), Some(editor)) = (value.get::<Tile>(), edit.upgrade()) else {
            return false;
        };
        drop_destination(&widget, layer, source, y)
            .is_some_and(|destination| editor.move_layer(source, destination))
    });
    row.add_controller(target);
}
