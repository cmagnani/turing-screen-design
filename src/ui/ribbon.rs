use std::cell::Cell;
use std::rc::Rc;

use cairo::Context;
use gtk::gdk;
use gtk::prelude::*;

use super::{
    Editor, FileCommand, Icon, ObjectCommand, Tile, connect_file_button, graphic_label, icon,
    label, make_draggable, metric_appearance, module_face,
};
use crate::i18n::{self, Message, tr};
use crate::theme::{
    Axis, Color, Edge, MAX_CORNER_RADIUS, MAX_SHAPE_LINE_WIDTH, Metric, ObjectOperation, Point,
    Shape,
};

pub(super) const ESSENTIALS: &str = "essentials";
pub(super) const DRAW: &str = "draw";
type MetricGroup = (Message, &'static [Metric]);
const DRAW_SWATCHES: [(&str, Message, Color); 12] = [
    ("swatch-white", Message::White, [255, 255, 255]),
    ("swatch-ice", Message::Ice, [230, 242, 255]),
    ("swatch-blue", Message::Blue, [142, 175, 255]),
    ("swatch-cyan", Message::Cyan, [56, 217, 245]),
    ("swatch-mint", Message::Mint, [119, 227, 189]),
    ("swatch-green", Message::Green, [74, 222, 128]),
    ("swatch-yellow", Message::Yellow, [250, 204, 21]),
    ("swatch-gold", Message::Gold, [255, 202, 123]),
    ("swatch-orange", Message::Orange, [251, 146, 60]),
    ("swatch-pink", Message::Pink, [255, 157, 179]),
    ("swatch-red", Message::Red, [248, 113, 113]),
    ("swatch-dark", Message::DarkSlate, [22, 33, 50]),
];

/// Builds a ribbon button that runs an object arrangement or grouping command.
/// - `name`: accessible label and tooltip shown for the button.
/// - `command`: arrangement or grouping action whose icon is drawn.
pub(super) fn arrange_button(name: &str, command: ObjectCommand) -> gtk::Button {
    // Choice: escape the label before embedding it into the GTK Builder XML markup.
    let escaped_name = gtk::glib::markup_escape_text(name);
    let builder = gtk::Builder::from_string(&format!(
        r#"<interface>
            <object class="GtkButton" id="command">
                <accessibility><property name="label">{escaped_name}</property></accessibility>
            </object>
        </interface>"#
    ));
    let button: gtk::Button = builder.object("command").expect("arrange button");
    button.add_css_class("project-control");
    button.set_tooltip_text(Some(name));
    button.set_child(Some(&ribbon_icon(move |context| {
        draw_arrange_icon(context, command);
    })));
    button
}

/// Creates a ribbon icon representing either landscape or portrait screen orientation.
/// - `landscape`: selects a wide frame when `true` or a tall frame when `false`.
pub(super) fn orientation_icon(landscape: bool) -> gtk::DrawingArea {
    ribbon_icon(move |context| {
        // Choice: use 15x9 or 9x15 proportions centered in the 18x18 icon grid with a bottom bezel mark.
        // Pick wide dimensions for landscape and tall dimensions for portrait.
        let (width, height) = if landscape { (15.0, 9.0) } else { (9.0, 15.0) };
        let x = (18.0 - width) / 2.0;
        let y = (18.0 - height) / 2.0;
        context.rectangle(x, y, width, height);
        let bezel = y + height - 2.5;
        line(context, &[(7.5, bezel), (10.5, bezel)]);
    })
}

/// Creates a 20x20 drawing area that strokes custom vector geometry using the current style color.
/// - `draw`: callback that appends paths onto the scaled Cairo `Context`.
fn ribbon_icon(draw: impl Fn(&Context) + 'static) -> gtk::DrawingArea {
    let glyph = gtk::DrawingArea::builder()
        .content_width(20)
        .content_height(20)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    glyph.set_draw_func(move |area, context, width, height| {
        let tint = area.style_context().color();
        // Choice: scale drawing coordinates to a logical 18x18 grid so vector icons remain uniform.
        context.scale(f64::from(width) / 18.0, f64::from(height) / 18.0);
        context.set_source_rgba(
            tint.red().into(),
            tint.green().into(),
            tint.blue().into(),
            tint.alpha().into(),
        );
        context.set_line_width(1.35);
        context.set_line_cap(cairo::LineCap::Round);
        context.set_line_join(cairo::LineJoin::Round);
        draw(context);
        // Log Cairo stroke failures instead of panicking during rendering.
        if let Err(error) = context.stroke() {
            eprintln!("{}", tr!(IconError, error = error));
        }
    });
    glyph
}

/// Traces the vector strokes for an arrangement, distribution, or grouping icon.
/// - `context`: Cairo `Context` positioned on the 18x18 icon grid.
/// - `command`: object command determining the icon geometry.
fn draw_arrange_icon(context: &Context, command: ObjectCommand) {
    use ObjectCommand::{Arrange, Distribute, Group, Ungroup};
    use ObjectOperation::{Horizontal, SameHeight, SameSize, SameWidth, Vertical};

    // Rotate horizontal icon templates by 90 degrees for vertical operations.
    if matches!(
        command,
        Arrange(Vertical(_) | SameHeight) | Distribute(Axis::Vertical)
    ) {
        context.translate(18.0, 0.0);
        context.rotate(std::f64::consts::FRAC_PI_2);
    }

    // Draw the icon geometry matching the requested command.
    match command {
        // Draw alignment ticks and two unequal bars aligned to the chosen edge.
        Arrange(Horizontal(edge) | Vertical(edge)) => {
            // Select guide and bar offsets for the requested alignment edge.
            let (guide, wide, narrow) = match edge {
                // Align the guide line and bars to the start edge.
                Edge::Start => (2.5, 5.0, 5.0),
                // Center the guide line and bars along the midpoint.
                Edge::Center => (9.0, 4.0, 6.0),
                // Align the guide line and bars to the end edge.
                Edge::End => (15.5, 3.0, 7.0),
            };
            for (top, bottom) in [(1.5, 4.0), (7.5, 10.5), (14.0, 16.5)] {
                line(context, &[(guide, top), (guide, bottom)]);
            }
            context.rectangle(wide, 4.0, 10.0, 3.5);
            context.rectangle(narrow, 10.5, 6.0, 3.5);
        }
        // Draw a double-headed arrow representing equal width or height.
        Arrange(SameWidth | SameHeight) => {
            line(context, &[(2.5, 9.0), (15.5, 9.0)]);
            line(context, &[(5.5, 6.0), (2.5, 9.0), (5.5, 12.0)]);
            line(context, &[(12.5, 6.0), (15.5, 9.0), (12.5, 12.0)]);
        }
        // Draw a square with a diagonal double-headed arrow for equal size.
        Arrange(SameSize) => {
            context.rectangle(2.0, 2.0, 14.0, 14.0);
            line(context, &[(5.5, 12.5), (12.5, 5.5)]);
            line(context, &[(5.5, 9.5), (5.5, 12.5), (8.5, 12.5)]);
            line(context, &[(9.5, 5.5), (12.5, 5.5), (12.5, 8.5)]);
        }
        // Draw three evenly spaced bars bounded by outer guide lines.
        Distribute(_) => {
            for x in [1.5, 16.5] {
                line(context, &[(x, 2.5), (x, 15.5)]);
            }
            for x in [4.5, 8.0, 11.5] {
                context.rectangle(x, 5.0, 2.0, 8.0);
            }
        }
        // Draw an outer bounding frame containing two inner items.
        Group => {
            context.rectangle(1.5, 3.5, 15.0, 11.0);
            context.rectangle(4.0, 6.5, 3.0, 5.0);
            context.rectangle(11.0, 6.5, 3.0, 5.0);
        }
        // Draw two separated items divided by a dashed vertical line.
        Ungroup => {
            context.rectangle(1.5, 5.0, 5.0, 8.0);
            context.rectangle(11.5, 5.0, 5.0, 8.0);
            for y in [4.5, 8.5, 12.5] {
                line(context, &[(9.0, y), (9.0, y + 1.0)]);
            }
        }
    }
}

/// Appends a connected polyline path through the given points onto a Cairo context.
/// - `context`: Cairo `Context` receiving the path commands.
/// - `points`: ordered `(x, y)` vertices defining the polyline.
fn line(context: &Context, points: &[(f64, f64)]) {
    // Move to the first point and ignore empty coordinate slices.
    if let Some((&(x, y), rest)) = points.split_first() {
        context.move_to(x, y);
        for &(x, y) in rest {
            context.line_to(x, y);
        }
    }
}

pub(super) struct Ribbon {
    pub widget: gtk::Box,
    pub stack: gtk::Stack,
}

impl Ribbon {
    /// Creates a collapsible tabbed editor ribbon containing the given quick-action bar.
    /// - `quick`: widget box appended next to the tab switcher inside the ribbon header.
    pub fn new(quick: &gtk::Box) -> Self {
        let stack = gtk::Stack::new();
        stack.set_hhomogeneous(false);
        let switcher = gtk::StackSwitcher::new();
        switcher.set_stack(Some(&stack));
        switcher.set_halign(gtk::Align::Start);
        let tabs = scrolling_row(&switcher);
        tabs.set_hexpand(true);

        let fold = gtk::ToggleButton::new();
        fold.add_css_class("project-control");
        fold.set_child(Some(&icon(Icon::ChevronUp, 16)));
        fold.set_tooltip_text(Some(tr!(CollapseRibbon)));
        fold.connect_toggled({
            let stack = stack.clone();
            move |button| {
                let collapsed = button.is_active();
                // Show expand controls while collapsed and collapse controls while visible.
                let (glyph, tooltip) = if collapsed {
                    (Icon::ChevronDown, tr!(ExpandRibbon))
                // Restore collapse controls when the ribbon stack is shown.
                } else {
                    (Icon::ChevronUp, tr!(CollapseRibbon))
                };
                stack.set_visible(!collapsed);
                button.set_child(Some(&icon(glyph, 16)));
                button.set_tooltip_text(Some(tooltip));
            }
        });
        stack.connect_visible_child_notify({
            let fold = fold.downgrade();
            move |_| {
                // Re-expand the ribbon when the active page changes if the toggle button still exists.
                if let Some(fold) = fold.upgrade() {
                    fold.set_active(false);
                }
            }
        });
        let show_tabs = gtk::GestureClick::new();
        // Choice: listen in the capture phase so clicking any tab expands the ribbon before switching.
        show_tabs.set_propagation_phase(gtk::PropagationPhase::Capture);
        show_tabs.connect_pressed({
            let fold = fold.downgrade();
            move |_, _, _, _| {
                // Re-expand the ribbon on tab click if the toggle button still exists.
                if let Some(fold) = fold.upgrade() {
                    fold.set_active(false);
                }
            }
        });
        switcher.add_controller(show_tabs);

        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        bar.add_css_class("ribbon-bar");
        bar.append(&tabs);
        bar.append(quick);
        bar.append(&fold);

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("editor-ribbon");
        widget.set_vexpand(false);
        widget.append(&bar);
        widget.append(&stack);
        Self { widget, stack }
    }

    /// Appends a scrollable named tab page populated with ribbon groups to `self.stack`.
    /// - `name`: internal identifier registered on the `gtk::Stack`.
    /// - `title`: localized label shown in the tab switcher.
    /// - `groups`: ordered ribbon group boxes added to the page row.
    pub fn add_page(&self, name: &str, title: &str, groups: &[gtk::Box]) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("ribbon-page");
        for group in groups {
            row.append(group);
        }
        // Choice: wrap the page row in a horizontal scroll container so narrow windows can reach every group.
        self.stack
            .add_titled(&scrolling_row(&row), Some(name), title);
        row
    }

    /// Builds and registers the default metric, content, and drawing pages on `self`.
    /// - `window`: parent application window used by file-picker tiles.
    /// - `editor`: shared editor state bound to interactive tiles and draw controls.
    pub fn add_insertion_pages(
        &self,
        window: &gtk::ApplicationWindow,
        editor: &Rc<Editor>,
    ) -> Vec<gtk::Box> {
        use Metric::*;
        let mut pages = Vec::new();
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        content.append(&label_tile(editor, false));
        content.append(&background_tile(window, editor, false));
        content.append(&image_layer_tile(window, editor, false));
        // Choice: put common metrics together with label, background, and image tiles on the essentials page.
        pages.push(self.add_page(
            ESSENTIALS,
            tr!(Essentials),
            &[
                metrics(
                    editor,
                    Message::RibbonMetrics,
                    &[Cpu, CpuTemperature, Ram, Gpu, DiskPercent, EthernetDownload],
                ),
                group(tr!(RibbonContent), &content),
            ],
        ));
        // Choice: group secondary metrics into two-section category tabs for quick browsing.
        let categories: [(&str, Message, [MetricGroup; 2]); 4] = [
            (
                "processors",
                Message::CpuAndGpu,
                [
                    (
                        Message::RibbonProcessor,
                        &[Cpu, CpuLoad1, CpuLoad5, CpuLoad15, CpuFrequency, CpuTemperature, CpuFan],
                    ),
                    (
                        Message::RibbonGraphics,
                        &[
                            Gpu,
                            GpuMemoryUsed,
                            GpuMemoryTotal,
                            GpuMemoryPercent,
                            GpuFrequency,
                            GpuTemperature,
                            GpuFan,
                            GpuFps,
                        ],
                    ),
                ],
            ),
            (
                "storage",
                Message::MemoryAndDisk,
                [
                    (
                        Message::RibbonMemory,
                        &[
                            Ram,
                            RamUsed,
                            RamFree,
                            RamTotal,
                            SwapPercent,
                        ],
                    ),
                    (
                        Message::RibbonDisk,
                        &[DiskPercent, DiskUsed, DiskFree, DiskTotal],
                    ),
                ],
            ),
            (
                "network",
                Message::Network,
                [
                    (
                        Message::RibbonEthernet,
                        &[EthernetDownload, EthernetDownloaded, EthernetUpload, EthernetUploaded, Ping],
                    ),
                    (
                        Message::RibbonWifi,
                        &[WifiDownload, WifiDownloaded, WifiUpload, WifiUploaded],
                    ),
                ],
            ),
            (
                "clock",
                Message::DateAndTime,
                [
                    (Message::RibbonClock, &[Date, Time]),
                    (Message::RibbonSystem, &[Uptime, UptimeSeconds]),
                ],
            ),
        ];
        for (name, title, groups) in categories {
            // Choice: append weather metrics and the custom sensor tile onto the clock page.
            if name == "clock" {
                let mut g = groups
                    .map(|(caption, blocks)| metrics(editor, caption, blocks))
                    .to_vec();
                g.push(metrics(
                    editor,
                    Message::RibbonWeather,
                    &[
                        WeatherTemperature,
                        WeatherTemperatureFelt,
                        WeatherHumidity,
                        WeatherDescription,
                        WeatherUpdateTime,
                    ],
                ));
                let custom = gtk::Box::new(gtk::Orientation::Horizontal, 5);
                custom.append(&custom_metric_tile(editor));
                g.push(group(tr!(CustomSensor), &custom));
                pages.push(self.add_page(name, i18n::text(title), &g));
            // Register standard two-group pages for all other metric categories.
            } else {
                pages.push(self.add_page(
                    name,
                    i18n::text(title),
                    &groups.map(|(caption, blocks)| metrics(editor, caption, blocks)),
                ));
            }
        }
        // Choice: keep shape tiles, style controls, color swatches, and image insertion together on the draw page.
        pages.push(self.add_page(
            DRAW,
            tr!(RibbonDraw),
            &[
                shapes_group(editor),
                draw_style_group(editor),
                draw_colors_group(editor),
                group(tr!(ImageLayer), &image_layer_tile(window, editor, false)),
            ],
        ));
        pages
    }
}

