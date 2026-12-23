use std::rc::Rc;

use cairo::Context;
use gtk::prelude::*;

use super::{
    Editor, FileCommand, Icon, ObjectCommand, Tile, connect_file_button, graphic_label, icon,
    label, make_draggable, metric_appearance, module_face,
};
use crate::i18n::{self, Message, tr};
use crate::theme::{Axis, Edge, Metric, ObjectOperation, Point};

pub(super) const ESSENTIALS: &str = "essentials";
type MetricGroup = (Message, &'static [Metric]);

pub(super) fn arrange_button(name: &str, command: ObjectCommand) -> gtk::Button {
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

pub(super) fn orientation_icon(landscape: bool) -> gtk::DrawingArea {
    ribbon_icon(move |context| {
        let (width, height) = if landscape { (15.0, 9.0) } else { (9.0, 15.0) };
        let x = (18.0 - width) / 2.0;
        let y = (18.0 - height) / 2.0;
        context.rectangle(x, y, width, height);
        let bezel = y + height - 2.5;
        line(context, &[(7.5, bezel), (10.5, bezel)]);
    })
}

fn ribbon_icon(draw: impl Fn(&Context) + 'static) -> gtk::DrawingArea {
    let glyph = gtk::DrawingArea::builder()
        .content_width(20)
        .content_height(20)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    glyph.set_draw_func(move |area, context, width, height| {
        let tint = area.style_context().color();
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
        if let Err(error) = context.stroke() {
            eprintln!("{}", tr!(IconError, error = error));
        }
    });
    glyph
}

fn draw_arrange_icon(context: &Context, command: ObjectCommand) {
    use ObjectCommand::{Arrange, Distribute, Group, Ungroup};
    use ObjectOperation::{Horizontal, SameHeight, SameSize, SameWidth, Vertical};

    if matches!(
        command,
        Arrange(Vertical(_) | SameHeight) | Distribute(Axis::Vertical)
    ) {
        context.translate(18.0, 0.0);
        context.rotate(std::f64::consts::FRAC_PI_2);
    }

    match command {
        Arrange(Horizontal(edge) | Vertical(edge)) => {
            let (guide, wide, narrow) = match edge {
                Edge::Start => (2.5, 5.0, 5.0),
                Edge::Center => (9.0, 4.0, 6.0),
                Edge::End => (15.5, 3.0, 7.0),
            };
            for (top, bottom) in [(1.5, 4.0), (7.5, 10.5), (14.0, 16.5)] {
                line(context, &[(guide, top), (guide, bottom)]);
            }
            context.rectangle(wide, 4.0, 10.0, 3.5);
            context.rectangle(narrow, 10.5, 6.0, 3.5);
        }
        Arrange(SameWidth | SameHeight) => {
            line(context, &[(2.5, 9.0), (15.5, 9.0)]);
            line(context, &[(5.5, 6.0), (2.5, 9.0), (5.5, 12.0)]);
            line(context, &[(12.5, 6.0), (15.5, 9.0), (12.5, 12.0)]);
        }
        Arrange(SameSize) => {
            context.rectangle(2.0, 2.0, 14.0, 14.0);
            line(context, &[(5.5, 12.5), (12.5, 5.5)]);
            line(context, &[(5.5, 9.5), (5.5, 12.5), (8.5, 12.5)]);
            line(context, &[(9.5, 5.5), (12.5, 5.5), (12.5, 8.5)]);
        }
        Distribute(_) => {
            for x in [1.5, 16.5] {
                line(context, &[(x, 2.5), (x, 15.5)]);
            }
            for x in [4.5, 8.0, 11.5] {
                context.rectangle(x, 5.0, 2.0, 8.0);
            }
        }
        Group => {
            context.rectangle(1.5, 3.5, 15.0, 11.0);
            context.rectangle(4.0, 6.5, 3.0, 5.0);
            context.rectangle(11.0, 6.5, 3.0, 5.0);
        }
        Ungroup => {
            context.rectangle(1.5, 5.0, 5.0, 8.0);
            context.rectangle(11.5, 5.0, 5.0, 8.0);
            for y in [4.5, 8.5, 12.5] {
                line(context, &[(9.0, y), (9.0, y + 1.0)]);
            }
        }
    }
}

fn line(context: &Context, points: &[(f64, f64)]) {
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
                let (glyph, tooltip) = if collapsed {
                    (Icon::ChevronDown, tr!(ExpandRibbon))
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
                if let Some(fold) = fold.upgrade() {
                    fold.set_active(false);
                }
            }
        });
        let show_tabs = gtk::GestureClick::new();
        show_tabs.set_propagation_phase(gtk::PropagationPhase::Capture);
        show_tabs.connect_pressed({
            let fold = fold.downgrade();
            move |_, _, _, _| {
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

    pub fn add_page(&self, name: &str, title: &str, groups: &[gtk::Box]) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.add_css_class("ribbon-page");
        for group in groups {
            row.append(group);
        }
        self.stack
            .add_titled(&scrolling_row(&row), Some(name), title);
        row
    }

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
        let categories: [(&str, Message, [MetricGroup; 2]); 4] = [
            (
                "processors",
                Message::CpuAndGpu,
                [
                    (
                        Message::RibbonProcessor,
                        &[Cpu, CpuFrequency, CpuTemperature, CpuFan],
                    ),
                    (
                        Message::RibbonGraphics,
                        &[Gpu, GpuMemoryUsed, GpuTemperature, GpuFan],
                    ),
                ],
            ),
            (
                "storage",
                Message::MemoryAndDisk,
                [
                    (Message::RibbonMemory, &[Ram, RamUsed, RamFree, RamTotal]),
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
                    (Message::RibbonEthernet, &[EthernetDownload, EthernetUpload]),
                    (Message::RibbonWifi, &[WifiDownload, WifiUpload]),
                ],
            ),
            (
                "clock",
                Message::DateAndTime,
                [
                    (Message::RibbonClock, &[Date, Time]),
                    (Message::RibbonSystem, &[Uptime]),
                ],
            ),
        ];
        for (name, title, groups) in categories {
            pages.push(self.add_page(
                name,
                i18n::text(title),
                &groups.map(|(caption, blocks)| metrics(editor, caption, blocks)),
            ));
        }
        pages
    }
}

fn scrolling_row(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .overlay_scrolling(false)
        .child(child)
        .build()
}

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

pub(super) fn command_face(glyph: Icon, text: &str, large: bool) -> gtk::Box {
    if !large {
        return graphic_label(glyph, text, true);
    }
    let face = gtk::Box::new(gtk::Orientation::Vertical, 5);
    face.set_halign(gtk::Align::Center);
    face.set_valign(gtk::Align::Center);
    face.append(&icon(glyph, 22));
    face.append(&label(text, "control-label"));
    face
}

pub(super) fn outlines_face(text: &str) -> gtk::Box {
    let glyph = ribbon_icon(|context| {
        context.set_dash(&[2.5, 2.0], 0.0);
        context.rectangle(2.5, 3.5, 13.0, 11.0);
    });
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

fn metrics(editor: &Rc<Editor>, caption: Message, blocks: &[Metric]) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    row.set_homogeneous(true);
    for &metric in blocks {
        row.append(&metric_tile(editor, metric, false));
    }
    group(i18n::text(caption), &row)
}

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
        if let Some(editor) = editor.upgrade() {
            let size = editor.project.borrow().theme.profile.size();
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

fn block_button(text: &str, glyph: Icon, tone: &str, compact: bool) -> gtk::Button {
    let button = gtk::Button::new();
    if compact {
        button.add_css_class("project-control");
        button.set_child(Some(&graphic_label(glyph, text, true)));
    } else {
        button.add_css_class("module-tile");
        button.set_child(Some(&module_face(text, glyph, tone)));
    }
    button
}
