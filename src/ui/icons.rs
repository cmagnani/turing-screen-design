use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use cairo::{Context, LineCap, LineJoin};
use gtk::prelude::*;

use crate::i18n::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Icon {
    // Metrics / Hardware (15)
    Cpu,
    CpuFrequency,
    Gpu,
    GpuMemory,
    Temperature,
    Fan,
    Memory,
    Disk,
    NetworkDownload,
    NetworkUpload,
    WifiDownload,
    WifiUpload,
    Calendar,
    Clock,
    Uptime,
    // Content & UI actions (28)
    Text,
    Image,
    Display,
    Preview,
    Edit,
    Layers,
    DragHandle,
    Check,
    Info,
    Warning,
    Update,
    NewDocument,
    FolderOpen,
    Folder,
    Save,
    Export,
    Undo,
    Settings,
    Blocks,
    ZoomFit,
    Palette,
    Trash,
    Geometry,
    GoUp,
    ChevronUp,
    ChevronDown,
    ChevronRight,
    Close,
    Refresh,
    // Shapes (3)
    ShapeSquare,
    ShapeCircle,
    ShapeLine,
    // Extended UI actions (12)
    Redo,
    Copy,
    Paste,
    Eye,
    EyeOff,
    Lock,
    Unlock,
    Grid,
    Eyedropper,
    Template,
    History,
    Play,
}

impl Icon {
    #[cfg(test)]
    pub(super) const ALL: [Self; 59] = [
        Self::Cpu,
        Self::CpuFrequency,
        Self::Gpu,
        Self::GpuMemory,
        Self::Temperature,
        Self::Fan,
        Self::Memory,
        Self::Disk,
        Self::NetworkDownload,
        Self::NetworkUpload,
        Self::WifiDownload,
        Self::WifiUpload,
        Self::Calendar,
        Self::Clock,
        Self::Uptime,
        Self::Text,
        Self::Image,
        Self::Display,
        Self::Preview,
        Self::Edit,
        Self::Layers,
        Self::DragHandle,
        Self::Check,
        Self::Info,
        Self::Warning,
        Self::Update,
        Self::NewDocument,
        Self::FolderOpen,
        Self::Folder,
        Self::Save,
        Self::Export,
        Self::Undo,
        Self::Settings,
        Self::Blocks,
        Self::ZoomFit,
        Self::Palette,
        Self::Trash,
        Self::Geometry,
        Self::GoUp,
        Self::ChevronUp,
        Self::ChevronDown,
        Self::ChevronRight,
        Self::Close,
        Self::Refresh,
        Self::ShapeSquare,
        Self::ShapeCircle,
        Self::ShapeLine,
        Self::Redo,
        Self::Copy,
        Self::Paste,
        Self::Eye,
        Self::EyeOff,
        Self::Lock,
        Self::Unlock,
        Self::Grid,
        Self::Eyedropper,
        Self::Template,
        Self::History,
        Self::Play,
    ];
}

pub(super) fn widget(glyph: Icon, size: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(size)
        .content_height(size)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    area.add_css_class("app-icon");
    area.set_draw_func(move |area, context, width, height| {
        let tint = area.style_context().color();
        let side = f64::from(width.min(height));
        let offset_x = (f64::from(width) - side) / 2.0;
        let offset_y = (f64::from(height) - side) / 2.0;
        context.translate(offset_x, offset_y);
        context.scale(side / 18.0, side / 18.0);
        context.set_source_rgba(
            tint.red().into(),
            tint.green().into(),
            tint.blue().into(),
            tint.alpha().into(),
        );
        context.set_line_width(1.45);
        context.set_line_cap(LineCap::Round);
        context.set_line_join(LineJoin::Round);
        if let Err(error) = draw(context, glyph) {
            eprintln!("{}", tr!(IconError, error = error));
        }
    });
    area
}