/// Wraps a widget in a horizontally scrollable container with no vertical scrollbar.
/// - `child`: widget placed inside the scrolled window.
fn scrolling_row(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    // Choice: disable overlay scrolling so the horizontal scrollbar stays visible when overflowing.
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .overlay_scrolling(false)
        .child(child)
        .build()
}

/// Wraps ribbon controls in a vertical group box with a centered bottom caption.
/// - `title`: localized caption displayed beneath the group content.
/// - `content`: widget occupying the expandable main area of the group.
pub(super) fn group(title: &str, content: &impl IsA<gtk::Widget>) -> gtk::Box {
    let group = gtk::Box::new(gtk::Orientation::Vertical, 5);
    group.add_css_class("ribbon-group");
    content.set_vexpand(true);
    group.append(content);
    let caption = label(title, "ribbon-caption");
    caption.set_xalign(0.5);
    group.append(&caption);
    group
}

/// Builds the icon-and-label face for a ribbon command button.
/// - `glyph`: icon shown on the button face.
/// - `text`: localized label shown beside or below the icon.
/// - `large`: uses a stacked 22 px icon layout when `true`, or a compact inline layout when `false`.
pub(super) fn command_face(glyph: Icon, text: &str, large: bool) -> gtk::Box {
    // Return a compact horizontal label layout for smaller toolbars.
    if !large {
        return graphic_label(glyph, text, true);
    }
    // Choice: stack a 22 px icon above the caption for full-size ribbon commands.
    let face = gtk::Box::new(gtk::Orientation::Vertical, 5);
    face.set_halign(gtk::Align::Center);
    face.set_valign(gtk::Align::Center);
    face.append(&icon(glyph, 22));
    face.append(&label(text, "control-label"));
    face
}

