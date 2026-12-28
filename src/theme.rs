use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;

use gtk::gdk_pixbuf::Pixbuf;

use crate::i18n::{self, Language, tr};
pub use crate::metric::Metric;

pub const IMAGE_SIZE: i32 = 1920;
const MAX_BACKGROUND_SIZE: i32 = IMAGE_SIZE * 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub fn rounded(x: f64, y: f64) -> Self {
        Self {
            x: x.round() as i32,
            y: y.round() as i32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

impl Size {
    pub const fn new(width: i32, height: i32) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub position: Point,
    pub size: Size,
}

impl Rect {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            position: Point { x, y },
            size: Size::new(width, height),
        }
    }

    pub fn centered(center: Point, size: Size) -> Self {
        Self::new(
            center.x - size.width / 2,
            center.y - size.height / 2,
            size.width,
            size.height,
        )
    }

    pub fn right(self) -> i32 {
        self.position.x + self.size.width
    }

    pub fn bottom(self) -> i32 {
        self.position.y + self.size.height
    }

    pub fn center(self) -> Point {
        Point {
            x: self.position.x + self.size.width / 2,
            y: self.position.y + self.size.height / 2,
        }
    }

    pub fn contains(self, point: Point) -> bool {
        (self.position.x..self.right()).contains(&point.x)
            && (self.position.y..self.bottom()).contains(&point.y)
    }

    fn union(self, other: Self) -> Self {
        let x = self.position.x.min(other.position.x);
        let y = self.position.y.min(other.position.y);
        Self::new(
            x,
            y,
            self.right().max(other.right()) - x,
            self.bottom().max(other.bottom()) - y,
        )
    }

    fn intersects(self, other: Self) -> bool {
        self.position.x < other.right()
            && other.position.x < self.right()
            && self.position.y < other.bottom()
            && other.position.y < self.bottom()
    }

    fn clamped(self, screen: Size, minimum: Size) -> Self {
        let width = self.size.width.clamp(minimum.width, screen.width);
        let height = self.size.height.clamp(minimum.height, screen.height);
        Self::new(
            self.position.x.clamp(0, screen.width - width),
            self.position.y.clamp(0, screen.height - height),
            width,
            height,
        )
    }

    fn clamped_background(mut self, screen: Size) -> Self {
        let visible_width = self.size.width.min(32);
        let visible_height = self.size.height.min(32);
        self.position.x = self.position.x.clamp(
            visible_width - self.size.width,
            screen.width - visible_width,
        );
        self.position.y = self.position.y.clamp(
            visible_height - self.size.height,
            screen.height - visible_height,
        );
        self
    }

    fn scaled_from(self, anchor: Point, sx: f64, sy: f64) -> Self {
        let x = |coordinate| anchor.x + scaled(coordinate - anchor.x, sx);
        let y = |coordinate| anchor.y + scaled(coordinate - anchor.y, sy);
        let left = x(self.position.x);
        let top = y(self.position.y);
        // Round shared edges consistently to avoid creating gaps or overlaps.
        Self::new(left, top, x(self.right()) - left, y(self.bottom()) - top)
    }

    pub fn handle(self, radius: i32) -> Rect {
        let width = radius.min((self.size.width / 2).max(1));
        let height = radius.min((self.size.height / 2).max(1));
        Self::new(self.right() - width, self.bottom() - height, width, height)
    }
}

#[derive(Clone, Copy)]
pub enum GeometryField {
    X,
    Y,
    Width,
    Height,
}

impl GeometryField {
    pub fn value(self, rect: Rect) -> i32 {
        match self {
            Self::X => rect.position.x,
            Self::Y => rect.position.y,
            Self::Width => rect.size.width,
            Self::Height => rect.size.height,
        }
    }

    fn set(self, rect: &mut Rect, value: i32) {
        match self {
            Self::X => rect.position.x = value,
            Self::Y => rect.position.y = value,
            Self::Width => rect.size.width = value,
            Self::Height => rect.size.height = value,
        }
    }

    fn scale_factor(self, size: Size, value: i32) -> Option<f64> {
        let extent = match self {
            Self::Width => size.width,
            Self::Height => size.height,
            Self::X | Self::Y => return None,
        };
        Some(f64::from(value) / f64::from(extent))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenFormat {
    diagonal: &'static str,
    portrait: Size,
    circular: bool,
}

impl ScreenFormat {
    const fn new(diagonal: &'static str, width: i32, height: i32, circular: bool) -> Self {
        Self {
            diagonal,
            portrait: Size::new(width, height),
            circular,
        }
    }

    pub fn all() -> impl Iterator<Item = Self> {
        SCREENS.into_iter()
    }

    pub fn index(self) -> u32 {
        Self::all()
            .position(|screen| screen == self)
            .expect("known screen format") as u32
    }

    pub fn title(self) -> String {
        match i18n::language() {
            Language::English => format!("{}″", self.diagonal),
            Language::French | Language::German | Language::Spanish => {
                format!("{}″", self.diagonal.replace('.', ","))
            }
        }
    }
}

const STANDARD_SCREEN: ScreenFormat = ScreenFormat::new("3.5", 320, 480, false);

// Logical theme sizes in Turing Smart Screen Python 3.10.0, in portrait orientation.
const SCREENS: [ScreenFormat; 11] = [
    ScreenFormat::new("0.96", 80, 160, false),
    ScreenFormat::new("2.1", 480, 480, true),
    ScreenFormat::new("2.8", 480, 480, true),
    STANDARD_SCREEN,
    ScreenFormat::new("4.6", 320, 960, false),
    ScreenFormat::new("5", 480, 800, false),
    ScreenFormat::new("5.2", 720, 1280, false),
    ScreenFormat::new("8", 800, 1280, false),
    ScreenFormat::new("8.8", 480, 1920, false),
    ScreenFormat::new("9.2", 480, 1920, false),
    ScreenFormat::new("12.3", 720, 1920, false),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    screen: ScreenFormat,
    landscape: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            screen: STANDARD_SCREEN,
            landscape: false,
        }
    }
}

impl Profile {
    pub fn new(screen: ScreenFormat, landscape: bool) -> Self {
        Self { screen, landscape }
    }

    pub fn all() -> impl Iterator<Item = Self> {
        ScreenFormat::all().flat_map(|screen| [Self::new(screen, false), Self::new(screen, true)])
    }

    pub fn size(self) -> Size {
        let Size { width, height } = self.screen.portrait;
        if self.landscape {
            Size::new(height, width)
        } else {
            self.screen.portrait
        }
    }

    pub fn visible_size(self) -> Size {
        let mut size = self.size();
        if self.diagonal() == "9.2" {
            if self.landscape {
                size.height = 462;
            } else {
                size.width = 462;
            }
        }
        size
    }

    pub fn is_circular(self) -> bool {
        self.screen.circular
    }

    pub fn is_visible(self, rect: Rect) -> bool {
        let visible = self.visible_size();
        if rect.position.x < 0
            || rect.position.y < 0
            || rect.right() > visible.width
            || rect.bottom() > visible.height
        {
            return false;
        }
        if !self.is_circular() {
            return true;
        }
        let r = i64::from(visible.width) / 2;
        [
            (rect.position.x, rect.position.y),
            (rect.right(), rect.position.y),
            (rect.position.x, rect.bottom()),
            (rect.right(), rect.bottom()),
        ]
        .into_iter()
        .all(|(x, y)| {
            let dx = i64::from(x) - r;
            let dy = i64::from(y) - r;
            dx * dx + dy * dy <= r * r
        })
    }

    pub fn screen(self) -> ScreenFormat {
        self.screen
    }

    pub fn is_landscape(self) -> bool {
        self.landscape
    }

    pub fn from_display(diagonal: &str, orientation: &str) -> Option<Self> {
        let diagonal = diagonal
            .trim()
            .trim_end_matches(['"', '″'])
            .trim()
            .replace(',', ".");
        let diagonal = diagonal.strip_suffix(".0").unwrap_or(&diagonal);
        Self::all().find(|profile| {
            profile.diagonal() == diagonal
                && profile
                    .orientation()
                    .eq_ignore_ascii_case(orientation.trim())
        })
    }

    pub fn diagonal(self) -> &'static str {
        self.screen.diagonal
    }

    pub fn orientation(self) -> &'static str {
        if self.landscape {
            "landscape"
        } else {
            "portrait"
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Presentation {
    Value,
    Bar,
    Radial,
    History,
}

impl Presentation {
    pub const ALL: [Self; 4] = [Self::Value, Self::Bar, Self::Radial, Self::History];

    pub fn label(self) -> &'static str {
        match self {
            Self::Value => tr!(StyleValue),
            Self::Bar => tr!(StyleBar),
            Self::Radial => tr!(StyleCircle),
            Self::History => tr!(StyleHistory),
        }
    }
}

pub type Color = [u8; 3];
pub const DEFAULT_FOREGROUND: Color = [230, 242, 255];
pub const METER_TRACK: Color = [47, 62, 84];
pub const DEFAULT_SHAPE_LINE_WIDTH: i32 = 3;
pub const MAX_SHAPE_LINE_WIDTH: i32 = 64;
pub const MAX_CORNER_RADIUS: i32 = 256;
pub const MAX_BLUR_RADIUS: u8 = 20;
pub const MAX_DIM_OPACITY: u8 = 230;
pub const DEFAULT_BACKDROP_COLOR: Color = [16, 23, 35];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackdropFill {
    Solid(Color),
    LinearGradient {
        start: Color,
        end: Color,
        angle: i32,
    },
    RadialGradient {
        inner: Color,
        outer: Color,
    },
}

impl Default for BackdropFill {
    fn default() -> Self {
        Self::Solid(DEFAULT_BACKDROP_COLOR)
    }
}

struct ImageData {
    pixbuf: Pixbuf,
    hash: String,
}

#[derive(Clone)]
pub struct ImageAsset {
    inner: Rc<ImageData>,
}

impl ImageAsset {
    pub fn from_pixbuf(pixbuf: Pixbuf) -> Self {
        let mut header = Vec::with_capacity(16);
        header.extend_from_slice(&pixbuf.width().to_le_bytes());
        header.extend_from_slice(&pixbuf.height().to_le_bytes());
        header.extend_from_slice(&pixbuf.n_channels().to_le_bytes());
        header.extend_from_slice(&pixbuf.rowstride().to_le_bytes());
        let bytes = pixbuf.read_pixel_bytes();
        let mut checksum = gtk::glib::Checksum::new(gtk::glib::ChecksumType::Sha256)
            .expect("GLib supports SHA-256");
        checksum.update(&header);
        checksum.update(bytes.as_ref());
        let hash = checksum.string().expect("checksum string").to_string();
        Self {
            inner: Rc::new(ImageData { pixbuf, hash }),
        }
    }

    pub fn pixbuf(&self) -> &Pixbuf {
        &self.inner.pixbuf
    }

    pub fn hash(&self) -> &str {
        &self.inner.hash
    }
}

impl std::fmt::Debug for ImageAsset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageAsset")
            .field("width", &self.inner.pixbuf.width())
            .field("height", &self.inner.pixbuf.height())
            .field("hash", &self.inner.hash)
            .finish()
    }
}

impl PartialEq for ImageAsset {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner) || self.inner.hash == other.inner.hash
    }
}

impl Eq for ImageAsset {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Square,
    Circle,
    Line,
}