fn line(context: &Context, points: &[(f64, f64)]) {
    if let Some((&(x, y), rest)) = points.split_first() {
        context.move_to(x, y);
        for &(x, y) in rest {
            context.line_to(x, y);
        }
    }
}

fn circle(context: &Context, cx: f64, cy: f64, r: f64) {
    context.new_sub_path();
    context.arc(cx, cy, r, 0.0, TAU);
}

fn arc(context: &Context, cx: f64, cy: f64, r: f64, start: f64, end: f64) {
    context.new_sub_path();
    context.arc(cx, cy, r, start, end);
}

fn dot(context: &Context, cx: f64, cy: f64, r: f64) -> Result<(), cairo::Error> {
    context.new_path();
    context.arc(cx, cy, r, 0.0, TAU);
    context.fill()
}

fn rounded_rect(context: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    context.new_sub_path();
    context.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    context.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    context.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    context.arc(x + r, y + r, r, PI, 3.0 * FRAC_PI_2);
    context.close_path();
}

pub(super) fn draw(context: &Context, glyph: Icon) -> Result<(), cairo::Error> {
    match glyph {
        Icon::Cpu => {
            rounded_rect(context, 4.5, 4.5, 9.0, 9.0, 1.4);
            rounded_rect(context, 7.2, 7.2, 3.6, 3.6, 0.5);
            for offset in [7.2, 10.8] {
                line(context, &[(offset, 4.5), (offset, 2.2)]);
                line(context, &[(offset, 13.5), (offset, 15.8)]);
                line(context, &[(4.5, offset), (2.2, offset)]);
                line(context, &[(13.5, offset), (15.8, offset)]);
            }
            context.stroke()
        }
        Icon::CpuFrequency => {
            // 240-degree speedometer arc from 150° to 390° (30°).
            arc(context, 9.0, 10.0, 6.2, 5.0 * PI / 6.0, 13.0 * PI / 6.0);
            // Scale ticks along the arc.
            for deg in [150.0_f64, 210.0, 270.0, 330.0, 30.0] {
                let angle = deg.to_radians();
                let (c, s) = (angle.cos(), angle.sin());
                line(
                    context,
                    &[(9.0 + c * 4.5, 10.0 + s * 4.5), (9.0 + c * 6.2, 10.0 + s * 6.2)],
                );
            }
            // Needle pointing up-right.
            line(context, &[(9.0, 10.0), (12.4, 6.6)]);
            circle(context, 9.0, 10.0, 1.3);
            context.stroke()
        }
        Icon::Gpu => {
            // Left PCIe bracket + top tab.
            line(context, &[(1.8, 3.8), (3.1, 3.8), (3.1, 14.2)]);
            // PCB body.
            rounded_rect(context, 3.1, 5.0, 13.1, 7.6, 1.0);
            // Bottom PCIe edge connector.
            line(context, &[(5.2, 12.6), (5.2, 14.3), (12.6, 14.3), (12.6, 12.6)]);
            line(context, &[(9.4, 12.6), (9.4, 14.3)]);
            // Circular cooling fan + hub.
            circle(context, 7.8, 8.8, 2.3);
            // Right vent slats.
            for y in [7.2, 8.8, 10.4] {
                line(context, &[(12.0, y), (14.4, y)]);
            }
            context.stroke()?;
            dot(context, 7.8, 8.8, 0.85)
        }
        Icon::GpuMemory => {
            // Wide VRAM IC chip body.
            rounded_rect(context, 2.8, 5.4, 12.4, 7.2, 1.2);
            // 3 top pins + 3 bottom pins.
            for x in [5.6, 9.0, 12.4] {
                line(context, &[(x, 5.4), (x, 3.1)]);
                line(context, &[(x, 12.6), (x, 14.9)]);
            }
            // 2 horizontal memory bank bars inside.
            line(context, &[(5.4, 7.9), (12.6, 7.9)]);
            line(context, &[(5.4, 10.1), (12.6, 10.1)]);
            context.stroke()
        }
        Icon::Temperature => {
            // Thermometer stem with rounded cap joined to circular bulb.
            context.move_to(6.6, 10.8);
            context.line_to(6.6, 4.1);
            context.arc(8.2, 4.1, 1.6, PI, TAU);
            context.line_to(9.8, 10.8);
            // Bulb arc around the bottom opening.
            let dx = 1.6_f64;
            let r = 3.1_f64;
            let dy = (r * r - dx * dx).sqrt();
            let start = (-dy).atan2(dx);
            let end = PI - start;
            context.arc(8.2, 10.8 + dy, r, start, end);
            context.close_path();
            // Mercury stem line.
            line(context, &[(8.2, 6.8), (8.2, 12.6)]);
            // Degree ticks on the right.
            for y in [4.5, 6.8, 9.1] {
                line(context, &[(12.0, y), (14.2, y)]);
            }
            context.stroke()?;
            dot(context, 8.2, 10.8 + dy, 1.6)
        }
        Icon::Fan => {
            circle(context, 9.0, 9.0, 6.6);
            circle(context, 9.0, 9.0, 1.7);
            for i in 0..4 {
                context.save()?;
                context.translate(9.0, 9.0);
                context.rotate(f64::from(i) * FRAC_PI_2);
                context.move_to(0.6, -1.6);
                context.curve_to(2.0, -3.8, 1.4, -5.8, -0.8, -5.4);
                context.curve_to(-2.2, -5.1, -2.0, -3.0, -0.6, -1.6);
                context.restore()?;
            }
            context.stroke()
        }
        Icon::Memory => {
            // Horizontal RAM DIMM stick.
            rounded_rect(context, 2.0, 5.2, 14.0, 6.6, 1.0);
            // 3 IC blocks inside.
            for x in [4.0, 7.8, 11.6] {
                context.rectangle(x, 7.1, 2.4, 2.8);
            }
            // Gold contact teeth along bottom with center notch.
            for x in [3.8, 5.6, 7.4, 10.6, 12.4, 14.2] {
                line(context, &[(x, 11.8), (x, 13.7)]);
            }
            context.stroke()
        }
        Icon::Disk => {
            rounded_rect(context, 3.6, 2.2, 10.8, 13.6, 1.4);
            // Platter ring.
            circle(context, 9.0, 7.2, 3.0);
            // Lower bay divider + slot line.
            line(context, &[(3.6, 12.1), (14.4, 12.1)]);
            line(context, &[(6.0, 14.0), (10.2, 14.0)]);
            context.stroke()?;
            dot(context, 9.0, 7.2, 0.85)?;
            dot(context, 12.3, 14.0, 0.75)
        }
        Icon::NetworkDownload => {
            // Downward arrow into tray.
            line(context, &[(9.0, 2.8), (9.0, 11.2)]);
            line(context, &[(5.6, 8.0), (9.0, 11.4), (12.4, 8.0)]);
            line(context, &[(3.0, 11.8), (3.0, 14.8), (15.0, 14.8), (15.0, 11.8)]);
            context.stroke()
        }
        Icon::NetworkUpload => {
            // Upward arrow out of tray.
            line(context, &[(9.0, 11.4), (9.0, 2.8)]);
            line(context, &[(5.6, 6.2), (9.0, 2.8), (12.4, 6.2)]);
            line(context, &[(3.0, 11.8), (3.0, 14.8), (15.0, 14.8), (15.0, 11.8)]);
            context.stroke()
        }
        Icon::WifiDownload => {
            arc(context, 8.0, 12.2, 8.4, -2.35, -0.78);
            arc(context, 8.0, 12.2, 5.4, -2.3, -0.82);
            arc(context, 8.0, 12.2, 2.6, -2.25, -0.95);
            // Small downward arrow at bottom-right.
            line(context, &[(13.8, 9.8), (13.8, 15.2)]);
            line(context, &[(11.7, 13.1), (13.8, 15.2), (15.9, 13.1)]);
            context.stroke()?;
            dot(context, 7.6, 13.6, 1.1)
        }
        Icon::WifiUpload => {
            arc(context, 8.0, 12.2, 8.4, -2.35, -0.78);
            arc(context, 8.0, 12.2, 5.4, -2.3, -0.82);
            arc(context, 8.0, 12.2, 2.6, -2.25, -0.95);
            // Small upward arrow at bottom-right.
            line(context, &[(13.8, 15.2), (13.8, 9.8)]);
            line(context, &[(11.7, 11.9), (13.8, 9.8), (15.9, 11.9)]);
            context.stroke()?;
            dot(context, 7.6, 13.6, 1.1)
        }
        Icon::Calendar => {
            rounded_rect(context, 2.5, 4.0, 13.0, 11.8, 1.4);
            line(context, &[(2.5, 7.4), (15.5, 7.4)]);
            line(context, &[(6.2, 2.2), (6.2, 5.2)]);
            line(context, &[(11.8, 2.2), (11.8, 5.2)]);
            context.stroke()?;
            for y in [10.0, 12.9] {
                for x in [5.8, 9.0, 12.2] {
                    dot(context, x, y, 0.85)?;
                }
            }
            Ok(())
        }
        Icon::Clock => {
            circle(context, 9.0, 9.0, 6.6);
            line(context, &[(9.0, 9.0), (9.0, 5.2)]);
            line(context, &[(9.0, 9.0), (12.0, 10.6)]);
            context.stroke()
        }
        Icon::Uptime => {
            // Stopwatch crown + stem + side pusher + circular dial + hand.
            line(context, &[(7.2, 2.2), (10.8, 2.2)]);
            line(context, &[(9.0, 2.2), (9.0, 4.2)]);
            line(context, &[(13.4, 5.2), (14.8, 3.8)]);
            circle(context, 9.0, 10.0, 5.8);
            line(context, &[(9.0, 10.0), (11.8, 7.6)]);
            context.stroke()?;
            dot(context, 9.0, 10.0, 0.85)
        }
        Icon::Text => {
            // Serifed capital T.
            line(context, &[(3.2, 5.6), (3.2, 3.4), (14.8, 3.4), (14.8, 5.6)]);
            line(context, &[(9.0, 3.4), (9.0, 14.8)]);
            line(context, &[(6.4, 14.8), (11.6, 14.8)]);
            context.stroke()
        }
        Icon::Image => {
            rounded_rect(context, 2.4, 3.6, 13.2, 10.8, 1.3);
            line(
                context,
                &[(2.8, 12.6), (6.8, 8.6), (9.8, 11.4), (12.2, 9.2), (15.2, 12.4)],
            );
            context.stroke()?;
            dot(context, 6.2, 6.7, 1.05)
        }
        Icon::Display => {
            rounded_rect(context, 2.2, 3.2, 13.6, 9.2, 1.3);
            line(context, &[(9.0, 12.4), (9.0, 15.0)]);
            line(context, &[(5.8, 15.0), (12.2, 15.0)]);
            context.stroke()
        }
        Icon::Preview => {
            // Eye outline.
            context.move_to(2.0, 9.0);
            context.curve_to(4.6, 4.4, 13.4, 4.4, 16.0, 9.0);
            context.curve_to(13.4, 13.6, 4.6, 13.6, 2.0, 9.0);
            context.close_path();
            circle(context, 9.0, 9.0, 2.4);
            context.stroke()?;
            dot(context, 9.0, 9.0, 0.9)
        }
        Icon::Edit => {
            // Diagonal pencil pointing down-left.
            line(
                context,
                &[
                    (11.6, 3.2),
                    (14.8, 6.4),
                    (6.8, 14.4),
                    (2.8, 15.2),
                    (3.6, 11.2),
                    (11.6, 3.2),
                ],
            );
            line(context, &[(9.8, 5.0), (13.0, 8.2)]);
            context.stroke()
        }
        Icon::Layers => {
            // Top diamond.
            line(
                context,
                &[(9.0, 2.6), (15.6, 6.0), (9.0, 9.4), (2.4, 6.0), (9.0, 2.6)],
            );
            // Middle and bottom chevrons.
            line(context, &[(2.4, 9.4), (9.0, 12.8), (15.6, 9.4)]);
            line(context, &[(2.4, 12.6), (9.0, 16.0), (15.6, 12.6)]);
            context.stroke()
        }
        Icon::DragHandle => {
            for y in [4.5, 9.0, 13.5] {
                for x in [6.5, 11.5] {
                    dot(context, x, y, 1.35)?;
                }
            }
            Ok(())
        }
        Icon::Check => {
            line(context, &[(3.2, 9.5), (7.2, 13.5), (14.8, 4.8)]);
            context.stroke()
        }
        Icon::Info => {
            circle(context, 9.0, 9.0, 6.6);
            line(context, &[(9.0, 8.4), (9.0, 12.6)]);
            context.stroke()?;
            dot(context, 9.0, 5.7, 0.9)
        }
        Icon::Warning => {
            line(context, &[(9.0, 2.6), (15.8, 14.8), (2.2, 14.8), (9.0, 2.6)]);
            line(context, &[(9.0, 7.2), (9.0, 10.6)]);
            context.stroke()?;
            dot(context, 9.0, 12.8, 0.85)
        }
        Icon::Update => {
            circle(context, 9.0, 9.0, 6.6);
            line(context, &[(9.0, 12.4), (9.0, 5.8)]);
            line(context, &[(6.0, 8.8), (9.0, 5.8), (12.0, 8.8)]);
            context.stroke()
        }
        Icon::NewDocument => {
            // Page with folded top-right corner + plus.
            line(
                context,
                &[
                    (10.6, 2.4),
                    (4.4, 2.4),
                    (4.4, 15.6),
                    (13.6, 15.6),
                    (13.6, 5.4),
                    (10.6, 2.4),
                ],
            );
            line(context, &[(10.6, 2.4), (10.6, 5.4), (13.6, 5.4)]);
            line(context, &[(9.0, 8.2), (9.0, 12.8)]);
            line(context, &[(6.7, 10.5), (11.3, 10.5)]);
            context.stroke()
        }
        Icon::FolderOpen => {
            line(
                context,
                &[
                    (2.4, 14.0),
                    (2.4, 4.4),
                    (6.8, 4.4),
                    (8.4, 6.2),
                    (14.0, 6.2),
                    (14.0, 8.4),
                ],
            );
            line(
                context,
                &[
                    (2.4, 14.0),
                    (4.6, 8.4),
                    (15.8, 8.4),
                    (13.6, 14.0),
                    (2.4, 14.0),
                ],
            );
            context.stroke()
        }
        Icon::Folder => {
            line(
                context,
                &[
                    (2.4, 4.4),
                    (6.8, 4.4),
                    (8.4, 6.4),
                    (15.6, 6.4),
                    (15.6, 14.2),
                    (2.4, 14.2),
                    (2.4, 4.4),
                ],
            );
            context.stroke()
        }
        Icon::Save => {
            // Classic floppy disk outline with top shutter and bottom label.
            line(
                context,
                &[
                    (3.0, 2.8),
                    (12.4, 2.8),
                    (15.0, 5.4),
                    (15.0, 15.2),
                    (3.0, 15.2),
                    (3.0, 2.8),
                ],
            );
            line(context, &[(5.6, 2.8), (5.6, 6.8), (11.8, 6.8), (11.8, 2.8)]);
            line(
                context,
                &[(5.2, 15.2), (5.2, 10.2), (12.8, 10.2), (12.8, 15.2)],
            );
            context.stroke()
        }
        Icon::Export => {
            // Tray + upward arrow.
            line(context, &[(3.0, 10.8), (3.0, 14.6), (15.0, 14.6), (15.0, 10.8)]);
            line(context, &[(9.0, 11.4), (9.0, 3.0)]);
            line(context, &[(5.8, 6.2), (9.0, 3.0), (12.2, 6.2)]);
            context.stroke()
        }
        Icon::Undo => {
            // Curved arrow pointing left.
            line(context, &[(6.4, 3.6), (3.0, 7.0), (6.4, 10.4)]);
            context.move_to(3.2, 7.0);
            context.line_to(10.6, 7.0);
            context.arc(10.6, 11.0, 4.0, -FRAC_PI_2, FRAC_PI_2);
            context.line_to(8.0, 15.0);
            context.stroke()
        }
        Icon::Settings => {
            // 8-tooth gear outline + center ring.
            let outer = 6.7_f64;
            let inner = 4.9_f64;
            let teeth = 8;
            for i in 0..teeth {
                let base = f64::from(i) * TAU / f64::from(teeth);
                let step = TAU / f64::from(teeth * 4);
                let pts = [
                    (base - step * 1.4, inner),
                    (base - step * 0.85, outer),
                    (base + step * 0.85, outer),
                    (base + step * 1.4, inner),
                ];
                for (j, (angle, radius)) in pts.into_iter().enumerate() {
                    let x = 9.0 + angle.cos() * radius;
                    let y = 9.0 + angle.sin() * radius;
                    if i == 0 && j == 0 {
                        context.move_to(x, y);
                    } else {
                        context.line_to(x, y);
                    }
                }
            }
            context.close_path();
            circle(context, 9.0, 9.0, 2.3);
            context.stroke()
        }
        Icon::Blocks => {
            for (x, y) in [(2.8, 2.8), (10.0, 2.8), (2.8, 10.0), (10.0, 10.0)] {
                rounded_rect(context, x, y, 5.2, 5.2, 1.0);
            }
            context.stroke()
        }
        Icon::ZoomFit => {
            // 4 outward corner brackets.
            line(context, &[(2.6, 6.4), (2.6, 2.6), (6.4, 2.6)]);
            line(context, &[(11.6, 2.6), (15.4, 2.6), (15.4, 6.4)]);
            line(context, &[(15.4, 11.6), (15.4, 15.4), (11.6, 15.4)]);
            line(context, &[(6.4, 15.4), (2.6, 15.4), (2.6, 11.6)]);
            context.stroke()
        }
        Icon::Palette => {
            // Artist palette outline + thumb hole + color dots.
            context.move_to(9.0, 2.4);
            context.curve_to(13.2, 2.4, 15.8, 5.2, 15.8, 8.6);
            context.curve_to(15.8, 11.2, 13.8, 12.2, 12.2, 12.2);
            context.curve_to(10.8, 12.2, 10.6, 13.4, 10.6, 14.1);
            context.curve_to(10.6, 15.4, 9.4, 15.8, 8.4, 15.8);
            context.curve_to(4.6, 15.8, 2.2, 12.8, 2.2, 9.0);
            context.curve_to(2.2, 5.2, 5.0, 2.4, 9.0, 2.4);
            context.close_path();
            context.stroke()?;
            dot(context, 6.2, 6.8, 1.0)?;
            dot(context, 9.4, 5.4, 1.0)?;
            dot(context, 12.4, 7.6, 1.0)?;
            dot(context, 5.6, 10.6, 1.0)
        }
        Icon::Trash => {
            line(context, &[(3.2, 5.0), (14.8, 5.0)]);
            line(context, &[(6.6, 5.0), (6.6, 2.8), (11.4, 2.8), (11.4, 5.0)]);
            line(
                context,
                &[(4.6, 5.0), (5.2, 15.2), (12.8, 15.2), (13.4, 5.0)],
            );
            line(context, &[(7.6, 8.0), (7.6, 12.4)]);
            line(context, &[(10.4, 8.0), (10.4, 12.4)]);
            context.stroke()
        }
        Icon::Geometry => {
            // L-shaped drafting ruler with ticks.
            line(
                context,
                &[
                    (3.0, 2.8),
                    (7.0, 2.8),
                    (7.0, 11.0),
                    (15.2, 11.0),
                    (15.2, 15.0),
                    (3.0, 15.0),
                    (3.0, 2.8),
                ],
            );
            line(context, &[(3.0, 6.0), (5.0, 6.0)]);
            line(context, &[(3.0, 9.0), (5.0, 9.0)]);
            line(context, &[(9.0, 15.0), (9.0, 13.0)]);
            line(context, &[(12.0, 15.0), (12.0, 13.0)]);
            context.stroke()
        }
        Icon::GoUp => {
            line(context, &[(9.0, 14.8), (9.0, 3.6)]);
            line(context, &[(4.8, 7.8), (9.0, 3.6), (13.2, 7.8)]);
            context.stroke()
        }
        Icon::ChevronUp => {
            line(context, &[(4.2, 11.4), (9.0, 6.6), (13.8, 11.4)]);
            context.stroke()
        }
        Icon::ChevronDown => {
            line(context, &[(4.2, 6.8), (9.0, 11.6), (13.8, 6.8)]);
            context.stroke()
        }
        Icon::ChevronRight => {
            line(context, &[(6.8, 4.2), (11.6, 9.0), (6.8, 13.8)]);
            context.stroke()
        }
        Icon::Close => {
            line(context, &[(4.4, 4.4), (13.6, 13.6)]);
            line(context, &[(13.6, 4.4), (4.4, 13.6)]);
            context.stroke()
        }
        Icon::Refresh => {
            let start = 0.25;
            let end = TAU - FRAC_PI_4;
            arc(context, 9.0, 9.0, 5.8, start, end);
            let ax = 9.0 + end.cos() * 5.8;
            let ay = 9.0 + end.sin() * 5.8;
            line(context, &[(ax, ay - 3.2), (ax, ay), (ax - 3.2, ay)]);
            context.stroke()
        }
        Icon::ShapeSquare => {
            context.rectangle(3.2, 3.2, 11.6, 11.6);
            context.stroke()
        }
        Icon::ShapeCircle => {
            arc(context, 9.0, 9.0, 5.8, 0.0, TAU);
            context.stroke()
        }
        Icon::ShapeLine => {
            line(context, &[(3.5, 14.5), (14.5, 3.5)]);
            arc(context, 3.5, 14.5, 1.1, 0.0, TAU);
            arc(context, 14.5, 3.5, 1.1, 0.0, TAU);
            context.stroke()
        }
        Icon::Redo => {
            line(context, &[(11.6, 3.6), (15.0, 7.0), (11.6, 10.4)]);
            context.move_to(14.8, 7.0);
            context.line_to(7.4, 7.0);
            context.arc_negative(7.4, 11.0, 4.0, -FRAC_PI_2, FRAC_PI_2);
            context.line_to(10.0, 15.0);
            context.stroke()
        }
        Icon::Copy => {
            rounded_rect(context, 6.2, 6.2, 8.6, 9.0, 1.2);
            line(
                context,
                &[(11.6, 6.2), (11.6, 3.0), (3.2, 3.0), (3.2, 11.8), (6.2, 11.8)],
            );
            context.stroke()
        }
        Icon::Paste => {
            rounded_rect(context, 3.6, 4.2, 10.8, 11.2, 1.2);
            rounded_rect(context, 6.6, 2.4, 4.8, 3.0, 0.8);
            line(context, &[(6.4, 9.4), (11.6, 9.4)]);
            line(context, &[(6.4, 12.2), (10.2, 12.2)]);
            context.stroke()
        }
        Icon::Eye => {
            context.move_to(2.0, 9.0);
            context.curve_to(5.2, 4.2, 12.8, 4.2, 16.0, 9.0);
            context.curve_to(12.8, 13.8, 5.2, 13.8, 2.0, 9.0);
            context.close_path();
            circle(context, 9.0, 9.0, 2.4);
            context.stroke()
        }
        Icon::EyeOff => {
            context.move_to(2.0, 9.0);
            context.curve_to(5.2, 4.2, 12.8, 4.2, 16.0, 9.0);
            context.curve_to(12.8, 13.8, 5.2, 13.8, 2.0, 9.0);
            context.close_path();
            line(context, &[(3.2, 14.8), (14.8, 3.2)]);
            context.stroke()
        }
        Icon::Lock => {
            rounded_rect(context, 4.2, 8.2, 9.6, 7.2, 1.3);
            context.move_to(6.2, 8.2);
            context.line_to(6.2, 5.8);
            context.arc(9.0, 5.8, 2.8, PI, TAU);
            context.line_to(11.8, 8.2);
            context.stroke()?;
            dot(context, 9.0, 11.8, 0.9)
        }
        Icon::Unlock => {
            rounded_rect(context, 4.2, 8.2, 9.6, 7.2, 1.3);
            context.move_to(6.2, 8.2);
            context.line_to(6.2, 5.4);
            context.arc(9.0, 5.4, 2.8, PI, -0.35);
            context.stroke()?;
            dot(context, 9.0, 11.8, 0.9)
        }
        Icon::Grid => {
            rounded_rect(context, 3.0, 3.0, 12.0, 12.0, 1.2);
            line(context, &[(7.0, 3.0), (7.0, 15.0)]);
            line(context, &[(11.0, 3.0), (11.0, 15.0)]);
            line(context, &[(3.0, 7.0), (15.0, 7.0)]);
            line(context, &[(3.0, 11.0), (15.0, 11.0)]);
            context.stroke()
        }
        Icon::Eyedropper => {
            line(context, &[(3.4, 14.6), (6.4, 13.6), (13.4, 6.6), (11.4, 4.6), (4.4, 11.6), (3.4, 14.6)]);
            line(context, &[(9.8, 3.8), (14.2, 8.2)]);
            line(context, &[(12.2, 5.8), (14.4, 3.6)]);
            context.stroke()
        }
        Icon::Template => {
            rounded_rect(context, 2.6, 3.2, 12.8, 11.6, 1.2);
            line(context, &[(2.6, 7.0), (15.4, 7.0)]);
            line(context, &[(7.2, 7.0), (7.2, 14.8)]);
            context.stroke()
        }
        Icon::History => {
            arc(context, 9.0, 9.0, 5.8, -PI * 0.75, PI * 0.9);
            line(context, &[(2.4, 6.0), (3.4, 9.4), (6.8, 8.4)]);
            line(context, &[(9.0, 5.6), (9.0, 9.2), (11.8, 10.8)]);
            context.stroke()
        }
        Icon::Play => {
            line(context, &[(5.2, 3.4), (14.4, 9.0), (5.2, 14.6), (5.2, 3.4)]);
            context.stroke()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cairo::{Format, ImageSurface};

    #[test]
    fn all_icons_render_non_empty_within_bounds() {
        for glyph in Icon::ALL {
            let mut surface = ImageSurface::create(Format::ARgb32, 24, 24).unwrap();
            {
                let context = Context::new(&surface).unwrap();
                context.scale(24.0 / 18.0, 24.0 / 18.0);
                context.set_source_rgba(1.0, 1.0, 1.0, 1.0);
                context.set_line_width(1.45);
                context.set_line_cap(LineCap::Round);
                context.set_line_join(LineJoin::Round);
                assert!(draw(&context, glyph).is_ok(), "failed to draw {glyph:?}");
            }
            surface.flush();
            let data = surface.data().unwrap();
            let lit = data
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|pixel| pixel[3] > 0)
                .count();
            assert!(
                (15..500).contains(&lit),
                "icon {glyph:?} rendered {lit} lit pixels"
            );
        }
    }
}