/// Builds a stacked ribbon button face displaying a dashed rectangle outline icon.
/// - `text`: localized label shown beneath the outline icon.
pub(super) fn outlines_face(text: &str) -> gtk::Box {
    let glyph = ribbon_icon(|context| {
        context.set_dash(&[2.5, 2.0], 0.0);
        context.rectangle(2.5, 3.5, 13.0, 11.0);
    });
    // Choice: match the 22 px icon size used by large command button faces.
    glyph.set_content_width(22);
    glyph.set_content_height(22);
    glyph.add_css_class("ribbon-outline-icon");
    let face = gtk::Box::new(gtk::Orientation::Vertical, 5);
    face.set_halign(gtk::Align::Center);
    face.set_valign(gtk::Align::Center);
    face.append(&glyph);
    face.append(&label(text, "control-label"));
    face
}

/// Builds a titled ribbon group containing uniform tiles for each listed metric.
/// - `editor`: shared editor state bound to each metric tile.
/// - `caption`: localization key for the group title.
/// - `blocks`: ordered list of `Metric` values turned into tiles.
fn metrics(editor: &Rc<Editor>, caption: Message, blocks: &[Metric]) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    // Choice: size metric tiles homogeneously so each column shares the same width.
    row.set_homogeneous(true);
    for &metric in blocks {
        row.append(&metric_tile(editor, metric, false));
    }
    group(i18n::text(caption), &row)
}