impl Shape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Square => tr!(ShapeSquare),
            Self::Circle => tr!(ShapeCircle),
            Self::Line => tr!(ShapeLine),
        }
    }

    pub fn default_size(self) -> Size {
        match self {
            Self::Square | Self::Circle => Size::new(80, 80),
            Self::Line => Size::new(120, 12),
        }
    }

    pub fn supports_fill(self) -> bool {
        matches!(self, Self::Square | Self::Circle)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeStyle {
    pub filled: bool,
    pub line_width: i32,
    pub alpha: u8,
    pub corner_radius: i32,
}

impl Default for ShapeStyle {
    fn default() -> Self {
        Self {
            filled: true,
            line_width: DEFAULT_SHAPE_LINE_WIDTH,
            alpha: 255,
            corner_radius: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomSensor {
    pub name: String,
    pub presentation: Presentation,
    pub sample: String,
}

impl Default for CustomSensor {
    fn default() -> Self {
        Self {
            name: "CustomSensor".into(),
            presentation: Presentation::Value,
            sample: "42".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Label(String),
    Metric(Metric, Presentation),
    CustomMetric(CustomSensor),
    Shape(Shape, ShapeStyle),
    Image { asset: ImageAsset, opacity: u8 },
}

impl Content {
    fn minimum_size(&self) -> Size {
        match self {
            Self::Metric(..) | Self::CustomMetric(_) => Size::new(56, 20),
            Self::Label(_) => Size::new(24, 14),
            Self::Shape(Shape::Line, _) => Size::new(4, 4),
            Self::Shape(..) | Self::Image { .. } => Size::new(8, 8),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Element {
    Background,
    Item(u64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Item(Element),
    Group(i32),
}

impl Layer {
    fn contains(self, item: &Item) -> bool {
        match self {
            Self::Item(element) => item.element() == element,
            Self::Group(group) => item.group == Some(group),
        }
    }
}

#[derive(Clone, Copy)]
pub enum LayerDrop {
    Above(Layer),
    Below(Layer),
    OntoItem(Element),
    IntoGroup(i32),
    Bottom,
}

#[derive(Clone, Copy)]
pub enum Edge {
    Start,
    Center,
    End,
}

impl Edge {
    fn offset(self, length: i32) -> i32 {
        match self {
            Self::Start => 0,
            Self::Center => length / 2,
            Self::End => length,
        }
    }
}

#[derive(Clone, Copy)]
pub enum ObjectOperation {
    Horizontal(Edge),
    Vertical(Edge),
    SameWidth,
    SameHeight,
    SameSize,
}

#[derive(Clone, Copy)]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

impl TextAlign {
    pub const ALL: [Self; 3] = [Self::Left, Self::Center, Self::Right];

    pub fn from_name(name: &str) -> Self {
        match name {
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Center,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => tr!(AnchorLeft),
            Self::Center => tr!(AnchorCenter),
            Self::Right => tr!(AnchorRight),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerticalAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

impl VerticalAlign {
    pub const ALL: [Self; 3] = [Self::Top, Self::Middle, Self::Bottom];

    pub fn from_name(name: &str) -> Self {
        match name {
            "top" => Self::Top,
            "bottom" => Self::Bottom,
            _ => Self::Middle,
        }
    }

    pub fn from_anchor(anchor: &str) -> Self {
        match anchor.chars().nth(1) {
            Some('t' | 'a') => Self::Top,
            Some('b' | 'd' | 's') => Self::Bottom,
            _ => Self::Middle,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Middle => "middle",
            Self::Bottom => "bottom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Top => tr!(AnchorTop),
            Self::Middle => tr!(AnchorMiddle),
            Self::Bottom => tr!(AnchorBottom),
        }
    }
}

pub fn text_anchor(horizontal: TextAlign, vertical: VerticalAlign) -> &'static str {
    match (horizontal, vertical) {
        (TextAlign::Left, VerticalAlign::Top) => "lt",
        (TextAlign::Left, VerticalAlign::Middle) => "lm",
        (TextAlign::Left, VerticalAlign::Bottom) => "lb",
        (TextAlign::Center, VerticalAlign::Top) => "mt",
        (TextAlign::Center, VerticalAlign::Middle) => "mm",
        (TextAlign::Center, VerticalAlign::Bottom) => "mb",
        (TextAlign::Right, VerticalAlign::Top) => "rt",
        (TextAlign::Right, VerticalAlign::Middle) => "rm",
        (TextAlign::Right, VerticalAlign::Bottom) => "rb",
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct HistoryStyle {
    pub length: i32,
    pub autoscale: bool,
    pub axis_color: Option<Color>,
    pub axis_font_size: i32,
    pub line_width: i32,
}

impl Default for HistoryStyle {
    fn default() -> Self {
        Self {
            length: 50,
            autoscale: false,
            axis_color: None,
            axis_font_size: 10,
            line_width: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RadialDecoration {
    #[default]
    None,
    Ellipse,
}

impl RadialDecoration {
    pub fn yaml_name(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Ellipse => "Ellipse",
        }
    }

    pub fn from_name(name: &str) -> Self {
        if name.trim().eq_ignore_ascii_case("ellipse") {
            Self::Ellipse
        } else {
            Self::None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RadialStyle {
    pub width: Option<i32>,
    pub angle_start: i32,
    pub angle_end: i32,
    pub angle_sep: i32,
    pub angle_steps: i32,
    pub clockwise: bool,
    pub bar_background: Option<Color>,
    pub show_text: bool,
    pub font_color: Option<Color>,
    pub custom_bbox: Option<[i32; 4]>,
    pub text_offset: [i32; 2],
    pub bar_decoration: RadialDecoration,
}

impl Default for RadialStyle {
    fn default() -> Self {
        Self {
            width: None,
            angle_start: RADIAL_START,
            angle_end: RADIAL_END,
            angle_sep: 0,
            angle_steps: 10,
            clockwise: true,
            bar_background: Some(METER_TRACK),
            show_text: true,
            font_color: None,
            custom_bbox: None,
            text_offset: [0, 0],
            bar_decoration: RadialDecoration::None,
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct ImportedStyle {
    pub font_size: Option<i32>,
    pub range: Option<(f64, f64)>,
    pub background: Option<Color>,
    pub history: Option<HistoryStyle>,
    pub interval: Option<i32>,
    pub format: Option<String>,
    pub alignment: TextAlign,
    pub vertical_alignment: VerticalAlign,
    pub show_unit: Option<bool>,
    pub min_size: Option<i32>,
    pub reverse_direction: Option<bool>,
    pub font: Option<String>,
    pub axis_font: Option<String>,
    pub radial: Option<RadialStyle>,
}

pub struct FontChoice {
    pub label: &'static str,
    pub path: &'static str,
}

pub const DEFAULT_FONT: &str = "roboto-mono/RobotoMono-Regular.ttf";

pub const FONTS: &[FontChoice] = &[
    FontChoice { label: "Roboto Mono Regular", path: "roboto-mono/RobotoMono-Regular.ttf" },
    FontChoice { label: "Roboto Mono Bold", path: "roboto-mono/RobotoMono-Bold.ttf" },
    FontChoice { label: "Roboto Mono Italic", path: "roboto-mono/RobotoMono-Italic.ttf" },
    FontChoice { label: "Roboto Mono Bold Italic", path: "roboto-mono/RobotoMono-BoldItalic.ttf" },
    FontChoice { label: "Roboto Mono Light", path: "roboto-mono/RobotoMono-Light.ttf" },
    FontChoice { label: "Roboto Mono Medium", path: "roboto-mono/RobotoMono-Medium.ttf" },
    FontChoice { label: "Roboto Mono SemiBold", path: "roboto-mono/RobotoMono-SemiBold.ttf" },
    FontChoice { label: "Roboto Regular", path: "roboto/Roboto-Regular.ttf" },
    FontChoice { label: "Roboto Bold", path: "roboto/Roboto-Bold.ttf" },
    FontChoice { label: "Roboto Italic", path: "roboto/Roboto-Italic.ttf" },
    FontChoice { label: "Roboto Bold Italic", path: "roboto/Roboto-BoldItalic.ttf" },
    FontChoice { label: "Roboto Light", path: "roboto/Roboto-Light.ttf" },
    FontChoice { label: "Roboto Medium", path: "roboto/Roboto-Medium.ttf" },
    FontChoice { label: "Roboto Black", path: "roboto/Roboto-Black.ttf" },
    FontChoice { label: "JetBrains Mono Regular", path: "jetbrains-mono/JetBrainsMono-Regular.ttf" },
    FontChoice { label: "JetBrains Mono Bold", path: "jetbrains-mono/JetBrainsMono-Bold.ttf" },
    FontChoice { label: "JetBrains Mono Italic", path: "jetbrains-mono/JetBrainsMono-Italic.ttf" },
    FontChoice { label: "JetBrains Mono Bold Italic", path: "jetbrains-mono/JetBrainsMono-BoldItalic.ttf" },
    FontChoice { label: "JetBrains Mono Light", path: "jetbrains-mono/JetBrainsMono-Light.ttf" },
    FontChoice { label: "JetBrains Mono Medium", path: "jetbrains-mono/JetBrainsMono-Medium.ttf" },
    FontChoice { label: "JetBrains Mono SemiBold", path: "jetbrains-mono/JetBrainsMono-SemiBold.ttf" },
    FontChoice { label: "JetBrains Mono ExtraBold", path: "jetbrains-mono/JetBrainsMono-ExtraBold.ttf" },
    FontChoice { label: "GeForce Bold", path: "geforce/GeForce-Bold.ttf" },
    FontChoice { label: "GeForce Light", path: "geforce/GeForce-Light.ttf" },
    FontChoice { label: "Generale Mono A", path: "generale-mono/GeneraleMonoA.ttf" },
    FontChoice { label: "Generale Mono B", path: "generale-mono/GeneraleMonoB.ttf" },
    FontChoice { label: "Generale Mono C", path: "generale-mono/GeneraleMonoC.ttf" },
    FontChoice { label: "Racespace Extended", path: "racespace/RACESPACEREGULAR-Extended.otf" },
    FontChoice { label: "Racespace Stripe", path: "racespace/RACESPACESTRIPE-Extended.otf" },
    FontChoice { label: "Cubic 11", path: "Cubic_11/Cubic_11.ttf" },
    FontChoice { label: "Boutique Bitmap 9x9", path: "BoutiqueBitmap9x9/BoutiqueBitmap9x9_1.92.ttf" },
    FontChoice { label: "Boutique Bitmap 9x9 Bold", path: "BoutiqueBitmap9x9/BoutiqueBitmap9x9_Bold_1.92.ttf" },
    FontChoice { label: "Fusion Pixel 10px", path: "fusion-pixel/fusion-pixel-10px-monospaced-zh_hans.otf" },
    FontChoice { label: "Fusion Pixel 12px", path: "fusion-pixel/fusion-pixel-12px-monospaced-zh_hans.otf" },
    FontChoice { label: "GlowSans SC Regular", path: "GlowSansSC-Compressed/GlowSansSC-Compressed-Regular.otf" },
    FontChoice { label: "GlowSans SC Bold", path: "GlowSansSC-Compressed/GlowSansSC-Compressed-Bold.otf" },
    FontChoice { label: "Source Han Sans Regular", path: "SourceHanSansCN/SourceHanSansCN-Regular.otf" },
    FontChoice { label: "Source Han Sans Bold", path: "SourceHanSansCN/SourceHanSansCN-Bold.otf" },
];

#[derive(Clone, PartialEq)]
pub struct BlockStyleSnapshot {
    pub color: Color,
    pub font: Option<String>,
    pub font_size: Option<i32>,
    pub alignment: Option<TextAlign>,
    pub vertical_alignment: Option<VerticalAlign>,
    pub show_background: bool,
    pub show_metric_label: bool,
    pub shape_style: Option<ShapeStyle>,
    pub radial: Option<RadialStyle>,
    pub history: Option<HistoryStyle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSettings {
    pub visible: bool,
    pub snap: bool,
    pub step: i32,
}

impl Default for GridSettings {
    fn default() -> Self {
        Self {
            visible: false,
            snap: false,
            step: 8,
        }
    }
}

impl GridSettings {
    pub const STEPS: [i32; 4] = [4, 8, 10, 16];

    pub fn normalize_step(step: i32) -> i32 {
        if Self::STEPS.contains(&step) { step } else { 8 }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct ItemOptions {
    pub metric_label_text: Option<String>,
    pub metric_label_color: Option<Color>,
    pub block_background_color: Option<Color>,
    pub bar_outline: bool,
    pub bar_track_color: Option<Color>,
    pub show_unit: Option<bool>,
    pub min_size: Option<i32>,
    pub reverse_direction: Option<bool>,
    pub range: Option<(f64, f64)>,
    pub interval: Option<i32>,
    pub format: Option<String>,
    pub radial: Option<RadialStyle>,
    pub history: Option<HistoryStyle>,
}

#[derive(Clone, PartialEq)]
pub struct Item {
    id: u64,
    pub custom_name: Option<String>,
    pub group: Option<i32>,
    pub aspect_locked: bool,
    pub visible: bool,
    pub locked: bool,
    pub content: Content,
    pub rect: Rect,
    pub color: Color,
    pub font: Option<String>,
    pub font_size: Option<i32>,
    pub alignment: Option<TextAlign>,
    pub vertical_alignment: Option<VerticalAlign>,
    pub imported: Option<ImportedStyle>,
    pub options: ItemOptions,
    pub show_background: bool,
    pub show_metric_label: bool,
}

impl Item {
    pub fn from_layer(
        content: Content,
        rect: Rect,
        color: Color,
        imported: Option<ImportedStyle>,
    ) -> Self {
        Self {
            id: 0,
            custom_name: None,
            group: None,
            aspect_locked: false,
            visible: true,
            locked: false,
            content,
            rect,
            color,
            font: None,
            font_size: None,
            alignment: None,
            vertical_alignment: None,
            imported,
            options: ItemOptions::default(),
            show_background: true,
            show_metric_label: true,
        }
    }

    pub fn style_snapshot(&self) -> BlockStyleSnapshot {
        BlockStyleSnapshot {
            color: self.color,
            font: self.font().map(str::to_owned),
            font_size: self.explicit_font_size(),
            alignment: self.has_alignment().then(|| self.alignment()),
            vertical_alignment: self.has_alignment().then(|| self.vertical_alignment()),
            show_background: self.show_background,
            show_metric_label: self.show_metric_label,
            shape_style: match self.content {
                Content::Shape(_, style) => Some(style),
                _ => None,
            },
            radial: matches!(self.content, Content::Metric(_, Presentation::Radial))
                .then(|| self.radial_style()),
            history: matches!(self.content, Content::Metric(_, Presentation::History))
                .then(|| self.history_style()),
        }
    }

    fn minimum_size(&self) -> Size {
        if self.imported.is_none() {
            return self.content.minimum_size();
        }
        match self.content {
            Content::Metric(_, Presentation::Radial) => Size::new(4, 4),
            _ => Size::new(1, 1),
        }
    }

    pub fn range(&self, metric: Metric) -> (f64, f64) {
        self.options
            .range
            .or_else(|| self.imported.as_ref().and_then(|style| style.range))
            .unwrap_or((0.0, f64::from(metric.scale_max())))
    }

    pub fn fill_fraction(&self, metric: Metric, value: f64) -> f64 {
        let (min, max) = self.range(metric);
        let span = max - min;
        if span <= 0.0 || !span.is_finite() {
            return 0.0;
        }
        ((value - min) / span).clamp(0.0, 1.0)
    }

    pub fn preferred_font(&self, fallback: i32) -> i32 {
        self.imported
            .as_ref()
            .and_then(|style| style.font_size)
            .unwrap_or(fallback)
    }

    pub fn history_style(&self) -> HistoryStyle {
        self.options
            .history
            .or_else(|| self.imported.as_ref().and_then(|style| style.history))
            .unwrap_or_default()
    }

    pub fn interval(&self) -> Option<i32> {
        self.options
            .interval
            .or_else(|| self.imported.as_ref().and_then(|style| style.interval))
    }

    pub fn alignment(&self) -> TextAlign {
        self.alignment
            .or_else(|| self.imported.as_ref().map(|style| style.alignment))
            .unwrap_or(TextAlign::Center)
    }

    pub fn vertical_alignment(&self) -> VerticalAlign {
        self.vertical_alignment
            .or_else(|| self.imported.as_ref().map(|style| style.vertical_alignment))
            .unwrap_or(VerticalAlign::Middle)
    }

    pub fn format(&self) -> Option<&str> {
        self.options
            .format
            .as_deref()
            .or_else(|| self.imported.as_ref().and_then(|style| style.format.as_deref()))
    }

    pub fn show_unit(&self) -> bool {
        self.options
            .show_unit
            .or_else(|| self.imported.as_ref().and_then(|style| style.show_unit))
            .unwrap_or(true)
    }

    pub fn min_size(&self) -> Option<i32> {
        self.options
            .min_size
            .or_else(|| self.imported.as_ref().and_then(|style| style.min_size))
    }

    pub fn reverse_direction(&self) -> bool {
        self.options
            .reverse_direction
            .or_else(|| {
                self.imported
                    .as_ref()
                    .and_then(|style| style.reverse_direction)
            })
            .unwrap_or(false)
    }

    pub fn metric_label_text(&self) -> Option<&str> {
        self.options.metric_label_text.as_deref()
    }

    pub fn metric_label_color(&self) -> Option<Color> {
        self.options.metric_label_color
    }

    pub fn block_background_color(&self) -> Option<Color> {
        self.options
            .block_background_color
            .or_else(|| self.imported.as_ref().and_then(|style| style.background))
    }

    pub fn bar_outline(&self) -> bool {
        self.options.bar_outline
    }

    pub fn bar_track_color(&self) -> Color {
        self.options.bar_track_color.unwrap_or(METER_TRACK)
    }

    pub fn font(&self) -> Option<&str> {
        self.font
            .as_deref()
            .or_else(|| self.imported.as_ref().and_then(|style| style.font.as_deref()))
    }

    pub fn explicit_font_size(&self) -> Option<i32> {
        self.font_size
            .or_else(|| self.imported.as_ref().and_then(|style| style.font_size))
    }

    pub fn has_font(&self) -> bool {
        match &self.content {
            Content::Label(_)
            | Content::Metric(_, Presentation::Value | Presentation::Radial) => true,
            Content::CustomMetric(s)
                if matches!(s.presentation, Presentation::Value | Presentation::Radial) =>
            {
                true
            }
            Content::Metric(..) | Content::CustomMetric(_) => {
                self.has_metric_label() && self.show_metric_label
            }
            Content::Shape(..) | Content::Image { .. } => false,
        }
    }

    pub fn has_font_size(&self) -> bool {
        match &self.content {
            Content::Label(_)
            | Content::Metric(_, Presentation::Value | Presentation::Radial) => true,
            Content::CustomMetric(s) => {
                matches!(s.presentation, Presentation::Value | Presentation::Radial)
            }
            _ => false,
        }
    }

    pub fn has_alignment(&self) -> bool {
        !matches!(self.content, Content::Shape(..) | Content::Image { .. })
    }

    pub fn has_shape_fill(&self) -> bool {
        matches!(self.content, Content::Shape(shape, _) if shape.supports_fill())
    }

    pub fn has_shape_line_width(&self) -> bool {
        matches!(
            self.content,
            Content::Shape(Shape::Line, _)
                | Content::Shape(_, ShapeStyle { filled: false, .. })
        )
    }

    pub fn axis_font(&self) -> Option<&str> {
        self.imported
            .as_ref()
            .and_then(|style| style.axis_font.as_deref())
    }

    pub fn radial_style(&self) -> RadialStyle {
        self.options
            .radial
            .or_else(|| self.imported.as_ref().and_then(|style| style.radial))
            .unwrap_or_default()
    }

    pub fn element(&self) -> Element {
        Element::Item(self.id)
    }

    pub fn name(&self) -> String {
        match &self.content {
            Content::Label(text) => text.clone(),
            Content::Metric(metric, presentation) => {
                format!("{} · {}", metric.label(), presentation.label())
            }
            Content::CustomMetric(sensor) => {
                format!("{} · {}", sensor.name, sensor.presentation.label())
            }
            Content::Shape(shape, _) => shape.label().to_owned(),
            Content::Image { .. } => tr!(ImageLayer).to_owned(),
        }
    }

    pub fn layer_name(&self) -> String {
        self.custom_name.clone().unwrap_or_else(|| self.name())
    }

    pub fn metric_label_rect(&self) -> Rect {
        let mut rect = self.rect;
        rect.size.width = (rect.size.width * 2 / 5).min(76);
        rect
    }

    pub fn has_block_background(&self) -> bool {
        match &self.imported {
            Some(style) => style.background.is_some(),
            None => self.has_metric_label(),
        }
    }

    pub fn has_metric_label(&self) -> bool {
        self.imported.is_none()
            && matches!(self.content, Content::Metric(..) | Content::CustomMetric(_))
    }

    pub fn is_metric(&self) -> bool {
        matches!(self.content, Content::Metric(..) | Content::CustomMetric(_))
    }

    pub fn is_presentation(&self, expected: Presentation) -> bool {
        match &self.content {
            Content::Metric(_, p) => *p == expected,
            Content::CustomMetric(s) => s.presentation == expected,
            _ => false,
        }
    }

    pub fn is_clock_or_date(&self) -> bool {
        matches!(
            self.content,
            Content::Metric(Metric::Date | Metric::Time, Presentation::Value)
        )
    }

    pub fn metric_value_rect(&self, presentation: Presentation) -> Rect {
        if self.imported.is_some() {
            if presentation == Presentation::Radial {
                let diameter = self.rect.size.width.min(self.rect.size.height) / 2 * 2;
                return Rect::centered(self.rect.center(), Size::new(diameter, diameter));
            }
            return self.rect;
        }
        let x = if self.show_metric_label {
            self.metric_label_rect().right()
        } else {
            self.rect.position.x
        };
        let y = self.rect.position.y;
        let width = self.rect.right() - x;
        let height = self.rect.size.height;
        match presentation {
            Presentation::Value => Rect::new(x, y, width, height),
            Presentation::History => Rect::new(x + 2, y + 2, width - 4, height - 4),
            Presentation::Bar => {
                let track = (height / 4).clamp(6, 24);
                Rect::new(x + 4, y + (height - track) / 2, width - 12, track)
            }
            Presentation::Radial => {
                let diameter = (width.min(height) - 4) / 2 * 2;
                Rect::new(
                    x + (width - diameter) / 2,
                    y + (height - diameter) / 2,
                    diameter,
                    diameter,
                )
            }
        }
    }
}

pub const RADIAL_START: i32 = 270;
pub const RADIAL_END: i32 = 269;

pub fn radial_width(rect: Rect) -> i32 {
    (rect.size.width / 10).clamp(2, 18)
}

pub fn radial_text_rect(rect: Rect) -> Rect {
    let side = (rect.size.width - 2 * radial_width(rect)) * 3 / 4;
    Rect::centered(rect.center(), Size::new(side, side))
}

#[derive(Clone, PartialEq)]
pub struct Background {
    pub image: Pixbuf,
    pub rect: Rect,
    pub aspect_locked: bool,
    pub visible: bool,
    pub locked: bool,
    pub dim_opacity: u8,
    pub blur_radius: u8,
    pub custom_name: Option<String>,
}

impl Background {
    pub fn new(image: Pixbuf, rect: Rect) -> Self {
        Self {
            image,
            rect,
            aspect_locked: true,
            visible: true,
            locked: false,
            dim_opacity: 0,
            blur_radius: 0,
            custom_name: None,
        }
    }

    pub fn layer_name(&self) -> &str {
        self.custom_name.as_deref().unwrap_or(tr!(Background))
    }
}

#[derive(Clone, Copy, Default)]
pub struct Guides {
    pub x: Option<i32>,
    pub y: Option<i32>,
}

#[derive(Clone, Default, PartialEq)]
pub struct Theme {
    pub profile: Profile,
    pub backdrop: BackdropFill,
    pub background: Option<Background>,
    pub items: Vec<Item>,
    pub author: Option<String>,
    pub rgb_led: Option<Color>,
    unlocked_groups: BTreeSet<i32>,
    group_names: BTreeMap<i32, String>,
    next_id: u64,
}

impl Theme {
    pub fn is_empty(&self) -> bool {
        self.background.is_none() && self.items.is_empty()
    }

    pub fn set_author(&mut self, author: Option<&str>) {
        self.author = author.and_then(sanitize_author);
    }

    pub fn set_rgb_led(&mut self, color: Option<Color>) {
        self.rgb_led = color;
    }

    pub fn has_visible_content(&self) -> bool {
        self.backdrop != BackdropFill::default()
            || self.background.as_ref().is_some_and(|bg| bg.visible)
            || self.items.iter().any(|item| item.visible)
    }

    pub fn is_element_visible(&self, element: Element) -> bool {
        match element {
            Element::Background => self.background.as_ref().is_some_and(|bg| bg.visible),
            Element::Item(_) => self.item(element).is_some_and(|item| item.visible),
        }
    }

    pub fn is_element_locked(&self, element: Element) -> bool {
        match element {
            Element::Background => self.background.as_ref().is_some_and(|bg| bg.locked),
            Element::Item(_) => self.item(element).is_some_and(|item| item.locked),
        }
    }

    pub fn is_layer_visible(&self, layer: Layer) -> bool {
        match layer {
            Layer::Item(element) => self.is_element_visible(element),
            Layer::Group(group) => self
                .items
                .iter()
                .any(|item| item.group == Some(group) && item.visible),
        }
    }

    pub fn is_layer_locked(&self, layer: Layer) -> bool {
        match layer {
            Layer::Item(element) => self.is_element_locked(element),
            Layer::Group(group) => {
                let mut members = self.items.iter().filter(|item| item.group == Some(group));
                members.clone().next().is_some() && members.all(|item| item.locked)
            }
        }
    }

    pub fn set_layer_visible(&mut self, layer: Layer, visible: bool) -> bool {
        match layer {
            Layer::Item(Element::Background) => {
                if let Some(bg) = self.background.as_mut()
                    && bg.visible != visible
                {
                    bg.visible = visible;
                    return true;
                }
                false
            }
            Layer::Item(element) => {
                if let Some(item) = self.item_mut(element)
                    && item.visible != visible
                {
                    item.visible = visible;
                    return true;
                }
                false
            }
            Layer::Group(group) => {
                let mut changed = false;
                for item in &mut self.items {
                    if item.group == Some(group) && item.visible != visible {
                        item.visible = visible;
                        changed = true;
                    }
                }
                changed
            }
        }
    }

    pub fn set_layer_locked(&mut self, layer: Layer, locked: bool) -> bool {
        match layer {
            Layer::Item(Element::Background) => {
                if let Some(bg) = self.background.as_mut()
                    && bg.locked != locked
                {
                    bg.locked = locked;
                    return true;
                }
                false
            }
            Layer::Item(element) => {
                if let Some(item) = self.item_mut(element)
                    && item.locked != locked
                {
                    item.locked = locked;
                    return true;
                }
                false
            }
            Layer::Group(group) => {
                let mut changed = false;
                for item in &mut self.items {
                    if item.group == Some(group) && item.locked != locked {
                        item.locked = locked;
                        changed = true;
                    }
                }
                changed
            }
        }
    }

    pub fn elements_in_rect(&self, marquee: Rect) -> Vec<Element> {
        let mut selected = Vec::new();
        let mut seen = HashSet::new();
        for item in &self.items {
            if !item.visible || item.locked || !item.rect.intersects(marquee) {
                continue;
            }
            for member in self.selection_unit(item.element()) {
                if !self.is_element_locked(member)
                    && self.is_element_visible(member)
                    && seen.insert(member)
                {
                    selected.push(member);
                }
            }
        }
        selected
    }

    pub fn extract_items(&self, elements: &[Element]) -> Vec<Item> {
        let wanted: HashSet<_> = elements.iter().copied().collect();
        let groups: HashSet<_> = self
            .items
            .iter()
            .filter(|item| wanted.contains(&item.element()))
            .filter_map(|item| item.group)
            .collect();
        self.items
            .iter()
            .filter(|item| {
                wanted.contains(&item.element())
                    || item.group.is_some_and(|group| groups.contains(&group))
            })
            .cloned()
            .collect()
    }

    pub fn paste_items(&mut self, items: &[Item], offset: Point) -> Vec<Element> {
        if items.is_empty() {
            return Vec::new();
        }
        let mut group_counts: BTreeMap<i32, usize> = BTreeMap::new();
        for item in items {
            if let Some(group) = item.group {
                *group_counts.entry(group).or_default() += 1;
            }
        }
        let mut available = self.available_group_ids();
        let mut mapped_groups = BTreeMap::new();
        for (old_group, count) in group_counts {
            if count >= 2
                && let Some(new_group) = available.next()
            {
                mapped_groups.insert(old_group, new_group);
            }
        }
        let screen = self.profile.size();
        let bounds = items.iter().map(|item| item.rect).reduce(Rect::union);
        let (dx, dy) = if let Some(bounds) = bounds {
            let max_dx = (screen.width - bounds.right()).max(-bounds.position.x);
            let max_dy = (screen.height - bounds.bottom()).max(-bounds.position.y);
            let min_dx = -bounds.position.x.max(0);
            let min_dy = -bounds.position.y.max(0);
            (
                offset.x.clamp(min_dx.min(max_dx), max_dx),
                offset.y.clamp(min_dy.min(max_dy), max_dy),
            )
        } else {
            (0, 0)
        };
        let mut inserted = Vec::with_capacity(items.len());
        for item in items {
            let mut copy = item.clone();
            copy.group = copy.group.and_then(|g| mapped_groups.get(&g).copied());
            copy.locked = false;
            copy.visible = true;
            copy.rect.position.x = copy.rect.position.x.saturating_add(dx);
            copy.rect.position.y = copy.rect.position.y.saturating_add(dy);
            copy.rect = copy.rect.clamped(screen, copy.minimum_size());
            inserted.push(self.push_item(copy));
        }
        inserted
    }

    pub fn apply_style_snapshot(
        &mut self,
        elements: &[Element],
        snapshot: &BlockStyleSnapshot,
    ) -> bool {
        let mut changed = false;
        for &element in elements {
            let Some(item) = self.item_mut(element) else {
                continue;
            };
            if item.locked {
                continue;
            }
            let before = item.clone();
            item.color = snapshot.color;
            if item.has_font() {
                if let Some(font) = &snapshot.font
                    && valid_font_path(font)
                {
                    item.font = Some(font.clone());
                    if let Some(imported) = item.imported.as_mut() {
                        imported.font = Some(font.clone());
                    }
                } else {
                    item.font = None;
                }
            }
            if item.has_font_size() {
                item.font_size = snapshot.font_size.map(|s| s.clamp(1, 128));
            }
            if item.has_alignment() {
                if let Some(align) = snapshot.alignment {
                    item.alignment = Some(align);
                    if let Some(imported) = item.imported.as_mut() {
                        imported.alignment = align;
                    }
                }
                if let Some(valign) = snapshot.vertical_alignment {
                    item.vertical_alignment = Some(valign);
                    if let Some(imported) = item.imported.as_mut() {
                        imported.vertical_alignment = valign;
                    }
                }
            }
            if item.has_block_background() {
                item.show_background = snapshot.show_background;
            }
            if item.has_metric_label() {
                item.show_metric_label = snapshot.show_metric_label;
            }
            if let (Content::Shape(shape, style), Some(src)) =
                (&mut item.content, snapshot.shape_style)
            {
                if shape.supports_fill() {
                    style.filled = src.filled;
                }
                style.line_width = src.line_width.clamp(1, MAX_SHAPE_LINE_WIDTH);
                style.alpha = src.alpha;
                style.corner_radius = src.corner_radius.clamp(0, MAX_CORNER_RADIUS);
            }
            if matches!(item.content, Content::Metric(_, Presentation::Radial))
                && let Some(radial) = snapshot.radial
            {
                item.options.radial = Some(radial);
                if let Some(imported) = item.imported.as_mut() {
                    imported.radial = Some(radial);
                }
            }
            if matches!(item.content, Content::Metric(_, Presentation::History))
                && let Some(history) = snapshot.history
            {
                item.options.history = Some(history);
                if let Some(imported) = item.imported.as_mut() {
                    imported.history = Some(history);
                }
            }
            if *item != before {
                changed = true;
            }
        }
        changed
    }

    pub fn from_project(
        profile: Profile,
        background: Option<Background>,
        layers: Vec<Item>,
    ) -> Result<Self, String> {
        let screen = profile.size();
        if let Some(background) = &background {
            let size = background.rect.size;
            if !(1..=MAX_BACKGROUND_SIZE).contains(&size.width)
                || !(1..=MAX_BACKGROUND_SIZE).contains(&size.height)
                || background.rect.clamped_background(screen) != background.rect
            {
                return Err(tr!(InvalidBackgroundGeometry).into());
            }
        }
        let mut theme = Self {
            profile,
            background,
            ..Self::default()
        };
        for item in layers {
            if item.font.as_deref().is_some_and(|value| !valid_font_path(value)) {
                return Err(tr!(InvalidFont).into());
            }
            if item.font_size.is_some_and(|size| !(1..=128).contains(&size)) {
                return Err(tr!(InvalidFontSize).into());
            }
            if item.imported.as_ref().is_some_and(|style| {
                style
                    .font_size
                    .is_some_and(|font| !(1..=800).contains(&font))
                    || style.range.is_some_and(|(min, max)| {
                        !min.is_finite() || !(max - min).is_finite() || max <= min
                    })
                    || style
                        .format
                        .as_deref()
                        .is_some_and(|value| !valid_date_format(value))
                    || style
                        .font
                        .as_deref()
                        .is_some_and(|value| !valid_font_path(value))
                    || style
                        .axis_font
                        .as_deref()
                        .is_some_and(|value| !valid_font_path(value))
                    || style
                        .radial
                        .is_some_and(|radial| radial.width.is_some_and(|width| width < 1))
            }) {
                return Err(tr!(InvalidImportedStyle).into());
            }
            match &item.content {
                Content::Label(text) if !valid_label(text) => {
                    return Err(tr!(InvalidProjectLabel).into());
                }
                Content::Metric(metric, presentation) if !metric.supports(*presentation) => {
                    return Err(tr!(
                        MetricStyleUnsupported,
                        style = presentation.label(),
                        metric = metric.label()
                    ));
                }
                Content::Shape(_, style)
                    if !(1..=MAX_SHAPE_LINE_WIDTH).contains(&style.line_width) =>
                {
                    return Err(tr!(InvalidLineWidth).into());
                }
                _ => {}
            }
            if item.rect.clamped(screen, item.minimum_size()) != item.rect {
                return Err(tr!(InvalidItemGeometry).into());
            }
            theme.push_item(item);
        }
        let mut seen = HashSet::new();
        let shared: HashSet<_> = theme
            .items
            .iter()
            .filter_map(|item| item.group)
            .filter(|&group| !seen.insert(group))
            .collect();
        for item in &mut theme.items {
            item.group = item.group.filter(|group| shared.contains(group));
        }
        Ok(theme)
    }

    pub fn change_profile(&mut self, profile: Profile) {
        let old = self.profile.size();
        let new = profile.size();
        self.profile = profile;
        if old == new {
            return;
        }
        let sx = f64::from(new.width) / f64::from(old.width);
        let sy = f64::from(new.height) / f64::from(old.height);
        for item in &mut self.items {
            let rect = item.rect;
            let left = scaled(rect.position.x, sx);
            let top = scaled(rect.position.y, sy);
            item.rect = Rect::new(
                left,
                top,
                scaled(rect.right(), sx) - left,
                scaled(rect.bottom(), sy) - top,
            )
            .clamped(new, item.minimum_size());
        }
        if let Some(background) = &mut self.background {
            let center = background.rect.center();
            let image = Size::new(background.image.width(), background.image.height());
            let largest = background.rect.size.width.max(background.rect.size.height);
            let factor = (fit_ratio(image, new) / fit_ratio(image, old))
                .min(f64::from(MAX_BACKGROUND_SIZE) / f64::from(largest));
            let size = Size::new(
                scaled(background.rect.size.width, factor).max(1),
                scaled(background.rect.size.height, factor).max(1),
            );
            background.rect = Rect::centered(
                Point {
                    x: scaled(center.x, sx),
                    y: scaled(center.y, sy),
                },
                size,
            )
            .clamped_background(new);
        }
    }

    pub fn load_background(&mut self, path: &Path) -> Result<(), String> {
        if !path.is_file() {
            return Err(tr!(DropSupportedFile).into());
        }
        let (_, width, height) = Pixbuf::file_info(path)
            .filter(|(format, _, _)| matches!(format.name().as_deref(), Some("png" | "jpeg")))
            .ok_or(tr!(UnreadableImage))?;
        let image = if width.max(height) <= IMAGE_SIZE {
            Pixbuf::from_file(path)
        } else {
            Pixbuf::from_file_at_scale(path, IMAGE_SIZE, IMAGE_SIZE, true)
        }
        .map_err(|error| tr!(ReadImageError, error = error))?;
        let screen = self.profile.size();
        let factor = fit_ratio(Size::new(image.width(), image.height()), screen);
        let size = Size::new(
            scaled(image.width(), factor).max(1),
            scaled(image.height(), factor).max(1),
        );
        let rect = Rect::centered(
            Point {
                x: screen.width / 2,
                y: screen.height / 2,
            },
            size,
        );
        let mut background = Background::new(image, rect);
        background.custom_name = self.background.take().and_then(|old| old.custom_name);
        self.background = Some(background);
        Ok(())
    }

    pub fn place_metric_with_style(
        &mut self,
        metric: Metric,
        presentation: Presentation,
        rect: Rect,
        color: Color,
    ) -> Element {
        let style = if metric.supports(presentation) {
            presentation
        } else {
            metric.default_presentation()
        };
        self.insert(Content::Metric(metric, style), rect, color)
    }

    pub fn place_metric(&mut self, metric: Metric, center: Point) -> Element {
        let style = metric.default_presentation();
        if let Some((element, original, group)) = self
            .metric_item_mut(metric, style)
            .map(|item| (item.element(), item.rect, item.group))
        {
            if group.is_some() {
                let members = self.selection_unit(element);
                self.move_group(
                    &self.element_rects(&members),
                    Point {
                        x: center.x - original.center().x,
                        y: center.y - original.center().y,
                    },
                );
            } else {
                self.set_rect(element, Rect::centered(center, original.size));
            }
            return element;
        }
        let screen = self.profile.size();
        let size = if style == Presentation::Bar {
            Size::new(190.min(screen.width), 46.min(screen.height))
        } else {
            Size::new(
                if metric.fitting_text().chars().count() > 10 {
                    214
                } else {
                    152
                },
                54,
            )
        };
        self.insert(
            Content::Metric(metric, style),
            Rect::centered(center, size),
            DEFAULT_FOREGROUND,
        )
    }

    pub fn place_label(&mut self, text: String, center: Point) -> Element {
        let width = (text.chars().count() as i32 * 12 + 16)
            .max(86)
            .min(self.profile.size().width);
        self.insert(
            Content::Label(text),
            Rect::centered(center, Size::new(width, 38)),
            DEFAULT_FOREGROUND,
        )
    }

    pub fn drop_label(&mut self, path: &Path, point: Point) -> Result<Element, String> {
        const MAX_BYTES: u64 = 4096;
        if !path.is_file() {
            return Err(tr!(DropUtf8).into());
        }
        let mut raw = String::new();
        File::open(path)
            .and_then(|file| file.take(MAX_BYTES + 1).read_to_string(&mut raw))
            .map_err(|error| tr!(ReadLabelError, error = error))?;
        if raw.len() as u64 > MAX_BYTES {
            return Err(tr!(LabelFileTooLarge).into());
        }
        let text = raw
            .trim_start_matches('\u{feff}')
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !valid_label(&text) {
            return Err(tr!(LabelLength).into());
        }
        if let Some(element) = self.element_at(point)
            && self
                .item(element)
                .is_some_and(|item| matches!(item.content, Content::Label(_)))
        {
            self.set_label_text(element, &text)?;
            return Ok(element);
        }
        Ok(self.place_label(text, point))
    }

    pub fn set_label_text(&mut self, element: Element, text: &str) -> Result<(), String> {
        let normalized = normalize_label(text).ok_or_else(|| tr!(LabelLength).to_owned())?;
        let Some(Item {
            content: Content::Label(label),
            ..
        }) = self.item_mut(element)
        else {
            return Err(tr!(SelectedItemMissing).into());
        };
        *label = normalized;
        Ok(())
    }

    pub fn set_font(&mut self, element: Element, font: Option<&str>) -> Result<(), String> {
        if font.is_some_and(|value| !valid_font_path(value)) {
            return Err(tr!(InvalidFont).into());
        }
        let normalized = font
            .filter(|&value| value != DEFAULT_FONT)
            .map(str::to_owned);
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Some(style) = &mut item.imported {
            style.font = normalized;
            item.font = None;
        } else {
            item.font = normalized;
        }
        Ok(())
    }

    pub fn set_font_size(&mut self, element: Element, size: Option<i32>) -> Result<(), String> {
        if size.is_some_and(|value| !(1..=128).contains(&value)) {
            return Err(tr!(InvalidFontSize).into());
        }
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        item.font_size = size;
        if let Some(style) = &mut item.imported {
            style.font_size = size;
        }
        Ok(())
    }

    pub fn set_alignment(&mut self, element: Element, alignment: TextAlign) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Some(style) = &mut item.imported {
            style.alignment = alignment;
            item.alignment = None;
        } else {
            item.alignment = (alignment != TextAlign::Center).then_some(alignment);
        }
        Ok(())
    }

    pub fn set_vertical_alignment(
        &mut self,
        element: Element,
        alignment: VerticalAlign,
    ) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Some(style) = &mut item.imported {
            style.vertical_alignment = alignment;
            item.vertical_alignment = None;
        } else {
            item.vertical_alignment = (alignment != VerticalAlign::Middle).then_some(alignment);
        }
        Ok(())
    }

    pub fn apply_presentation(
        &mut self,
        element: Element,
        presentation: Presentation,
    ) -> Result<(), String> {
        let Some(Item {
            content: Content::Metric(metric, current),
            ..
        }) = self.item(element)
        else {
            return Err(tr!(DropStyleOnMetric).into());
        };
        if *current == presentation {
            return Ok(());
        }
        let metric = *metric;
        if !metric.supports(presentation) {
            return Err(tr!(
                MetricStyleUnsupported,
                style = presentation.label(),
                metric = metric.label()
            ));
        }
        if self.metric_item_mut(metric, presentation).is_some() {
            return Err(tr!(
                MetricStyleDuplicate,
                metric = metric.label(),
                style = presentation.label()
            ));
        }
        let screen = self.profile.size();
        if let Some(item) = self.item_mut(element) {
            item.content = Content::Metric(metric, presentation);
            if presentation == Presentation::Radial
                && (item.rect.size.height < 88 || item.rect.size.width < 4)
            {
                item.rect = Rect::centered(
                    item.rect.center(),
                    Size::new(item.rect.size.width.max(56), item.rect.size.height.max(88)),
                )
                .clamped(screen, item.minimum_size());
            }
        }
        Ok(())
    }

    pub fn apply_color(&mut self, element: Element, color: Color) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(DropColorOnItem))?;
        item.color = color;
        Ok(())
    }

    pub fn place_shape(
        &mut self,
        shape: Shape,
        center: Point,
        color: Color,
        style: ShapeStyle,
    ) -> Element {
        let line_width = style.line_width.clamp(1, MAX_SHAPE_LINE_WIDTH);
        let normalized_style = ShapeStyle {
            filled: shape.supports_fill() && style.filled,
            line_width,
            alpha: style.alpha,
            corner_radius: style.corner_radius.clamp(0, MAX_CORNER_RADIUS),
        };
        let screen = self.profile.size();
        let mut size = shape.default_size();
        if shape == Shape::Line {
            size.height = size.height.max(line_width);
        }
        size = Size::new(size.width.min(screen.width), size.height.min(screen.height));
        self.insert(
            Content::Shape(shape, normalized_style),
            Rect::centered(center, size),
            color,
        )
    }

    pub fn set_shape_filled(&mut self, element: Element, filled: bool) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Content::Shape(shape, style) = &mut item.content
            && shape.supports_fill()
        {
            style.filled = filled;
        }
        Ok(())
    }

    pub fn set_shape_line_width(&mut self, element: Element, width: i32) -> Result<(), String> {
        if !(1..=MAX_SHAPE_LINE_WIDTH).contains(&width) {
            return Err(tr!(InvalidLineWidth).into());
        }
        let screen = self.profile.size();
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        let minimum = item.minimum_size();
        if let Content::Shape(shape, style) = &mut item.content {
            style.line_width = width;
            if *shape == Shape::Line {
                if item.rect.size.width >= item.rect.size.height {
                    if item.rect.size.height < width {
                        item.rect.size.height = width;
                    }
                } else if item.rect.size.width < width {
                    item.rect.size.width = width;
                }
                item.rect = item.rect.clamped(screen, minimum);
            }
        }
        Ok(())
    }

    pub fn apply_defaults(
        &mut self,
        element: Element,
        font: &str,
        font_size: i32,
        color: Color,
    ) {
        let _ = self.set_font(element, Some(font));
        let _ = self.set_font_size(element, Some(font_size));
        let _ = self.apply_color(element, color);
    }

    fn insert(&mut self, content: Content, rect: Rect, color: Color) -> Element {
        let rect = rect.clamped(self.profile.size(), content.minimum_size());
        self.push_item(Item::from_layer(content, rect, color, None))
    }

    fn push_item(&mut self, mut item: Item) -> Element {
        self.next_id += 1;
        item.id = self.next_id;
        let element = item.element();
        self.items.push(item);
        element
    }

    fn metric_item_mut(&mut self, metric: Metric, presentation: Presentation) -> Option<&mut Item> {
        self.items.iter_mut().find(|item| {
            matches!(item.content, Content::Metric(m, p) if (m, p) == (metric, presentation))
        })
    }

    pub fn item(&self, element: Element) -> Option<&Item> {
        self.items.iter().find(|item| item.element() == element)
    }

    pub fn item_mut(&mut self, element: Element) -> Option<&mut Item> {
        self.items.iter_mut().find(|item| item.element() == element)
    }

    pub fn element_at(&self, point: Point) -> Option<Element> {
        self.items
            .iter()
            .rev()
            .find(|item| item.visible && !item.locked && item.rect.contains(point))
            .map(Item::element)
            .or_else(|| {
                self.background
                    .as_ref()
                    .filter(|bg| bg.visible && !bg.locked && bg.rect.contains(point))
                    .map(|_| Element::Background)
            })
    }

    pub fn rect(&self, element: Element) -> Option<Rect> {
        match element {
            Element::Background => self.background.as_ref().map(|background| background.rect),
            Element::Item(_) => self.item(element).map(|item| item.rect),
        }
    }

    pub fn element_rects(&self, elements: &[Element]) -> Vec<(Element, Rect)> {
        elements
            .iter()
            .filter_map(|&element| self.rect(element).map(|rect| (element, rect)))
            .collect()
    }

    pub fn group_of(&self, element: Element) -> Option<i32> {
        self.item(element).and_then(|item| item.group)
    }

    pub fn group_elements(&self, group: i32) -> Vec<Element> {
        self.items
            .iter()
            .filter(|item| item.group == Some(group))
            .map(Item::element)
            .collect()
    }

    pub fn layer_name(&self, layer: Layer) -> Option<String> {
        match layer {
            Layer::Item(Element::Background) => self
                .background
                .as_ref()
                .map(|background| background.layer_name().to_owned()),
            Layer::Item(element) => self.item(element).map(Item::layer_name),
            Layer::Group(group) => self
                .layer_reference(layer)
                .map(|_| self.group_name(group)),
        }
    }

    pub fn layer_reference(&self, layer: Layer) -> Option<Element> {
        match layer {
            Layer::Item(element) => self.rect(element).map(|_| element),
            Layer::Group(group) => self
                .items
                .iter()
                .rfind(|item| item.group == Some(group))
                .map(Item::element),
        }
    }

    pub fn group_name(&self, group: i32) -> String {
        self.group_names
            .get(&group)
            .cloned()
            .unwrap_or_else(|| tr!(GroupId, group = group))
    }

    pub fn named_groups(&self) -> impl Iterator<Item = (i32, &str)> {
        self.group_names
            .iter()
            .map(|(&id, name)| (id, name.as_str()))
    }

    pub fn restore_group_names(&mut self, mut names: BTreeMap<i32, String>) {
        let groups: HashSet<_> = self.items.iter().filter_map(|item| item.group).collect();
        names.retain(|group, _| groups.contains(group));
        self.group_names = names;
    }

    pub fn rename_layer(&mut self, layer: Layer, name: &str) -> Result<(), &'static str> {
        let name = normalize_label(name.trim()).ok_or(tr!(LayerNameLength))?;
        match layer {
            Layer::Item(Element::Background) => {
                let background = self.background.as_mut().ok_or(tr!(SelectedItemMissing))?;
                background.custom_name = (name != tr!(Background)).then_some(name);
            }
            Layer::Item(element) => {
                let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
                item.custom_name = (name != item.name()).then_some(name);
            }
            Layer::Group(group) => {
                self.layer_reference(layer)
                    .ok_or(tr!(SelectedItemMissing))?;
                if name == tr!(GroupId, group = group) {
                    self.group_names.remove(&group);
                } else {
                    self.group_names.insert(group, name);
                }
            }
        }
        Ok(())
    }

    pub fn selection_unit(&self, element: Element) -> Vec<Element> {
        let Some(group) = self.group_of(element) else {
            return vec![element];
        };
        self.items
            .iter()
            .filter(|item| item.group == Some(group) && item.element() != element)
            .map(Item::element)
            .chain(std::iter::once(element))
            .collect()
    }

    pub fn is_single_group(&self, selection: &[Element]) -> bool {
        self.selection_group(selection).is_some()
    }

    fn selection_group(&self, selection: &[Element]) -> Option<i32> {
        let (&first, others) = selection.split_first()?;
        let group = self.group_of(first)?;
        others
            .iter()
            .all(|&element| self.group_of(element) == Some(group))
            .then_some(group)
    }

    pub fn aspect_lock(&self, selection: &[Element]) -> Option<bool> {
        match selection {
            [Element::Background] => self
                .background
                .as_ref()
                .map(|background| background.aspect_locked),
            [element] => self.item(*element).map(|item| item.aspect_locked),
            _ => self
                .selection_group(selection)
                .map(|group| !self.unlocked_groups.contains(&group)),
        }
    }

    pub fn set_aspect_lock(&mut self, selection: &[Element], locked: bool) {
        match selection {
            [Element::Background] => {
                if let Some(background) = &mut self.background {
                    background.aspect_locked = locked;
                }
            }
            [element] => {
                if let Some(item) = self.item_mut(*element) {
                    item.aspect_locked = locked;
                }
            }
            _ => {
                if let Some(group) = self.selection_group(selection) {
                    if locked {
                        self.unlocked_groups.remove(&group);
                    } else {
                        self.unlocked_groups.insert(group);
                    }
                }
            }
        }
    }

    pub fn unlocked_groups(&self) -> impl Iterator<Item = i32> + '_ {
        self.unlocked_groups.iter().copied()
    }

    pub fn restore_unlocked_groups(&mut self, groups: Vec<i32>) {
        let existing: HashSet<_> = self.items.iter().filter_map(|item| item.group).collect();
        self.unlocked_groups = groups
            .into_iter()
            .filter(|group| existing.contains(group))
            .collect();
    }

    pub fn selected_group_bounds(&self, selection: &[Element]) -> Option<Rect> {
        if selection.len() < 2 || !self.is_single_group(selection) {
            return None;
        }
        self.selection_bounds(selection)
    }

    pub fn selection_bounds(&self, selection: &[Element]) -> Option<Rect> {
        selection
            .iter()
            .filter_map(|&element| self.rect(element))
            .reduce(Rect::union)
    }

    pub fn edit_geometry(
        &mut self,
        selection: &[Element],
        field: GeometryField,
        value: i32,
        aspect_locked: bool,
    ) -> Result<(), &'static str> {
        let originals = self.element_rects(selection);
        if originals.len() != selection.len() {
            return Err(tr!(SelectedItemMissing));
        }
        let bounds = originals
            .iter()
            .map(|&(_, rect)| rect)
            .reduce(Rect::union)
            .ok_or(tr!(SelectItemOrGroup))?;
        if field.value(bounds) == value {
            return Ok(());
        }
        let mut target = bounds;
        field.set(&mut target, value);
        if target.size.width < 1 || target.size.height < 1 {
            return Err(tr!(PositiveDimensions));
        }
        let screen = self.profile.size();
        let factor = field.scale_factor(bounds.size, value);
        if selection == [Element::Background] {
            if aspect_locked && let Some(factor) = factor {
                target.size = Size::new(
                    scaled(bounds.size.width, factor).max(1),
                    scaled(bounds.size.height, factor).max(1),
                );
            }
            if target.size.width > MAX_BACKGROUND_SIZE || target.size.height > MAX_BACKGROUND_SIZE {
                return Err(tr!(BackgroundLimit));
            }
            if target.clamped_background(screen) != target {
                return Err(tr!(BackgroundOutOfBounds));
            }
            self.set_rect(Element::Background, target);
            return Ok(());
        }
        if target.clamped(screen, Size::new(1, 1)) != target {
            return Err(tr!(SelectionOutOfBounds));
        }
        let Some(factor) = factor else {
            self.move_group(
                &originals,
                Point {
                    x: target.position.x - bounds.position.x,
                    y: target.position.y - bounds.position.y,
                },
            );
            return Ok(());
        };
        let (sx, sy) = if aspect_locked {
            (factor, factor)
        } else {
            (
                f64::from(target.size.width) / f64::from(bounds.size.width),
                f64::from(target.size.height) / f64::from(bounds.size.height),
            )
        };

        let planned = originals
            .into_iter()
            .map(|(element, original)| {
                let item = self.item(element).ok_or(tr!(SelectedItemMissing))?;
                let rect = original.scaled_from(bounds.position, sx, sy);
                let fitted = rect.clamped(screen, item.minimum_size());
                if fitted.size != rect.size {
                    if rect.size.width > screen.width || rect.size.height > screen.height {
                        return Err(tr!(SelectionOutOfBounds));
                    }
                    return Err(tr!(DimensionTooSmall));
                }
                if fitted.position != rect.position {
                    return Err(tr!(SelectionOutOfBounds));
                }
                Ok((element, rect))
            })
            .collect::<Result<Vec<_>, _>>()?;
        for (element, rect) in planned {
            self.set_rect(element, rect);
        }
        Ok(())
    }

    pub fn group_selection(&mut self, selection: &[Element]) -> Result<(), &'static str> {
        let selected: HashSet<_> = selection.iter().copied().collect();
        if selected.len() < 2 || !selected.iter().all(|&element| self.item(element).is_some()) {
            return Err(tr!(SelectTwoToGroup));
        }
        if self.is_single_group(selection) {
            return Ok(());
        }

        let previous_groups = self.selection_groups(selection);
        let group = self
            .available_group_ids()
            .next()
            .ok_or(tr!(TooManyGroups))?;
        self.unlocked_groups
            .retain(|group| !previous_groups.contains(group));
        if previous_groups.len() == 1
            && let Some(previous_group) = previous_groups.iter().next()
            && let Some(name) = self.group_names.remove(previous_group)
        {
            self.group_names.insert(group, name);
        }
        self.group_names
            .retain(|group, _| !previous_groups.contains(group));
        for item in &mut self.items {
            if selected.contains(&item.element())
                || item.group.is_some_and(|id| previous_groups.contains(&id))
            {
                item.group = Some(group);
            }
        }
        Ok(())
    }

    pub fn duplicate_selection(
        &mut self,
        selection: &[Element],
    ) -> Result<Vec<Element>, &'static str> {
        let selected: HashSet<_> = selection.iter().copied().collect();
        if selected.contains(&Element::Background) {
            return Err(tr!(CannotDuplicateBackground));
        }
        let source_groups: BTreeSet<_> = self
            .items
            .iter()
            .filter(|item| selected.contains(&item.element()))
            .filter_map(|item| item.group)
            .collect();
        let originals: Vec<_> = self
            .items
            .iter()
            .filter(|item| {
                selected.contains(&item.element())
                    || item
                        .group
                        .is_some_and(|group| source_groups.contains(&group))
            })
            .cloned()
            .collect();
        let bounds = originals
            .iter()
            .map(|item| item.rect)
            .reduce(Rect::union)
            .ok_or(tr!(SelectToDuplicate))?;
        let screen = self.profile.size();
        let offset = |before: i32, after: i32| {
            if after < 10 && before > after {
                -before.min(10)
            } else {
                after.min(10)
            }
        };
        let dx = offset(bounds.position.x, screen.width - bounds.right());
        let dy = offset(bounds.position.y, screen.height - bounds.bottom());

        let mut available = self.available_group_ids();
        let mut copied_groups = BTreeMap::new();
        for group in source_groups {
            let copy = available.next().ok_or(tr!(TooManyGroups))?;
            copied_groups.insert(group, copy);
        }
        for (&group, &copy) in &copied_groups {
            if self.unlocked_groups.contains(&group) {
                self.unlocked_groups.insert(copy);
            }
            if let Some(name) = self.group_names.get(&group).cloned() {
                self.group_names.insert(copy, name);
            }
        }

        let mut copies = Vec::with_capacity(originals.len());
        let mut reference = None;
        for mut item in originals {
            let original = item.element();
            item.group = item.group.map(|group| copied_groups[&group]);
            item.rect.position.x += dx;
            item.rect.position.y += dy;
            let copy = self.push_item(item);
            if selection.last() == Some(&original) {
                reference = Some(copy);
            } else {
                copies.push(copy);
            }
        }
        copies.extend(reference);
        Ok(copies)
    }

    fn available_group_ids(&self) -> impl Iterator<Item = i32> + use<> {
        let occupied: HashSet<_> = self.items.iter().filter_map(|item| item.group).collect();
        (1..=i32::MAX).filter(move |id| !occupied.contains(id))
    }

    pub fn ungroup_selection(&mut self, selection: &[Element]) {
        let groups = self.selection_groups(selection);
        self.unlocked_groups.retain(|group| !groups.contains(group));
        self.group_names.retain(|group, _| !groups.contains(group));
        for item in &mut self.items {
            if item.group.is_some_and(|id| groups.contains(&id)) {
                item.group = None;
            }
        }
    }

    fn selection_groups(&self, selection: &[Element]) -> HashSet<i32> {
        selection
            .iter()
            .filter_map(|&element| self.group_of(element))
            .collect()
    }

    pub fn remove(&mut self, element: Element) {
        if self.is_element_locked(element) {
            return;
        }
        match element {
            Element::Background => self.background = None,
            Element::Item(_) => {
                let Some(index) = self.items.iter().position(|item| item.element() == element)
                else {
                    return;
                };
                if let Some(group) = self.items.remove(index).group {
                    self.dissolve_small_group(group);
                }
            }
        }
    }

    fn dissolve_small_group(&mut self, group: i32) {
        let mut remaining = self
            .items
            .iter_mut()
            .filter(|item| item.group == Some(group));
        let first = remaining.next();
        if remaining.next().is_none() {
            if let Some(item) = first {
                item.group = None;
            }
            self.unlocked_groups.remove(&group);
            self.group_names.remove(&group);
        }
    }

    pub fn move_layer(&mut self, source: Layer, destination: LayerDrop) -> bool {
        let Some(first) = self.items.iter().find(|item| source.contains(item)) else {
            return false;
        };
        let (anchor, above, mut group) = match destination {
            LayerDrop::Above(target) | LayerDrop::Below(target) => {
                let group = match target {
                    Layer::Item(element) => self.group_of(element),
                    Layer::Group(_) => None,
                };
                (
                    Some(target),
                    matches!(destination, LayerDrop::Above(_)),
                    group,
                )
            }
            LayerDrop::OntoItem(element) => {
                if matches!(source, Layer::Group(_)) {
                    return false;
                }
                (Some(Layer::Item(element)), true, self.group_of(element))
            }
            LayerDrop::IntoGroup(group) => (Some(Layer::Group(group)), true, Some(group)),
            LayerDrop::Bottom => (None, false, None),
        };
        if anchor == Some(source) || (matches!(source, Layer::Group(_)) && group.is_some()) {
            return false;
        }
        let boundary = match anchor {
            Some(target) => {
                let Some(front) = self.items.iter().rposition(|item| target.contains(item)) else {
                    return false;
                };
                if above {
                    front + 1
                } else if matches!(target, Layer::Group(_)) {
                    // The tree places a group at its frontmost layer, even if an old stack splits it.
                    self.items[..front]
                        .iter()
                        .rposition(|item| !target.contains(item) && !source.contains(item))
                        .map_or(0, |index| index + 1)
                } else {
                    front
                }
            }
            None => 0,
        };
        // Old projects may have interleaved groups. Keep untouched layers in their original order.
        let insertion = self.items[..boundary]
            .iter()
            .filter(|item| !source.contains(item))
            .count();
        let old_group = first.group;
        if let LayerDrop::OntoItem(element) = destination
            && group.is_none()
        {
            let (Some(new_group), Some(target)) =
                (self.available_group_ids().next(), self.item_mut(element))
            else {
                return false;
            };
            target.group = Some(new_group);
            group = Some(new_group);
        }
        let mut moved: Vec<_> = self
            .items
            .extract_if(.., |item| source.contains(item))
            .collect();
        if matches!(source, Layer::Item(_)) {
            moved[0].group = group;
        }
        self.items.splice(insertion..insertion, moved);
        if let Layer::Item(_) = source
            && let Some(old_group) = old_group
            && Some(old_group) != group
        {
            self.dissolve_small_group(old_group);
        }
        true
    }

    pub fn set_shape_alpha(&mut self, element: Element, alpha: u8) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Content::Shape(_, style) = &mut item.content {
            style.alpha = alpha;
        }
        Ok(())
    }

    pub fn set_shape_corner_radius(
        &mut self,
        element: Element,
        corner_radius: i32,
    ) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Content::Shape(Shape::Square, style) = &mut item.content {
            style.corner_radius = corner_radius.clamp(0, MAX_CORNER_RADIUS);
        }
        Ok(())
    }

    pub fn set_backdrop_fill(&mut self, backdrop: BackdropFill) {
        self.backdrop = backdrop;
    }

    pub fn set_background_dim(&mut self, dim_opacity: u8) {
        if let Some(bg) = self.background.as_mut() {
            bg.dim_opacity = dim_opacity.min(MAX_DIM_OPACITY);
        }
    }

    pub fn set_background_blur(&mut self, blur_radius: u8) {
        if let Some(bg) = self.background.as_mut() {
            bg.blur_radius = blur_radius.min(MAX_BLUR_RADIUS);
        }
    }

    pub fn place_image(
        &mut self,
        asset: ImageAsset,
        center: Point,
        name: Option<String>,
    ) -> Element {
        let screen = self.profile.size();
        let iw = asset.pixbuf().width().max(1);
        let ih = asset.pixbuf().height().max(1);
        let max_w = (screen.width / 2).max(16);
        let max_h = (screen.height / 2).max(16);
        let scale = (f64::from(max_w) / f64::from(iw))
            .min(f64::from(max_h) / f64::from(ih))
            .min(1.0);
        let size = Size::new(
            (f64::from(iw) * scale).round().max(8.0) as i32,
            (f64::from(ih) * scale).round().max(8.0) as i32,
        );
        let rect = Rect::centered(center, size).clamped(screen, Size::new(8, 8));
        let mut item = Item::from_layer(
            Content::Image {
                asset,
                opacity: 255,
            },
            rect,
            DEFAULT_FOREGROUND,
            None,
        );
        item.aspect_locked = true;
        item.custom_name = name.filter(|n| valid_label(n));
        self.push_item(item)
    }

    pub fn load_image_layer(&mut self, path: &Path, center: Point) -> Result<Element, String> {
        if !path.is_file() {
            return Err(tr!(DropSupportedFile).into());
        }
        let (_, width, height) = Pixbuf::file_info(path)
            .filter(|(format, _, _)| {
                matches!(format.name().as_deref(), Some("png" | "jpeg" | "svg"))
            })
            .ok_or(tr!(UnreadableImage))?;
        let max_side = self
            .profile
            .size()
            .width
            .max(self.profile.size().height)
            .min(IMAGE_SIZE);
        let image = if width.max(height) <= max_side {
            Pixbuf::from_file(path)
        } else {
            Pixbuf::from_file_at_scale(path, max_side, max_side, true)
        }
        .map_err(|error| tr!(ReadImageError, error = error))?;
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| valid_label(s));
        Ok(self.place_image(ImageAsset::from_pixbuf(image), center, name))
    }

    pub fn set_image_opacity(&mut self, element: Element, opacity: u8) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Content::Image { opacity: current, .. } = &mut item.content {
            *current = opacity;
        }
        Ok(())
    }

    pub fn place_custom_metric(&mut self, sensor: CustomSensor, center: Point) -> Element {
        let size = match sensor.presentation {
            Presentation::Value => Size::new(152, 54),
            Presentation::Bar => Size::new(190, 46),
            Presentation::Radial => Size::new(112, 112),
            Presentation::History => Size::new(200, 72),
        };
        let screen = self.profile.size();
        let rect = Rect::centered(
            center,
            Size::new(size.width.min(screen.width), size.height.min(screen.height)),
        );
        self.insert(Content::CustomMetric(sensor), rect, DEFAULT_FOREGROUND)
    }

    pub fn set_custom_sensor_name(&mut self, element: Element, name: &str) -> Result<(), String> {
        let clean = name.trim();
        if !valid_label(clean) || clean == "INTERVAL" {
            return Err(tr!(LayerNameLength).into());
        }
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Content::CustomMetric(sensor) = &mut item.content {
            sensor.name = clean.to_owned();
        }
        Ok(())
    }

    pub fn set_custom_sensor_sample(
        &mut self,
        element: Element,
        sample: &str,
    ) -> Result<(), String> {
        let clean = sample.trim();
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Content::CustomMetric(sensor) = &mut item.content {
            sensor.sample = clean.to_owned();
        }
        Ok(())
    }

    pub fn set_custom_sensor_presentation(
        &mut self,
        element: Element,
        presentation: Presentation,
    ) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        if let Content::CustomMetric(sensor) = &mut item.content {
            sensor.presentation = presentation;
        }
        Ok(())
    }

    pub fn overlaps(&self) -> impl Iterator<Item = (&Item, &Item)> {
        self.items.iter().enumerate().flat_map(|(index, item)| {
            self.items[index + 1..]
                .iter()
                .filter(move |other| {
                    item.visible
                        && other.visible
                        && !matches!(item.content, Content::Shape(..) | Content::Image { .. })
                        && !matches!(other.content, Content::Shape(..) | Content::Image { .. })
                        && item.rect.intersects(other.rect)
                })
                .map(move |other| (item, other))
        })
    }

    #[cfg(test)]
    pub fn move_element(&mut self, element: Element, rect: Rect) -> Guides {
        self.move_element_with_grid(element, rect, None)
    }

    pub fn move_element_with_grid(
        &mut self,
        element: Element,
        mut rect: Rect,
        grid_step: Option<i32>,
    ) -> Guides {
        if self.is_element_locked(element) {
            return Guides::default();
        }
        let (extent, snap_to_items) = if element == Element::Background {
            (self.profile.size(), false)
        } else {
            (self.profile.visible_size(), true)
        };
        let others = || {
            self.items
                .iter()
                .filter(|item| snap_to_items && item.visible && item.element() != element)
                .map(|item| item.rect)
        };
        let (x, snap_x) = snap_axis(
            rect.position.x,
            rect.size.width,
            extent.width,
            others().flat_map(|other| anchors(other.position.x, other.size.width)),
            grid_step.filter(|_| element != Element::Background),
        );
        let (y, snap_y) = snap_axis(
            rect.position.y,
            rect.size.height,
            extent.height,
            others().flat_map(|other| anchors(other.position.y, other.size.height)),
            grid_step.filter(|_| element != Element::Background),
        );
        rect.position = Point { x, y };
        let adjusted = self.set_rect(element, rect);
        Guides {
            x: snap_x.filter(|_| adjusted.position.x == x),
            y: snap_y.filter(|_| adjusted.position.y == y),
        }
    }

    pub fn arrange(
        &mut self,
        selection: &[Element],
        operation: ObjectOperation,
    ) -> Result<(), &'static str> {
        let Some((reference, others @ [_, ..])) = selection.split_last() else {
            return Err(tr!(SelectMultiple));
        };
        let reference = self.item(*reference).ok_or(tr!(ReferenceMissing))?.rect;

        let screen = self.profile.size();
        let mut planned = Vec::with_capacity(others.len());
        for &element in others {
            let item = self.item(element).ok_or(tr!(SelectedItemMissing))?;
            let mut rect = item.rect;
            match operation {
                ObjectOperation::Horizontal(edge) => {
                    rect.position.x = reference.position.x + edge.offset(reference.size.width)
                        - edge.offset(rect.size.width);
                }
                ObjectOperation::Vertical(edge) => {
                    rect.position.y = reference.position.y + edge.offset(reference.size.height)
                        - edge.offset(rect.size.height);
                }
                ObjectOperation::SameWidth => rect.size.width = reference.size.width,
                ObjectOperation::SameHeight => rect.size.height = reference.size.height,
                ObjectOperation::SameSize => rect.size = reference.size,
            }
            let fitted = rect.clamped(screen, item.minimum_size());
            if fitted.size != rect.size {
                return Err(tr!(ReferenceTooSmall));
            }
            if matches!(
                operation,
                ObjectOperation::Horizontal(_) | ObjectOperation::Vertical(_)
            ) && fitted.position != rect.position
            {
                return Err(tr!(AlignmentOutOfBounds));
            }
            planned.push((element, fitted));
        }
        for (element, rect) in planned {
            self.set_rect(element, rect);
        }
        Ok(())
    }

    pub fn distribute(&mut self, selection: &[Element], axis: Axis) -> Result<(), &'static str> {
        if selection.len() < 3 {
            return Err(tr!(SelectThreeToDistribute));
        }
        let geometry = |rect: Rect| match axis {
            Axis::Horizontal => (rect.position.x, rect.size.width),
            Axis::Vertical => (rect.position.y, rect.size.height),
        };
        let mut ordered: Vec<_> = self
            .items
            .iter()
            .filter(|item| selection.contains(&item.element()))
            .map(|item| (item.element(), item.rect))
            .collect();
        if ordered.len() != selection.len() {
            return Err(tr!(SelectedItemMissing));
        }
        ordered.sort_by_key(|&(_, rect)| geometry(rect).0);
        let last_index = ordered.len() - 1;
        let (first_start, first_length) = geometry(ordered[0].1);
        let (last_start, last_length) = geometry(ordered[last_index].1);
        let mut free_space = last_start + last_length - first_start;
        for &(_, rect) in &ordered {
            free_space -= geometry(rect).1;
            if free_space < 0 {
                return Err(tr!(InsufficientDistributionSpace));
            }
        }

        let gap_count = last_index as i32;
        let mut packed_start = first_start + first_length;
        for (index, &(element, mut rect)) in ordered[1..last_index].iter().enumerate() {
            // Spread leftover pixels so consecutive gaps differ by at most one pixel.
            let start = packed_start + free_space * (index as i32 + 1) / gap_count;
            packed_start += geometry(rect).1;
            match axis {
                Axis::Horizontal => rect.position.x = start,
                Axis::Vertical => rect.position.y = start,
            }
            self.set_rect(element, rect);
        }
        Ok(())
    }

    pub fn move_group(&mut self, originals: &[(Element, Rect)], mut delta: Point) {
        if originals
            .iter()
            .any(|&(element, _)| self.is_element_locked(element))
        {
            return;
        }
        if let &[(Element::Background, mut rect)] = originals {
            rect.position.x = rect.position.x.saturating_add(delta.x);
            rect.position.y = rect.position.y.saturating_add(delta.y);
            self.set_rect(Element::Background, rect);
            return;
        }
        let Some(bounds) = originals.iter().map(|&(_, rect)| rect).reduce(Rect::union) else {
            return;
        };
        let screen = self.profile.size();
        delta.x = delta
            .x
            .clamp(-bounds.position.x, screen.width - bounds.right());
        delta.y = delta
            .y
            .clamp(-bounds.position.y, screen.height - bounds.bottom());
        for &(element, mut rect) in originals {
            rect.position.x += delta.x;
            rect.position.y += delta.y;
            self.set_rect(element, rect);
        }
    }

    pub fn resize_group(
        &mut self,
        bounds: Rect,
        originals: &[(Element, Rect)],
        delta: Point,
        aspect_locked: bool,
    ) {
        if originals
            .iter()
            .any(|&(element, _)| self.is_element_locked(element))
        {
            return;
        }
        let anchor = bounds.position;
        let screen = self.profile.size();
        let width = f64::from(bounds.size.width);
        let height = f64::from(bounds.size.height);
        let max_x = f64::from(screen.width - anchor.x) / width;
        let max_y = f64::from(screen.height - anchor.y) / height;
        let (min_x, min_y) = originals
            .iter()
            .filter_map(|&(element, rect)| {
                self.item(element)
                    .map(|item| (item.minimum_size(), rect.size))
            })
            .fold((0.0_f64, 0.0_f64), |(min_x, min_y), (minimum, size)| {
                (
                    min_x.max(f64::from(minimum.width) / f64::from(size.width)),
                    min_y.max(f64::from(minimum.height) / f64::from(size.height)),
                )
            });
        let (sx, sy) = if aspect_locked {
            let factor = corner_scale(bounds.size, delta).clamp(min_x.max(min_y), max_x.min(max_y));
            (factor, factor)
        } else {
            (
                (1.0 + f64::from(delta.x) / width).clamp(min_x, max_x),
                (1.0 + f64::from(delta.y) / height).clamp(min_y, max_y),
            )
        };
        for &(element, rect) in originals {
            self.set_rect(element, rect.scaled_from(anchor, sx, sy));
        }
    }

    pub fn resize_element(
        &mut self,
        element: Element,
        original: Rect,
        delta: Point,
        aspect_locked: bool,
    ) {
        if self.is_element_locked(element) {
            return;
        }
        if element != Element::Background {
            self.resize_group(original, &[(element, original)], delta, aspect_locked);
            return;
        }
        let mut rect = original;
        if aspect_locked {
            let largest = f64::from(original.size.width.max(original.size.height));
            let factor = corner_scale(original.size, delta)
                .clamp(12.0 / largest, f64::from(MAX_BACKGROUND_SIZE) / largest);
            rect.size = Size::new(
                scaled(original.size.width, factor).max(1),
                scaled(original.size.height, factor).max(1),
            );
        } else {
            rect.size = Size::new(
                rect.size
                    .width
                    .saturating_add(delta.x)
                    .clamp(1, MAX_BACKGROUND_SIZE),
                rect.size
                    .height
                    .saturating_add(delta.y)
                    .clamp(1, MAX_BACKGROUND_SIZE),
            );
        }
        self.set_rect(element, rect);
    }

    fn set_rect(&mut self, element: Element, rect: Rect) -> Rect {
        let screen = self.profile.size();
        match element {
            Element::Background => {
                let rect = rect.clamped_background(screen);
                if let Some(background) = self.background.as_mut() {
                    background.rect = rect;
                }
                rect
            }
            Element::Item(_) => {
                if let Some(item) = self.item_mut(element) {
                    item.rect = rect.clamped(screen, item.minimum_size());
                    return item.rect;
                }
                rect
            }
        }
    }
}

fn corner_scale(size: Size, delta: Point) -> f64 {
    let width = f64::from(size.width);
    let height = f64::from(size.height);
    1.0 + (width * f64::from(delta.x) + height * f64::from(delta.y))
        / (width * width + height * height)
}

fn scaled(value: i32, ratio: f64) -> i32 {
    (f64::from(value) * ratio).round() as i32
}

fn fit_ratio(image: Size, screen: Size) -> f64 {
    (f64::from(screen.width) / f64::from(image.width))
        .min(f64::from(screen.height) / f64::from(image.height))
}

pub(crate) fn sanitize_author(text: &str) -> Option<String> {
    let cleaned: String = text
        .trim()
        .chars()
        .filter(|&c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .take(120)
        .collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub(crate) fn valid_label(text: &str) -> bool {
    !text.trim().is_empty()
        && text.chars().count() <= 80
        && !text.chars().any(|character| {
            character.is_control()
                || (character.is_whitespace() && character != ' ')
                || matches!(character, '\u{fffe}' | '\u{ffff}')
        })
}

fn normalize_label(text: &str) -> Option<String> {
    if text
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{fffe}' | '\u{ffff}'))
    {
        return None;
    }
    let normalized: String = text
        .chars()
        .map(|ch| if ch.is_whitespace() { ' ' } else { ch })
        .collect();
    valid_label(&normalized).then_some(normalized)
}

pub fn valid_font_path(value: &str) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= 128
        && !value.starts_with('/')
        && !value.contains("..")
        && !value.chars().any(|ch| {
            ch.is_control()
                || matches!(
                    ch,
                    '\\' | '\'' | '"' | ':' | '#' | '\u{2028}' | '\u{2029}' | '\u{fffe}' | '\u{ffff}'
                )
        })
}

pub fn valid_date_format(value: &str) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= 128
        && !value.chars().any(|ch| {
            ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{fffe}' | '\u{ffff}')
        })
}

fn anchors(position: i32, length: i32) -> [i32; 3] {
    [position, position + length / 2, position + length]
}

fn snap_axis(
    position: i32,
    length: i32,
    extent: i32,
    others: impl Iterator<Item = i32>,
    grid_step: Option<i32>,
) -> (i32, Option<i32>) {
    let offsets = [0, length / 2, length];
    let best_guide = anchors(0, extent)
        .into_iter()
        .chain(others)
        .flat_map(|guide| offsets.map(|offset| (guide - offset, guide)))
        .filter(|(candidate, _)| (candidate - position).abs() <= 5)
        .min_by_key(|(candidate, _)| (candidate - position).abs());
    let best_grid = grid_step.filter(|&step| step > 0).and_then(|step| {
        [0, length]
            .into_iter()
            .map(|offset| {
                let edge = position + offset;
                let snapped = (f64::from(edge) / f64::from(step)).round() as i32 * step;
                (snapped - offset, snapped)
            })
            .filter(|(candidate, _)| (candidate - position).abs() <= 5)
            .min_by_key(|(candidate, _)| (candidate - position).abs())
    });
    match (best_guide, best_grid) {
        (Some(g), Some(gr)) if (gr.0 - position).abs() < (g.0 - position).abs() => {
            (gr.0, Some(gr.1))
        }
        (Some(g), _) => (g.0, Some(g.1)),
        (None, Some(gr)) => (gr.0, Some(gr.1)),
        (None, None) => (position, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_snaps_and_resize_respects_the_screen() {
        let mut theme = Theme::default();
        let cpu = theme.place_metric(Metric::Cpu, Point { x: 200, y: 120 });
        let original = Rect::new(4, 3, 152, 54);
        let guides = theme.move_element(cpu, original);
        let snapped = theme.rect(cpu).unwrap();
        assert_eq!(snapped.position, Point::default());
        assert_eq!((guides.x, guides.y), (Some(0), Some(0)));

        theme.resize_element(cpu, snapped, Point { x: 600, y: 900 }, false);
        assert_eq!(theme.rect(cpu).unwrap().size, Size::new(320, 480));
        theme.change_profile(Profile::from_display("5", "landscape").unwrap());
        assert_eq!(theme.rect(cpu), Some(Rect::new(0, 0, 800, 480)));
    }

    #[test]
    fn layering_reorders_items_without_changing_their_positions() {
        let mut theme = Theme::default();
        let cpu = theme.place_metric(Metric::Cpu, Point { x: 100, y: 60 });
        let ram = theme.place_metric(Metric::Ram, Point { x: 100, y: 180 });
        let position = theme.rect(cpu);
        assert!(theme.move_layer(Layer::Item(cpu), LayerDrop::Above(Layer::Item(ram))));
        assert_eq!(theme.items.last().unwrap().element(), cpu);
        assert_eq!(theme.rect(cpu), position);
    }

    #[test]
    fn moving_layers_between_groups_updates_membership_and_order() {
        let mut theme = Theme::default();
        let [a, b, c, d, e] =
            ["A", "B", "C", "D", "E"].map(|name| theme.place_label(name.into(), Point::default()));
        theme.group_selection(&[a, b]).unwrap();
        theme.group_selection(&[c, d]).unwrap();
        let (source, target) = (theme.group_of(a).unwrap(), theme.group_of(c).unwrap());
        theme.set_aspect_lock(&[a, b], false);
        theme.set_aspect_lock(&[c, d], false);
        let order = |theme: &Theme| theme.items.iter().map(Item::element).collect::<Vec<_>>();
        let geometry = theme.element_rects(&[a, b, c, d, e]);

        assert!(!theme.move_layer(Layer::Group(source), LayerDrop::IntoGroup(target)));
        assert!(theme.move_layer(Layer::Item(b), LayerDrop::IntoGroup(target)));
        assert_eq!(order(&theme), [a, c, d, b, e]);
        assert_eq!(theme.group_of(a), None);
        assert_eq!(theme.group_of(b), Some(target));
        assert_eq!(theme.unlocked_groups().collect::<Vec<_>>(), [target]);

        assert!(theme.move_layer(Layer::Item(b), LayerDrop::Below(Layer::Item(c))));
        assert_eq!(order(&theme), [a, b, c, d, e]);
        assert_eq!(theme.group_of(b), Some(target));

        assert!(theme.move_layer(Layer::Item(b), LayerDrop::Bottom));
        assert_eq!(theme.group_of(b), None);
        assert!(theme.move_layer(Layer::Group(target), LayerDrop::Above(Layer::Item(e))));
        assert_eq!(order(&theme), [b, a, e, c, d]);
        assert_eq!(theme.element_rects(&[a, b, c, d, e]), geometry);
        assert_eq!(theme.aspect_lock(&[c, d]), Some(false));
    }

    #[test]
    fn dropping_onto_an_item_groups_both_layers_or_joins_the_target_group() {
        let mut theme = Theme::default();
        let [a, b, c, d] =
            ["A", "B", "C", "D"].map(|name| theme.place_label(name.into(), Point::default()));
        theme.group_selection(&[c, d]).unwrap();
        let existing = theme.group_of(c).unwrap();
        let geometry = theme.element_rects(&[a, b, c, d]);

        assert!(theme.move_layer(Layer::Item(a), LayerDrop::OntoItem(b)));
        let created = theme.group_of(b).unwrap();
        assert_ne!(created, existing);
        assert_eq!(theme.group_of(a), Some(created));
        assert_eq!(
            theme.items.iter().map(Item::element).collect::<Vec<_>>(),
            [b, a, c, d]
        );

        assert!(theme.move_layer(Layer::Item(a), LayerDrop::OntoItem(c)));
        assert_eq!(theme.group_of(a), Some(existing));
        assert_eq!(theme.group_of(d), Some(existing));
        assert_eq!(theme.group_of(b), None);
        assert_eq!(
            theme.items.iter().map(Item::element).collect::<Vec<_>>(),
            [b, c, a, d]
        );
        assert_eq!(theme.element_rects(&[a, b, c, d]), geometry);
        assert!(!theme.move_layer(Layer::Item(c), LayerDrop::OntoItem(c)));
    }

    #[test]
    fn group_names_survive_duplication_and_do_not_leak_into_reused_groups() {
        let mut theme = Theme::default();
        let a = theme.place_label("A".into(), Point::default());
        let b = theme.place_label("B".into(), Point::default());
        theme.group_selection(&[a, b]).unwrap();
        let group = theme.group_of(a).unwrap();
        theme
            .rename_layer(Layer::Group(group), "  Ventilation  ")
            .unwrap();
        assert!(theme.rename_layer(Layer::Group(group), "  ").is_err());
        let copies = theme.duplicate_selection(&[a, b]).unwrap();
        let copied_group = theme.group_of(copies[0]).unwrap();
        assert_eq!(theme.group_name(group), "Ventilation");
        assert_eq!(theme.group_name(copied_group), "Ventilation");

        assert!(theme.move_layer(Layer::Item(a), LayerDrop::Bottom));
        theme.group_selection(&[a, b]).unwrap();
        assert_eq!(theme.group_of(a), Some(group));
        assert_eq!(theme.group_name(group), tr!(GroupId, group = group));
        assert_eq!(theme.group_name(copied_group), "Ventilation");
    }

    #[test]
    fn dropping_below_an_interleaved_group_follows_the_tree_order() {
        let mut theme = Theme::default();
        let [a, b, c, d] =
            ["A", "B", "C", "D"].map(|name| theme.place_label(name.into(), Point::default()));
        theme.group_selection(&[a, c]).unwrap();
        let group = Layer::Group(theme.group_of(a).unwrap());

        assert!(theme.move_layer(Layer::Item(d), LayerDrop::Below(group)));
        assert_eq!(
            theme.items.iter().map(Item::element).collect::<Vec<_>>(),
            [a, b, d, c]
        );
        assert_eq!(theme.group_of(d), None);
    }

    #[test]
    fn arrangement_matches_the_last_selected_objects_edges_and_centers() {
        use Edge::{Center, End, Start};
        use ObjectOperation::{Horizontal, Vertical};

        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        let reference = theme.place_metric(Metric::Cpu, Point::default());
        let reference_rect = Rect::new(120, 150, 100, 54);
        theme.set_rect(reference, reference_rect);
        for (operation, x, y) in [
            (Horizontal(Start), 120, 40),
            (Horizontal(Center), 140, 40),
            (Horizontal(End), 160, 40),
            (Vertical(Start), 30, 150),
            (Vertical(Center), 30, 162),
            (Vertical(End), 30, 174),
        ] {
            theme.set_rect(label, Rect::new(30, 40, 60, 30));
            theme.arrange(&[label, reference], operation).unwrap();
            assert_eq!(theme.rect(label), Some(Rect::new(x, y, 60, 30)));
            assert_eq!(theme.rect(reference), Some(reference_rect));
        }
    }

    #[test]
    fn copying_dimensions_preserves_size_even_next_to_the_edge() {
        use ObjectOperation::{SameHeight, SameSize, SameWidth};

        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        let reference = theme.place_metric(Metric::Cpu, Point::default());
        let reference_rect = Rect::new(120, 150, 100, 54);
        theme.set_rect(reference, reference_rect);
        for (operation, expected) in [
            (SameWidth, Rect::new(220, 445, 100, 30)),
            (SameHeight, Rect::new(260, 426, 60, 54)),
            (SameSize, Rect::new(220, 426, 100, 54)),
        ] {
            theme.set_rect(label, Rect::new(260, 445, 60, 30));
            theme.arrange(&[label, reference], operation).unwrap();
            assert_eq!(theme.rect(label), Some(expected));
            assert_eq!(theme.rect(reference), Some(reference_rect));
        }
    }

    #[test]
    fn invalid_arrangement_leaves_the_entire_selection_unchanged() {
        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        let metric = theme.place_metric(Metric::Cpu, Point::default());
        let reference = theme.place_label("CPU".into(), Point::default());
        let reference_rect = Rect::new(290, 80, 30, 25);
        theme.set_rect(reference, reference_rect);
        let before = [label, metric, reference].map(|element| theme.rect(element));
        for operation in [
            ObjectOperation::SameSize,
            ObjectOperation::Horizontal(Edge::Start),
        ] {
            assert!(
                theme
                    .arrange(&[label, metric, reference], operation)
                    .is_err()
            );
            assert_eq!(
                [label, metric, reference].map(|element| theme.rect(element)),
                before
            );
        }
    }

    #[test]
    fn distribution_spaces_the_edges_of_differently_sized_objects_on_either_axis() {
        let mut theme = Theme::default();
        let items =
            ["A", "B", "C", "D"].map(|text| theme.place_label(text.into(), Point::default()));
        let originals = [
            Rect::new(10, 20, 30, 18),
            Rect::new(65, 50, 45, 20),
            Rect::new(88, 105, 24, 27),
            Rect::new(201, 218, 40, 31),
        ];
        let [first, second, third, last] = items;
        let selection = [third, first, last, second];
        for (axis, second_rect, third_rect) in [
            (
                Axis::Horizontal,
                Rect::new(70, 50, 45, 20),
                Rect::new(146, 105, 24, 27),
            ),
            (
                Axis::Vertical,
                Rect::new(65, 82, 45, 20),
                Rect::new(88, 146, 24, 27),
            ),
        ] {
            for (element, rect) in items.into_iter().zip(originals) {
                theme.set_rect(element, rect);
            }
            theme.distribute(&selection, axis).unwrap();
            assert_eq!(
                items.map(|element| theme.rect(element)),
                [
                    Some(originals[0]),
                    Some(second_rect),
                    Some(third_rect),
                    Some(originals[3]),
                ]
            );
        }
    }

    #[test]
    fn distribution_leaves_objects_unchanged_when_there_are_too_few_or_they_cannot_fit() {
        let mut theme = Theme::default();
        let items = ["A", "B", "C"].map(|text| theme.place_label(text.into(), Point::default()));
        let originals = [
            Rect::new(10, 20, 30, 18),
            Rect::new(25, 50, 55, 20),
            Rect::new(48, 105, 31, 27),
        ];
        for (element, rect) in items.into_iter().zip(originals) {
            theme.set_rect(element, rect);
        }
        for selection in [&items[..2], &items[..]] {
            assert!(theme.distribute(selection, Axis::Horizontal).is_err());
            assert_eq!(
                items.map(|element| theme.rect(element)),
                originals.map(Some)
            );
        }
    }

    #[test]
    fn group_movement_clamps_a_shared_offset_at_the_screen_edges() {
        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        let metric = theme.place_metric(Metric::Cpu, Point::default());
        let originals = [
            (label, Rect::new(30, 40, 60, 30)),
            (metric, Rect::new(120, 150, 100, 54)),
        ];
        for (element, rect) in originals {
            theme.set_rect(element, rect);
        }
        theme.move_group(&originals, Point { x: 200, y: -70 });
        assert_eq!(theme.rect(label), Some(Rect::new(130, 0, 60, 30)));
        assert_eq!(theme.rect(metric), Some(Rect::new(220, 110, 100, 54)));
        theme.move_group(&originals, Point::default());
        for (element, rect) in originals {
            assert_eq!(theme.rect(element), Some(rect));
        }
    }

    #[test]
    fn duplicating_at_the_edge_moves_the_whole_group_inwards() {
        let mut theme = Theme::default();
        let a = theme.place_label("A".into(), Point::default());
        let b = theme.place_label("B".into(), Point::default());
        theme.set_rect(a, Rect::new(240, 400, 40, 26));
        theme.set_rect(b, Rect::new(267, 438, 53, 42));
        theme.group_selection(&[a, b]).unwrap();

        let copies = theme.duplicate_selection(&[a, b]).unwrap();
        assert!(theme.is_single_group(&copies));
        assert_ne!(theme.group_of(a), theme.group_of(copies[0]));
        assert_eq!(theme.rect(copies[0]), Some(Rect::new(230, 390, 40, 26)));
        assert_eq!(theme.rect(copies[1]), Some(Rect::new(257, 428, 53, 42)));
        assert_eq!(theme.rect(a), Some(Rect::new(240, 400, 40, 26)));
        assert_eq!(theme.rect(b), Some(Rect::new(267, 438, 53, 42)));
    }

    #[test]
    fn a_background_larger_than_the_screen_can_move_in_pixel_steps() {
        let original = Rect::new(-20, 40, 440, 300);
        let mut theme = Theme {
            background: Some(Background::new(
                Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 440, 300).unwrap(),
                original,
            )),
            ..Theme::default()
        };
        let background = Element::Background;
        theme.move_group(&[(background, original)], Point { x: -1, y: 10 });
        assert_eq!(theme.rect(background), Some(Rect::new(-21, 50, 440, 300)));
    }

    #[test]
    fn numeric_geometry_sets_exact_pixel_positions_and_independent_dimensions() {
        use GeometryField::{Height, Width, X, Y};

        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        theme.set_rect(label, Rect::new(30, 40, 60, 30));

        for (field, value) in [(X, 3), (Y, 4), (Width, 81), (Height, 37)] {
            theme.edit_geometry(&[label], field, value, false).unwrap();
        }
        assert_eq!(theme.rect(label), Some(Rect::new(3, 4, 81, 37)));
        assert!(theme.edit_geometry(&[label], Width, 1, false).is_err());
        assert!(theme.edit_geometry(&[label], X, i32::MAX, false).is_err());
        assert_eq!(theme.rect(label), Some(Rect::new(3, 4, 81, 37)));
    }

    #[test]
    fn numeric_group_geometry_preserves_spacing_and_scales_proportionally() {
        use GeometryField::{Height, Width, X, Y};

        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        let metric = theme.place_metric(Metric::Cpu, Point::default());
        theme.set_rect(label, Rect::new(30, 40, 60, 30));
        theme.set_rect(metric, Rect::new(120, 150, 100, 54));
        let group = [label, metric];
        theme.group_selection(&group).unwrap();

        for (field, value) in [(X, 25), (Y, 65), (Width, 285)] {
            theme.edit_geometry(&group, field, value, true).unwrap();
        }
        assert_eq!(theme.rect(label), Some(Rect::new(25, 65, 90, 45)));
        assert_eq!(theme.rect(metric), Some(Rect::new(160, 230, 150, 81)));
        assert_eq!(
            theme.selection_bounds(&group),
            Some(Rect::new(25, 65, 285, 246))
        );

        theme.edit_geometry(&group, Height, 164, true).unwrap();
        assert_eq!(theme.rect(label), Some(Rect::new(25, 65, 60, 30)));
        assert_eq!(theme.rect(metric), Some(Rect::new(115, 175, 100, 54)));
        let before = theme.element_rects(&group);
        assert!(theme.edit_geometry(&group, Width, 40, true).is_err());
        assert!(theme.edit_geometry(&group, Height, 300, true).is_err());
        assert_eq!(theme.element_rects(&group), before);
        assert!(theme.is_single_group(&group));
    }

    #[test]
    fn unlocked_groups_scale_only_the_axes_that_change() {
        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        let metric = theme.place_metric(Metric::Cpu, Point::default());
        theme.set_rect(label, Rect::new(20, 30, 48, 28));
        theme.set_rect(metric, Rect::new(100, 90, 112, 40));
        let group = [label, metric];
        theme.group_selection(&group).unwrap();
        theme.set_aspect_lock(&group, false);

        theme
            .edit_geometry(&group, GeometryField::Width, 288, false)
            .unwrap();
        assert_eq!(theme.rect(label), Some(Rect::new(20, 30, 72, 28)));
        assert_eq!(theme.rect(metric), Some(Rect::new(140, 90, 168, 40)));
        let bounds = theme.selected_group_bounds(&group).unwrap();
        theme.resize_group(
            bounds,
            &theme.element_rects(&group),
            Point { x: -96, y: 50 },
            false,
        );
        assert_eq!(theme.rect(label), Some(Rect::new(20, 30, 48, 42)));
        assert_eq!(theme.rect(metric), Some(Rect::new(100, 120, 112, 60)));
    }

    #[test]
    fn locked_single_objects_scale_in_both_the_inspector_and_on_the_canvas() {
        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        let original = Rect::new(20, 30, 60, 30);
        theme.set_rect(label, original);

        theme
            .edit_geometry(&[label], GeometryField::Height, 45, true)
            .unwrap();
        assert_eq!(theme.rect(label), Some(Rect::new(20, 30, 90, 45)));
        theme.resize_element(label, original, Point { x: 30, y: 0 }, true);
        assert_eq!(theme.rect(label), Some(Rect::new(20, 30, 84, 42)));
    }

    #[test]
    fn numeric_background_geometry_keeps_its_aspect_and_allows_negative_positions() {
        let background = Element::Background;
        let mut theme = Theme {
            background: Some(Background::new(
                Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 100, 60).unwrap(),
                Rect::new(-10, 12, 100, 60),
            )),
            ..Theme::default()
        };
        theme
            .edit_geometry(&[background], GeometryField::Width, 150, true)
            .unwrap();
        theme
            .edit_geometry(&[background], GeometryField::X, -24, true)
            .unwrap();
        let expected = Some(Rect::new(-24, 12, 150, 90));
        assert_eq!(theme.rect(background), expected);
        assert!(
            theme
                .edit_geometry(&[background], GeometryField::X, i32::MIN, true)
                .is_err()
        );
        assert!(
            theme
                .edit_geometry(
                    &[background],
                    GeometryField::Height,
                    MAX_BACKGROUND_SIZE,
                    true
                )
                .is_err()
        );
        assert_eq!(theme.rect(background), expected);
    }

    #[test]
    fn resizing_scales_group_members_and_offsets_from_the_top_left() {
        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        let metric = theme.place_metric(Metric::Cpu, Point::default());
        let originals = [
            (label, Rect::new(30, 40, 60, 30)),
            (metric, Rect::new(120, 150, 100, 54)),
        ];
        for (element, rect) in originals {
            theme.set_rect(element, rect);
        }
        assert_eq!(theme.selected_group_bounds(&[label, metric]), None);
        theme.group_selection(&[label, metric]).unwrap();
        let bounds = theme.selected_group_bounds(&[label, metric]).unwrap();
        assert_eq!(bounds, Rect::new(30, 40, 190, 164));

        theme.resize_group(bounds, &originals, Point { x: 95, y: 82 }, true);
        assert_eq!(theme.rect(label), Some(Rect::new(30, 40, 90, 45)));
        assert_eq!(theme.rect(metric), Some(Rect::new(165, 205, 150, 81)));

        theme.resize_group(bounds, &originals, Point::default(), true);
        for (element, rect) in originals {
            assert_eq!(theme.rect(element), Some(rect));
        }
    }

    #[test]
    fn resizing_clamps_the_group_to_member_minimums_and_screen_edges() {
        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point::default());
        let metric = theme.place_metric(Metric::Cpu, Point::default());
        let selection = [label, metric];
        let originals = [
            (label, Rect::new(20, 30, 48, 28)),
            (metric, Rect::new(100, 90, 112, 40)),
        ];
        for (element, rect) in originals {
            theme.set_rect(element, rect);
        }
        theme.group_selection(&selection).unwrap();
        let bounds = theme.selected_group_bounds(&selection).unwrap();

        theme.resize_group(bounds, &originals, Point { x: -250, y: -200 }, true);
        assert_eq!(theme.rect(label), Some(Rect::new(20, 30, 24, 14)));
        assert_eq!(theme.rect(metric), Some(Rect::new(60, 60, 56, 20)));

        theme.resize_group(bounds, &originals, Point { x: 600, y: 500 }, true);
        assert_eq!(theme.rect(label), Some(Rect::new(20, 30, 75, 44)));
        assert_eq!(theme.rect(metric), Some(Rect::new(145, 124, 175, 62)));
        assert_eq!(
            theme.selected_group_bounds(&selection).unwrap().right(),
            320
        );
    }

    #[test]
    fn merging_groups_and_removing_a_member_keeps_valid_membership() {
        let mut theme = Theme::default();
        let [a, b, c, d] =
            ["A", "B", "C", "D"].map(|name| theme.place_label(name.into(), Point::default()));
        theme.group_selection(&[a, b]).unwrap();
        theme.group_selection(&[c, d]).unwrap();
        assert_ne!(theme.group_of(a), theme.group_of(c));
        theme.group_selection(&[b, d]).unwrap();
        assert_eq!(theme.selection_unit(b), vec![a, c, d, b]);
        theme.remove(c);
        theme.remove(d);
        assert_eq!(theme.selection_unit(a), vec![b, a]);
        theme.remove(b);
        assert_eq!(theme.group_of(a), None);
        assert_eq!(theme.selection_unit(a), vec![a]);
    }

    #[test]
    fn placing_an_existing_metric_moves_its_group_as_one_unit() {
        let mut theme = Theme::default();
        let cpu = theme.place_metric(Metric::Cpu, Point { x: 100, y: 80 });
        let label = theme.place_label("Titre".into(), Point { x: 100, y: 175 });
        theme.group_selection(&[cpu, label]).unwrap();
        let moved_to = Point { x: 150, y: 105 };
        assert_eq!(theme.place_metric(Metric::Cpu, moved_to), cpu);
        assert_eq!(theme.rect(cpu).unwrap().center(), moved_to);
        assert_eq!(
            theme.rect(label).unwrap().center(),
            Point { x: 150, y: 200 }
        );
    }

    #[test]
    fn changing_between_profiles_of_equal_resolution_keeps_the_new_identity() {
        let mut theme = Theme::default();
        let landscape_88 = Profile::from_display("8.8", "landscape").unwrap();
        let landscape_92 = Profile::from_display("9.2", "landscape").unwrap();
        theme.change_profile(landscape_88);
        let label = theme.place_label("Titre".into(), Point { x: 900, y: 120 });
        let original = theme.rect(label);
        theme.change_profile(landscape_92);
        assert_eq!(theme.profile, landscape_92);
        assert_eq!(theme.rect(label), original);
        assert_eq!(theme.profile.visible_size(), Size::new(1920, 462));
        assert_eq!(
            Profile::from_display("9.2", "portrait")
                .unwrap()
                .visible_size(),
            Size::new(462, 1920)
        );

        let portrait_28 = Profile::from_display("2.8", "portrait").unwrap();
        let landscape_28 = Profile::from_display("2.8", "landscape").unwrap();
        theme.change_profile(portrait_28);
        let original = theme.rect(label);
        theme.change_profile(landscape_28);
        assert_eq!(theme.profile, landscape_28);
        assert_eq!(theme.rect(label), original);
    }

    #[test]
    fn switching_aspect_ratio_refits_the_background_without_shrinking_on_roundtrips() {
        let image = Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 320, 480).unwrap();
        let mut theme = Theme {
            background: Some(Background::new(image, Rect::new(0, 0, 320, 480))),
            ..Theme::default()
        };
        for _ in 0..3 {
            theme.change_profile(Profile::from_display("3.5", "landscape").unwrap());
            assert_eq!(
                theme.rect(Element::Background),
                Some(Rect::new(134, 0, 213, 320))
            );
            theme.change_profile(Profile::default());
            assert_eq!(
                theme.rect(Element::Background),
                Some(Rect::new(0, 0, 320, 480))
            );
        }
    }

    #[test]
    fn group_elements_returns_all_members_and_removing_them_clears_group_metadata() {
        let mut theme = Theme::default();
        let a = theme.place_label("A".into(), Point { x: 40, y: 40 });
        let b = theme.place_label("B".into(), Point { x: 140, y: 40 });
        let c = theme.place_label("C".into(), Point { x: 40, y: 120 });
        theme.group_selection(&[a, b]).unwrap();
        let group = theme.group_of(a).unwrap();
        theme.rename_layer(Layer::Group(group), "Header").unwrap();
        theme.set_aspect_lock(&[a, b], false);

        assert_eq!(theme.group_elements(group), vec![a, b]);
        assert!(theme.group_elements(group + 1).is_empty());

        for element in theme.group_elements(group) {
            theme.remove(element);
        }
        assert_eq!(theme.items.len(), 1);
        assert_eq!(theme.items[0].element(), c);
        assert!(theme.unlocked_groups().next().is_none());
        assert!(theme.named_groups().next().is_none());
    }

    #[test]
    fn moving_background_snaps_to_screen_but_not_foreground_items() {
        let image = Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, 320, 480).unwrap();
        let mut theme = Theme {
            background: Some(Background::new(image, Rect::new(0, 0, 320, 480))),
            ..Theme::default()
        };
        let label = theme.place_label("Titre".into(), Point { x: 120, y: 120 });
        let item_x = theme.rect(label).unwrap().position.x;

        // Moving background near the foreground item edge must not snap to it.
        let guides = theme.move_element(Element::Background, Rect::new(item_x - 3, 20, 320, 480));
        assert_eq!(guides.x, None);
        assert_eq!(theme.rect(Element::Background).unwrap().position.x, item_x - 3);

        // Moving background near screen edge still snaps to the screen.
        let guides = theme.move_element(Element::Background, Rect::new(3, -2, 320, 480));
        assert_eq!((guides.x, guides.y), (Some(0), Some(0)));
        assert_eq!(
            theme.rect(Element::Background).unwrap().position,
            Point::default()
        );
    }

    #[test]
    fn screen_9_2_snaps_to_visible_bounds_and_visibility_checks_9_2_and_circular() {
        let mut theme = Theme::default();
        let p92 = Profile::from_display("9.2", "landscape").unwrap();
        theme.change_profile(p92);
        assert!(!p92.is_visible(Rect::new(100, 430, 80, 40)));
        assert!(p92.is_visible(Rect::new(100, 422, 80, 40)));

        let label = theme.place_label("Bas".into(), Point { x: 200, y: 300 });
        let rect = theme.rect(label).unwrap();
        let guides = theme.move_element(
            label,
            Rect::new(rect.position.x, 462 - rect.size.height + 3, rect.size.width, rect.size.height),
        );
        assert_eq!(guides.y, Some(462));
        assert_eq!(theme.rect(label).unwrap().bottom(), 462);

        let round = Profile::from_display("2.1", "portrait").unwrap();
        assert!(round.is_visible(Rect::new(200, 200, 80, 80)));
        assert!(!round.is_visible(Rect::new(0, 0, 40, 40)));
    }

    #[test]
    fn labels_and_layer_names_normalize_unicode_spaces_and_reject_controls() {
        let mut theme = Theme::default();
        let label = theme.place_label("Temp".into(), Point { x: 100, y: 100 });
        theme.set_label_text(label, "CPU\u{202f}:\u{00a0}42°C").unwrap();
        assert_eq!(theme.item(label).unwrap().name(), "CPU : 42°C");
        assert!(theme.set_label_text(label, "bad\ntext").is_err());

        theme
            .rename_layer(Layer::Item(label), "  Temp\u{00a0}CPU\u{202f}!  ")
            .unwrap();
        assert_eq!(
            theme.layer_name(Layer::Item(label)).as_deref(),
            Some("Temp CPU !")
        );
        assert!(theme.rename_layer(Layer::Item(label), "bad\x07name").is_err());
    }

    #[test]
    fn catalog_fonts_and_item_font_setters_validate_native_and_imported_items() {
        for choice in FONTS {
            assert!(
                valid_font_path(choice.path),
                "invalid catalog font path: {}",
                choice.path
            );
        }

        let mut theme = Theme::default();
        let label = theme.place_label("Titre".into(), Point { x: 100, y: 100 });
        theme.set_font(label, Some("roboto/Roboto-Bold.ttf")).unwrap();
        assert_eq!(theme.item(label).unwrap().font(), Some("roboto/Roboto-Bold.ttf"));
        theme.set_font(label, Some(DEFAULT_FONT)).unwrap();
        assert_eq!(theme.item(label).unwrap().font(), None);
        assert!(theme.set_font(label, Some("../escape.ttf")).is_err());

        theme.set_font_size(label, Some(22)).unwrap();
        assert_eq!(theme.item(label).unwrap().explicit_font_size(), Some(22));
        theme.set_font_size(label, None).unwrap();
        assert_eq!(theme.item(label).unwrap().explicit_font_size(), None);
        assert!(theme.set_font_size(label, Some(0)).is_err());
        assert!(theme.set_font_size(label, Some(200)).is_err());

        let imported = Item::from_layer(
            Content::Label("Imp".into()),
            Rect::new(10, 10, 100, 30),
            DEFAULT_FOREGROUND,
            Some(ImportedStyle {
                font: Some("roboto/Roboto-Italic.ttf".into()),
                font_size: Some(16),
                ..ImportedStyle::default()
            }),
        );
        let mut imported_theme = Theme::from_project(Profile::default(), None, vec![imported]).unwrap();
        let elem = imported_theme.items[0].element();
        imported_theme
            .set_font(elem, Some("geforce/GeForce-Bold.ttf"))
            .unwrap();
        assert_eq!(
            imported_theme.item(elem).unwrap().font(),
            Some("geforce/GeForce-Bold.ttf")
        );
        assert!(imported_theme.item(elem).unwrap().font.is_none());
        imported_theme.set_font_size(elem, Some(28)).unwrap();
        assert_eq!(imported_theme.item(elem).unwrap().explicit_font_size(), Some(28));
    }

    #[test]
    fn text_anchors_map_all_nine_positions_and_update_native_and_imported_items() {
        let expected = [
            (TextAlign::Left, VerticalAlign::Top, "lt"),
            (TextAlign::Left, VerticalAlign::Middle, "lm"),
            (TextAlign::Left, VerticalAlign::Bottom, "lb"),
            (TextAlign::Center, VerticalAlign::Top, "mt"),
            (TextAlign::Center, VerticalAlign::Middle, "mm"),
            (TextAlign::Center, VerticalAlign::Bottom, "mb"),
            (TextAlign::Right, VerticalAlign::Top, "rt"),
            (TextAlign::Right, VerticalAlign::Middle, "rm"),
            (TextAlign::Right, VerticalAlign::Bottom, "rb"),
        ];
        for (horizontal, vertical, code) in expected {
            assert_eq!(text_anchor(horizontal, vertical), code);
            assert_eq!(VerticalAlign::from_anchor(code), vertical);
        }
        assert_eq!(VerticalAlign::from_anchor("la"), VerticalAlign::Top);
        assert_eq!(VerticalAlign::from_anchor("rs"), VerticalAlign::Bottom);

        let mut theme = Theme::default();
        let label = theme.place_label("Anchor".into(), Point { x: 100, y: 100 });
        theme.set_alignment(label, TextAlign::Left).unwrap();
        theme
            .set_vertical_alignment(label, VerticalAlign::Top)
            .unwrap();
        let item = theme.item(label).unwrap();
        assert_eq!(item.alignment(), TextAlign::Left);
        assert_eq!(item.vertical_alignment(), VerticalAlign::Top);
        theme.set_alignment(label, TextAlign::Center).unwrap();
        theme
            .set_vertical_alignment(label, VerticalAlign::Middle)
            .unwrap();
        assert!(theme.item(label).unwrap().alignment.is_none());
        assert!(theme.item(label).unwrap().vertical_alignment.is_none());

        let imported = Item::from_layer(
            Content::Label("Imp".into()),
            Rect::new(10, 10, 100, 30),
            DEFAULT_FOREGROUND,
            Some(ImportedStyle {
                alignment: TextAlign::Right,
                vertical_alignment: VerticalAlign::Bottom,
                ..ImportedStyle::default()
            }),
        );
        let mut imported_theme =
            Theme::from_project(Profile::default(), None, vec![imported]).unwrap();
        let elem = imported_theme.items[0].element();
        imported_theme.set_alignment(elem, TextAlign::Left).unwrap();
        imported_theme
            .set_vertical_alignment(elem, VerticalAlign::Top)
            .unwrap();
        let updated = imported_theme.item(elem).unwrap();
        assert_eq!(updated.alignment(), TextAlign::Left);
        assert_eq!(updated.vertical_alignment(), VerticalAlign::Top);
        assert!(updated.alignment.is_none());
        assert!(updated.vertical_alignment.is_none());
    }

    #[test]
    fn apply_defaults_sets_font_size_and_color_on_new_items() {
        let mut theme = Theme::default();
        let label = theme.place_label("Bonjour".into(), Point { x: 100, y: 100 });
        theme.apply_defaults(label, "roboto/Roboto-Bold.ttf", 22, [10, 200, 120]);
        let item = theme.item(label).unwrap();
        assert_eq!(item.font(), Some("roboto/Roboto-Bold.ttf"));
        assert_eq!(item.explicit_font_size(), Some(22));
        assert_eq!(item.color, [10, 200, 120]);

        let cpu = theme.place_metric(Metric::Cpu, Point { x: 180, y: 180 });
        theme.apply_defaults(cpu, "jetbrains-mono/JetBrainsMono-Italic.ttf", 18, [255, 80, 40]);
        let metric_item = theme.item(cpu).unwrap();
        assert_eq!(
            metric_item.font(),
            Some("jetbrains-mono/JetBrainsMono-Italic.ttf")
        );
        assert_eq!(metric_item.explicit_font_size(), Some(18));
        assert_eq!(metric_item.color, [255, 80, 40]);
    }

    #[test]
    fn shape_placement_style_updates_and_overlaps() {
        let mut theme = Theme::default();
        let square = theme.place_shape(
            Shape::Square,
            Point { x: 100, y: 100 },
            [255, 100, 50],
            ShapeStyle {
                filled: true,
                line_width: 4,
                ..ShapeStyle::default()
            },
        );
        let circle = theme.place_shape(
            Shape::Circle,
            Point { x: 100, y: 100 },
            [50, 200, 255],
            ShapeStyle {
                filled: false,
                line_width: 6,
                ..ShapeStyle::default()
            },
        );
        let line = theme.place_shape(
            Shape::Line,
            Point { x: 100, y: 100 },
            [255, 255, 255],
            ShapeStyle {
                filled: true,
                line_width: 2,
                ..ShapeStyle::default()
            },
        );
        let sq = theme.item(square).unwrap();
        assert_eq!(sq.color, [255, 100, 50]);
        assert!(!sq.has_font());
        assert!(!sq.has_alignment());
        assert!(sq.has_shape_fill());
        assert!(!sq.has_shape_line_width());
        theme.set_shape_filled(square, false).unwrap();
        assert!(theme.item(square).unwrap().has_shape_line_width());

        let ci = theme.item(circle).unwrap();
        assert!(ci.has_shape_fill());
        assert!(ci.has_shape_line_width());

        let li = theme.item(line).unwrap();
        assert_eq!(
            li.content,
            Content::Shape(
                Shape::Line,
                ShapeStyle {
                    filled: false,
                    line_width: 2,
                    ..ShapeStyle::default()
                }
            )
        );
        assert!(!li.has_shape_fill());
        assert!(li.has_shape_line_width());
        assert!(theme.set_shape_line_width(line, 0).is_err());
        assert!(
            theme
                .set_shape_line_width(line, MAX_SHAPE_LINE_WIDTH + 1)
                .is_err()
        );
        theme.set_shape_line_width(line, 20).unwrap();
        assert_eq!(theme.item(line).unwrap().rect.size.height, 20);

        let label = theme.place_label("CPU".into(), Point { x: 100, y: 100 });
        assert_eq!(theme.overlaps().count(), 0);
        let cpu = theme.place_metric(Metric::Cpu, Point { x: 100, y: 100 });
        assert_eq!(theme.overlaps().count(), 1);
        let (first, second) = theme.overlaps().next().unwrap();
        assert_eq!(first.element(), label);
        assert_eq!(second.element(), cpu);
    }

    #[test]
    fn visibility_locking_grid_snap_marquee_paste_and_style_snapshot() {
        let mut theme = Theme::default();
        let a = theme.place_label("A".into(), Point { x: 80, y: 80 });
        let b = theme.place_label("B".into(), Point { x: 80, y: 80 });
        assert_eq!(theme.overlaps().count(), 1);
        assert!(theme.set_layer_visible(Layer::Item(a), false));
        assert_eq!(theme.overlaps().count(), 0);
        assert_eq!(theme.element_at(Point { x: 80, y: 80 }), Some(b));
        assert!(theme.set_layer_locked(Layer::Item(b), true));
        assert_eq!(theme.element_at(Point { x: 80, y: 80 }), None);
        assert!(theme.elements_in_rect(Rect::new(0, 0, 320, 480)).is_empty());

        assert!(theme.set_layer_visible(Layer::Item(a), true));
        assert!(theme.set_layer_locked(Layer::Item(b), false));
        let rect = theme.rect(a).unwrap();
        let moved = Rect::new(19, 13, rect.size.width, rect.size.height);
        let guides = theme.move_element_with_grid(a, moved, Some(16));
        assert_eq!(guides.x, Some(16));
        assert_eq!(guides.y, Some(16));

        let extracted = theme.extract_items(&[a]);
        let pasted = theme.paste_items(&extracted, Point { x: 10, y: 10 });
        assert_eq!(pasted.len(), 1);
        assert_ne!(pasted[0], a);

        theme.apply_color(a, [12, 34, 56]).unwrap();
        let snap = theme.item(a).unwrap().style_snapshot();
        assert!(theme.apply_style_snapshot(&pasted, &snap));
        assert_eq!(theme.item(pasted[0]).unwrap().color, [12, 34, 56]);
    }
}