/// Creates a draggable tile button that inserts a metric block.
/// - `editor`: shared editor state used when clicking the tile.
/// - `metric`: `Metric` variant inserted and styled by the tile.
/// - `compact`: uses compact toolbar styling when `true`.
pub(super) fn metric_tile(editor: &Rc<Editor>, metric: Metric, compact: bool) -> gtk::Button {
    let (glyph, tone) = metric_appearance(metric);
    draggable_tile(
        editor,
        Tile::Metric(metric),
        metric.label(),
        glyph,
        tone,
        compact,
    )
}

/// Creates a draggable tile button that inserts a text label block.
/// - `editor`: shared editor state used when clicking the tile.
/// - `compact`: uses compact toolbar styling when `true`.
pub(super) fn label_tile(editor: &Rc<Editor>, compact: bool) -> gtk::Button {
    draggable_tile(
        editor,
        Tile::Label,
        tr!(RibbonText),
        Icon::Text,
        "",
        compact,
    )
}

/// Creates a full-size draggable tile button that inserts a custom sensor metric block.
/// - `editor`: shared editor state used when clicking the tile.
pub(super) fn custom_metric_tile(editor: &Rc<Editor>) -> gtk::Button {
    draggable_tile(
        editor,
        Tile::CustomMetric,
        tr!(CustomSensor),
        Icon::Blocks,
        "",
        false,
    )
}

/// Creates a draggable tile button that inserts a vector shape block.
/// - `editor`: shared editor state used when clicking the tile.
/// - `shape`: `Shape` variant inserted and represented by the tile icon.
/// - `compact`: uses compact toolbar styling when `true`.
pub(super) fn shape_tile(editor: &Rc<Editor>, shape: Shape, compact: bool) -> gtk::Button {
    draggable_tile(
        editor,
        Tile::Shape(shape),
        shape.label(),
        shape_icon(shape),
        "",
        compact,
    )
}

/// Maps a `Shape` variant to its corresponding ribbon icon.
/// - `shape`: shape whose icon variant is requested.
fn shape_icon(shape: Shape) -> Icon {
    // Select the matching icon glyph for each supported shape.
    match shape {
        // Use the square icon glyph.
        Shape::Square => Icon::ShapeSquare,
        // Use the circle icon glyph.
        Shape::Circle => Icon::ShapeCircle,
        // Use the line icon glyph.
        Shape::Line => Icon::ShapeLine,
    }
}

/// Builds the ribbon group containing tiles for all supported shapes.
/// - `editor`: shared editor state bound to each shape tile.
fn shapes_group(editor: &Rc<Editor>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    // Choice: size shape tiles homogeneously so all three tiles align evenly.
    row.set_homogeneous(true);
    for shape in [Shape::Square, Shape::Circle, Shape::Line] {
        row.append(&shape_tile(editor, shape, false));
    }
    group(tr!(RibbonShapes), &row)
}

/// Builds the ribbon group controlling shape fill, line width, opacity, and corner radius.
/// - `editor`: shared editor state updated by the style controls.
fn draw_style_group(editor: &Rc<Editor>) -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 6);
    box_.set_valign(gtk::Align::Center);
    let filled = gtk::CheckButton::with_label(tr!(ShapeFilled));
    filled.set_active(editor.draw_filled.get());
    // Choice: keep focus off the checkbox so canvas keyboard shortcuts remain active.
    filled.set_focus_on_click(false);
    let edit = Rc::downgrade(editor);
    filled.connect_toggled(move |button| {
        // Update the fill setting if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.set_draw_filled(button.is_active());
        }
    });
    box_.append(&filled);

    let thickness_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let thickness = gtk::SpinButton::with_range(1.0, f64::from(MAX_SHAPE_LINE_WIDTH), 1.0);
    thickness.set_width_chars(3);
    // Choice: clamp initial line width to `1..=MAX_SHAPE_LINE_WIDTH` to match the spin button bounds.
    thickness.set_value(f64::from(
        editor.draw_line_width.get().clamp(1, MAX_SHAPE_LINE_WIDTH),
    ));
    let thickness_label = label(tr!(ShapeLineWidth), "secondary");
    thickness_label.set_mnemonic_widget(Some(&thickness));
    let edit = Rc::downgrade(editor);
    thickness.connect_value_changed(move |spin| {
        // Update the stroke width if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.set_draw_line_width(spin.value_as_int());
        }
    });
    thickness_row.append(&thickness_label);
    thickness_row.append(&thickness);
    box_.append(&thickness_row);

    let extra_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    // Choice: expose alpha as a 0%..=100% percentage in 5% increments.
    let opacity = gtk::SpinButton::with_range(0.0, 100.0, 5.0);
    opacity.set_width_chars(3);
    opacity.set_value((f64::from(editor.draw_alpha.get()) / 255.0 * 100.0).round());
    opacity.set_tooltip_text(Some(tr!(ShapeOpacity)));
    let edit = Rc::downgrade(editor);
    opacity.connect_value_changed(move |spin| {
        // Update the draw alpha if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            // Choice: clamp user input to `0..=100` before scaling back to `0..=255`.
            let alpha = (spin.value().clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8;
            editor.set_draw_alpha(alpha);
        }
    });
    // Choice: step corner radius by 2 px across `0..=MAX_CORNER_RADIUS`.
    let radius = gtk::SpinButton::with_range(0.0, f64::from(MAX_CORNER_RADIUS), 2.0);
    radius.set_width_chars(3);
    radius.set_value(f64::from(editor.draw_corner_radius.get()));
    radius.set_tooltip_text(Some(tr!(ShapeCornerRadius)));
    let edit = Rc::downgrade(editor);
    radius.connect_value_changed(move |spin| {
        // Update the corner radius if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.set_draw_corner_radius(spin.value_as_int());
        }
    });
    extra_row.append(&label(tr!(ShapeOpacity), "secondary"));
    extra_row.append(&opacity);
    extra_row.append(&label(tr!(ShapeCornerRadius), "secondary"));
    extra_row.append(&radius);
    box_.append(&extra_row);

    group(tr!(BlockStyle), &box_)
}

/// Creates a tile button that opens a file chooser to insert an image layer.
/// - `window`: parent application window owning the file dialog.
/// - `editor`: shared editor state receiving the chosen image layer.
/// - `compact`: applies the `compact-tile` style class when `true`.
pub(super) fn image_layer_tile(
    window: &gtk::ApplicationWindow,
    editor: &Rc<Editor>,
    compact: bool,
) -> gtk::Button {
    let button = gtk::Button::new();
    button.add_css_class("module-tile");
    button.add_css_class("action-tile");
    // Apply compact styling when displayed outside the full ribbon.
    if compact {
        button.add_css_class("compact-tile");
    }
    button.set_child(Some(&module_face(
        tr!(InsertImage),
        Icon::Image,
        "",
    )));
    button.set_tooltip_text(Some(tr!(InsertImage)));
    // Choice: keep focus off the button so canvas keyboard shortcuts remain active.
    button.set_focus_on_click(false);
    connect_file_button(&button, window, editor, FileCommand::ImageLayer);
    button
}

/// Builds the ribbon group with draggable color swatches and a custom color picker.
/// - `editor`: shared editor state whose draw color is read and updated.
fn draw_colors_group(editor: &Rc<Editor>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.set_valign(gtk::Align::Center);
    let grid = gtk::Grid::builder()
        .row_spacing(4)
        .column_spacing(4)
        .valign(gtk::Align::Center)
        .build();
    let current = editor.draw_color.get();
    let [red, green, blue] = current.map(|channel| f32::from(channel) / 255.0);
    let color_button = gtk::ColorButton::builder()
        .title(tr!(DrawColor))
        .use_alpha(false)
        .rgba(&gdk::RGBA::new(red, green, blue, 1.0))
        .valign(gtk::Align::Center)
        .build();
    color_button.set_tooltip_text(Some(tr!(ChooseDrawColor)));

    // Choice: guard programmatic picker updates so clicking a swatch skips the `color_set` feedback loop.
    let syncing = Rc::new(Cell::new(false));
    let swatch_buttons: Rc<Vec<(Color, gtk::Button)>> = Rc::new(
        DRAW_SWATCHES
            .into_iter()
            .enumerate()
            .map(|(index, (class, name, color))| {
                let button = gtk::Button::new();
                button.add_css_class("draw-swatch");
                button.add_css_class(class);
                button.set_focus_on_click(false);
                // Highlight the swatch matching the editor's initial draw color.
                if color == current {
                    button.add_css_class("active-swatch");
                }
                button.set_tooltip_text(Some(i18n::text(name)));
                make_draggable(&button, Tile::Color(color));
                // Choice: arrange the 12 color swatches into a 6x2 grid.
                grid.attach(&button, (index % 6) as i32, (index / 6) as i32, 1, 1);
                (color, button)
            })
            .collect(),
    );

    for (color, button) in swatch_buttons.iter() {
        let color = *color;
        let edit = Rc::downgrade(editor);
        let picker = color_button.downgrade();
        let swatches = Rc::downgrade(&swatch_buttons);
        let guard = syncing.clone();
        button.connect_clicked(move |_| {
            // Highlight the clicked swatch if the swatch list is still alive.
            if let Some(swatches) = swatches.upgrade() {
                update_active_swatch(&swatches, color);
            }
            // Sync the color picker without triggering `color_set` if it is still alive.
            if let Some(picker) = picker.upgrade() {
                let [r, g, b] = color.map(|channel| f32::from(channel) / 255.0);
                guard.set(true);
                picker.set_rgba(&gdk::RGBA::new(r, g, b, 1.0));
                guard.set(false);
            }
            // Apply the clicked swatch color if the editor is still alive.
            if let Some(editor) = edit.upgrade() {
                editor.set_draw_color(color);
            }
        });
    }

    let edit = Rc::downgrade(editor);
    let swatches = Rc::downgrade(&swatch_buttons);
    let guard = syncing;
    color_button.connect_color_set(move |button| {
        // Ignore updates initiated programmatically while syncing from a swatch click.
        if guard.get() {
            return;
        }
        let rgba = button.rgba();
        let color =
            [rgba.red(), rgba.green(), rgba.blue()].map(|channel| (channel * 255.0).round() as u8);
        // Update swatch highlighting if the swatch list is still alive.
        if let Some(swatches) = swatches.upgrade() {
            update_active_swatch(&swatches, color);
        }
        // Apply the picked color if the editor is still alive.
        if let Some(editor) = edit.upgrade() {
            editor.set_draw_color(color);
        }
    });

    row.append(&grid);
    row.append(&color_button);
    group(tr!(Colors), &row)
}

/// Updates CSS classes on swatch buttons so only the active color is highlighted.
/// - `swatches`: slice of `(Color, gtk::Button)` pairs to update.
/// - `active`: color whose matching swatch receives the `active-swatch` class.
fn update_active_swatch(swatches: &[(Color, gtk::Button)], active: Color) {
    for &(color, ref button) in swatches {
        // Highlight swatches that match the active color.
        if color == active {
            button.add_css_class("active-swatch");
        // Clear highlight from swatches that do not match.
        } else {
            button.remove_css_class("active-swatch");
        }
    }
}

/// Creates a tile button that can be dragged onto the canvas or clicked to insert at center.
/// - `editor`: shared editor state receiving the inserted tile.
/// - `tile`: `Tile` payload attached to drag-and-drop and click insertion.
/// - `text`: localized label shown on the button and tooltip.
/// - `glyph`: icon shown on the tile face.
/// - `tone`: CSS tone class passed to full-size tile faces.
/// - `compact`: uses compact toolbar styling when `true`.
fn draggable_tile(
    editor: &Rc<Editor>,
    tile: Tile,
    text: &str,
    glyph: Icon,
    tone: &str,
    compact: bool,
) -> gtk::Button {
    let button = block_button(text, glyph, tone, compact);
    button.set_tooltip_text(Some(&tr!(DragOntoCanvas, text = text)));
    make_draggable(&button, tile);
    let editor = Rc::downgrade(editor);
    button.connect_clicked(move |_| {
        // Insert the tile if the editor is still alive.
        if let Some(editor) = editor.upgrade() {
            let size = editor.project.borrow().theme.profile.size();
            // Choice: place click-inserted tiles at the center of the active theme profile.
            editor.insert_tile(
                tile,
                Point {
                    x: size.width / 2,
                    y: size.height / 2,
                },
                true,
            );
        }
    });
    button
}

/// Creates a tile button that opens a file chooser to change the canvas background image.
/// - `window`: parent application window owning the file dialog.
/// - `editor`: shared editor state receiving the chosen background.
/// - `compact`: uses compact toolbar styling when `true`.
pub(super) fn background_tile(
    window: &gtk::ApplicationWindow,
    editor: &Rc<Editor>,
    compact: bool,
) -> gtk::Button {
    let button = block_button(tr!(Background), Icon::Image, "", compact);
    button.set_tooltip_text(Some(tr!(BackgroundHelp)));
    connect_file_button(&button, window, editor, FileCommand::Background);
    button
}

/// Creates a styled button face for either a compact toolbar or a full ribbon tile.
/// - `text`: localized label rendered inside the button.
/// - `glyph`: icon rendered inside the button.
/// - `tone`: CSS tone class used only for full-size module tiles.
/// - `compact`: selects compact `project-control` styling when `true`, or `module-tile` when `false`.
fn block_button(text: &str, glyph: Icon, tone: &str, compact: bool) -> gtk::Button {
    let button = gtk::Button::new();
    // Use compact inline styling for toolbar placements.
    if compact {
        button.add_css_class("project-control");
        button.set_child(Some(&graphic_label(glyph, text, true)));
    // Use full-size module tile styling inside the ribbon.
    } else {
        button.add_css_class("module-tile");
        button.set_child(Some(&module_face(text, glyph, tone)));
    }
    button
}
