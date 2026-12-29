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
    /// Creates a `Point` by rounding floating-point coordinates to the nearest integers.
    /// - `x`: horizontal coordinate to round.
    /// - `y`: vertical coordinate to round.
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
    /// Creates a `Size` with the given dimensions.
    /// - `width`: horizontal extent in pixels.
    /// - `height`: vertical extent in pixels.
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
    /// Creates a `Rect` from a top-left position and size.
    /// - `x`: left coordinate in pixels.
    /// - `y`: top coordinate in pixels.
    /// - `width`: horizontal extent in pixels.
    /// - `height`: vertical extent in pixels.
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            position: Point { x, y },
            size: Size::new(width, height),
        }
    }

    /// Creates a `Rect` centered around a given point.
    /// - `center`: center point of the rectangle.
    /// - `size`: dimensions of the rectangle.
    pub fn centered(center: Point, size: Size) -> Self {
        Self::new(
            center.x - size.width / 2,
            center.y - size.height / 2,
            size.width,
            size.height,
        )
    }

    /// Returns the exclusive right edge coordinate of this rectangle.
    pub fn right(self) -> i32 {
        self.position.x + self.size.width
    }

    /// Returns the exclusive bottom edge coordinate of this rectangle.
    pub fn bottom(self) -> i32 {
        self.position.y + self.size.height
    }

    /// Returns the center point of this rectangle.
    pub fn center(self) -> Point {
        Point {
            x: self.position.x + self.size.width / 2,
            y: self.position.y + self.size.height / 2,
        }
    }

    /// Checks whether this rectangle contains the given point.
    /// - `point`: point to test against the rectangle bounds.
    pub fn contains(self, point: Point) -> bool {
        // Choice: treat the left and top edges as inclusive and right and bottom edges as exclusive.
        (self.position.x..self.right()).contains(&point.x)
            && (self.position.y..self.bottom()).contains(&point.y)
    }

    /// Returns the smallest rectangle enclosing both this rectangle and `other`.
    /// - `other`: second rectangle to include in the bounding box.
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

    /// Checks whether this rectangle overlaps with `other`.
    /// - `other`: rectangle to test for overlap.
    fn intersects(self, other: Self) -> bool {
        self.position.x < other.right()
            && other.position.x < self.right()
            && self.position.y < other.bottom()
            && other.position.y < self.bottom()
    }

    /// Clamps this rectangle's size and position so it fits within `screen`.
    /// - `screen`: maximum bounding screen dimensions.
    /// - `minimum`: minimum allowed width and height.
    fn clamped(self, screen: Size, minimum: Size) -> Self {
        // Choice: clamp dimensions before position so the origin bounds remain valid.
        let width = self.size.width.clamp(minimum.width, screen.width);
        let height = self.size.height.clamp(minimum.height, screen.height);
        Self::new(
            self.position.x.clamp(0, screen.width - width),
            self.position.y.clamp(0, screen.height - height),
            width,
            height,
        )
    }

    /// Clamps a mutable copy of this background rectangle so a margin stays visible on `screen`.
    /// - `screen`: screen dimensions used to bound the background position.
    fn clamped_background(mut self, screen: Size) -> Self {
        // Choice: keep at least 32 pixels (or the full dimension if smaller) visible on screen.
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

    /// Scales this rectangle relative to `anchor` using horizontal and vertical factors.
    /// - `anchor`: fixed origin point for scaling.
    /// - `sx`: horizontal scale factor.
    /// - `sy`: vertical scale factor.
    fn scaled_from(self, anchor: Point, sx: f64, sy: f64) -> Self {
        let x = |coordinate| anchor.x + scaled(coordinate - anchor.x, sx);
        let y = |coordinate| anchor.y + scaled(coordinate - anchor.y, sy);
        let left = x(self.position.x);
        let top = y(self.position.y);
        // Choice: round shared edges consistently to avoid creating gaps or overlaps.
        Self::new(left, top, x(self.right()) - left, y(self.bottom()) - top)
    }

    /// Computes the bottom-right resize handle rectangle for this rectangle.
    /// - `radius`: desired handle size in pixels.
    pub fn handle(self, radius: i32) -> Rect {
        // Choice: cap the handle at half of each side (minimum 1 pixel) so it fits small items.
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
    /// Reads the value of this geometry field from `rect`.
    /// - `rect`: rectangle to inspect.
    pub fn value(self, rect: Rect) -> i32 {
        // Select the coordinate or dimension corresponding to this field.
        match self {
            // Return the horizontal origin.
            Self::X => rect.position.x,
            // Return the vertical origin.
            Self::Y => rect.position.y,
            // Return the rectangle width.
            Self::Width => rect.size.width,
            // Return the rectangle height.
            Self::Height => rect.size.height,
        }
    }

    /// Updates this geometry field in `rect` to `value`.
    /// - `rect`: rectangle to modify.
    /// - `value`: new coordinate or dimension value.
    fn set(self, rect: &mut Rect, value: i32) {
        // Assign the value to the matching coordinate or dimension.
        match self {
            // Update the horizontal origin.
            Self::X => rect.position.x = value,
            // Update the vertical origin.
            Self::Y => rect.position.y = value,
            // Update the rectangle width.
            Self::Width => rect.size.width = value,
            // Update the rectangle height.
            Self::Height => rect.size.height = value,
        }
    }

    /// Computes the scale factor for this geometry field relative to `size`.
    /// - `size`: reference size used as the denominator.
    /// - `value`: target width or height value.
    fn scale_factor(self, size: Size, value: i32) -> Option<f64> {
        // Only width and height fields produce a scaling ratio.
        let extent = match self {
            // Use the reference width as the denominator.
            Self::Width => size.width,
            // Use the reference height as the denominator.
            Self::Height => size.height,
            // Position fields do not define a scale factor.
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
    /// Creates a `ScreenFormat` definition in portrait orientation.
    /// - `diagonal`: display size label in inches.
    /// - `width`: portrait width in pixels.
    /// - `height`: portrait height in pixels.
    /// - `circular`: whether the physical display is round.
    const fn new(diagonal: &'static str, width: i32, height: i32, circular: bool) -> Self {
        Self {
            diagonal,
            portrait: Size::new(width, height),
            circular,
        }
    }

    /// Returns an iterator over all supported screen formats.
    pub fn all() -> impl Iterator<Item = Self> {
        SCREENS.into_iter()
    }

    /// Returns the zero-based index of this screen format in `SCREENS`.
    pub fn index(self) -> u32 {
        Self::all()
            .position(|screen| screen == self)
            .expect("known screen format") as u32
    }

    /// Returns the localized display title for this screen format.
    pub fn title(self) -> String {
        // Format the diagonal using the active language's decimal separator.
        match i18n::language() {
            // Keep the dot decimal separator for English.
            Language::English => format!("{}″", self.diagonal),
            // Choice: use a comma decimal separator for French, German, and Spanish locales.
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
    /// Returns the default portrait `Profile` using `STANDARD_SCREEN`.
    fn default() -> Self {
        Self {
            screen: STANDARD_SCREEN,
            landscape: false,
        }
    }
}

impl Profile {
    /// Creates a `Profile` for a screen format and orientation.
    /// - `screen`: physical screen format.
    /// - `landscape`: whether to orient the screen in landscape mode.
    pub fn new(screen: ScreenFormat, landscape: bool) -> Self {
        Self { screen, landscape }
    }

    /// Returns an iterator over all screen formats in both portrait and landscape orientations.
    pub fn all() -> impl Iterator<Item = Self> {
        ScreenFormat::all().flat_map(|screen| [Self::new(screen, false), Self::new(screen, true)])
    }

    /// Returns the logical pixel dimensions of this profile in its current orientation.
    pub fn size(self) -> Size {
        let Size { width, height } = self.screen.portrait;
        // Swap width and height when oriented in landscape mode.
        if self.landscape {
            Size::new(height, width)
        // Keep the portrait dimensions otherwise.
        } else {
            self.screen.portrait
        }
    }

    /// Returns the visible pixel dimensions of this profile, accounting for cropped panels.
    pub fn visible_size(self) -> Size {
        let mut size = self.size();
        // Choice: crop the 9.2" screen from 480 to 462 visible pixels along its short axis.
        if self.diagonal() == "9.2" {
            // Crop height when the 9.2" panel is rotated to landscape.
            if self.landscape {
                size.height = 462;
            // Crop width in portrait orientation.
            } else {
                size.width = 462;
            }
        }
        size
    }

    /// Returns whether this profile targets a circular display.
    pub fn is_circular(self) -> bool {
        self.screen.circular
    }

    /// Checks whether `rect` lies completely within the visible area of this profile.
    /// - `rect`: rectangle to test for visibility.
    pub fn is_visible(self, rect: Rect) -> bool {
        let visible = self.visible_size();
        // Reject rectangles that extend outside the rectangular visible bounds.
        if rect.position.x < 0
            || rect.position.y < 0
            || rect.right() > visible.width
            || rect.bottom() > visible.height
        {
            return false;
        }
        // Accept any in-bounds rectangle on non-circular screens.
        if !self.is_circular() {
            return true;
        }
        let r = i64::from(visible.width) / 2;
        // Choice: check all four corners against the inscribed circle using `i64` math to avoid overflow.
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

    /// Returns the underlying screen format for this profile.
    pub fn screen(self) -> ScreenFormat {
        self.screen
    }

    /// Returns whether this profile is oriented in landscape mode.
    pub fn is_landscape(self) -> bool {
        self.landscape
    }

    /// Resolves a `Profile` from display diagonal and orientation strings.
    /// - `diagonal`: screen diagonal text with optional quotes or comma decimals.
    /// - `orientation`: orientation label matched case-insensitively.
    pub fn from_display(diagonal: &str, orientation: &str) -> Option<Self> {
        // Choice: normalize quotes, whitespace, commas, and trailing `.0` before matching.
        let diagonal = diagonal
            .trim()
            .trim_end_matches(['"', '″'])
            .trim()
            .replace(',', ".");
        let diagonal = diagonal.strip_suffix(".0").unwrap_or(&diagonal);
        // Match the normalized diagonal and case-insensitive orientation name.
        Self::all().find(|profile| {
            profile.diagonal() == diagonal
                && profile
                    .orientation()
                    .eq_ignore_ascii_case(orientation.trim())
        })
    }

    /// Returns the diagonal size string of this profile's screen.
    pub fn diagonal(self) -> &'static str {
        self.screen.diagonal
    }

    /// Returns the orientation name (`"landscape"` or `"portrait"`) of this profile.
    pub fn orientation(self) -> &'static str {
        // Return the landscape label when rotated.
        if self.landscape {
            "landscape"
        // Return the portrait label otherwise.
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

    /// Returns the localized display label for this presentation style.
    pub fn label(self) -> &'static str {
        // Select the translated label matching this presentation variant.
        match self {
            // Numeric value label.
            Self::Value => tr!(StyleValue),
            // Linear bar label.
            Self::Bar => tr!(StyleBar),
            // Radial gauge label.
            Self::Radial => tr!(StyleCircle),
            // History graph label.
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
    /// Returns the default solid backdrop fill using `DEFAULT_BACKDROP_COLOR`.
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
    /// Wraps a `Pixbuf` in a shared `ImageAsset` with a SHA-256 content hash.
    /// - `pixbuf`: source pixel buffer to store and hash.
    pub fn from_pixbuf(pixbuf: Pixbuf) -> Self {
        // Choice: include image dimensions, channel count, and rowstride so identical raw bytes with different layouts hash differently.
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

    /// Returns a reference to this asset's underlying `Pixbuf`.
    pub fn pixbuf(&self) -> &Pixbuf {
        &self.inner.pixbuf
    }

    /// Returns this asset's SHA-256 content hash string.
    pub fn hash(&self) -> &str {
        &self.inner.hash
    }
}

impl std::fmt::Debug for ImageAsset {
    /// Formats this asset's dimensions and hash for debugging.
    /// - `f`: debug formatter to write into.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageAsset")
            .field("width", &self.inner.pixbuf.width())
            .field("height", &self.inner.pixbuf.height())
            .field("hash", &self.inner.hash)
            .finish()
    }
}

impl PartialEq for ImageAsset {
    /// Checks whether this asset equals `other` by pointer identity or content hash.
    /// - `other`: second image asset to compare against.
    fn eq(&self, other: &Self) -> bool {
        // Choice: fast-path pointer equality before comparing SHA-256 hash strings.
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
    /// Returns the localized display label for this shape kind.
    pub fn label(self) -> &'static str {
        // Select the translated label matching this shape variant.
        match self {
            // Square or rounded rectangle label.
            Self::Square => tr!(ShapeSquare),
            // Circle or ellipse label.
            Self::Circle => tr!(ShapeCircle),
            // Line segment label.
            Self::Line => tr!(ShapeLine),
        }
    }

    /// Returns the default insertion size in pixels for this shape kind.
    pub fn default_size(self) -> Size {
        // Choose default dimensions tailored to each shape geometry.
        match self {
            // Choice: insert squares and circles at 80x80 pixels.
            Self::Square | Self::Circle => Size::new(80, 80),
            // Choice: insert lines as thin 120x12 horizontal bars.
            Self::Line => Size::new(120, 12),
        }
    }

    /// Returns whether this shape kind supports filled rendering.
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
    /// Returns the default opaque filled `ShapeStyle`.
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
    /// Returns a default `CustomSensor` placeholder configuration.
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
    /// Returns the minimum allowed pixel dimensions for this item content.
    fn minimum_size(&self) -> Size {
        // Choose minimum bounds that keep each content type legible and usable.
        match self {
            // Choice: reserve at least 56x20 pixels for sensor metrics.
            Self::Metric(..) | Self::CustomMetric(_) => Size::new(56, 20),
            // Choice: reserve at least 24x14 pixels for text labels.
            Self::Label(_) => Size::new(24, 14),
            // Choice: allow lines to shrink down to 4x4 pixels.
            Self::Shape(Shape::Line, _) => Size::new(4, 4),
            // Choice: keep other shapes and images at least 8x8 pixels.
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
    /// Checks whether `item` belongs to this layer.
    /// - `item`: theme item to test for membership.
    fn contains(self, item: &Item) -> bool {
        // Match either a single element layer or a group membership layer.
        match self {
            // Compare against the item's element identifier.
            Self::Item(element) => item.element() == element,
            // Compare against the item's assigned group ID.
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
    /// Returns the offset along an edge of `length` pixels.
    /// - `length`: total span along the axis in pixels.
    fn offset(self, length: i32) -> i32 {
        // Compute the position corresponding to this alignment edge.
        match self {
            // Align to the start of the span.
            Self::Start => 0,
            // Align to the midpoint of the span.
            Self::Center => length / 2,
            // Align to the end of the span.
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

    /// Parses a `TextAlign` from its serialized name, defaulting to `TextAlign::Center`.
    /// - `name`: serialized alignment name string.
    pub fn from_name(name: &str) -> Self {
        // Match known alignment strings and fall back to center alignment.
        match name {
            // Map `"left"` to left alignment.
            "left" => Self::Left,
            // Map `"right"` to right alignment.
            "right" => Self::Right,
            // Choice: default unrecognized values (including `"center"`) to center alignment.
            _ => Self::Center,
        }
    }

    /// Returns the serialized name for this horizontal text alignment.
    pub fn name(self) -> &'static str {
        // Return the canonical string identifier for this alignment variant.
        match self {
            // Left alignment identifier.
            Self::Left => "left",
            // Center alignment identifier.
            Self::Center => "center",
            // Right alignment identifier.
            Self::Right => "right",
        }
    }

    /// Returns the localized display label for this horizontal alignment.
    pub fn label(self) -> &'static str {
        // Select the translated label matching this alignment variant.
        match self {
            // Left-aligned text label.
            Self::Left => tr!(AnchorLeft),
            // Centered text label.
            Self::Center => tr!(AnchorCenter),
            // Right-aligned text label.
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

    /// Parses a serialized vertical alignment name, defaulting to `Self::Middle`.
    /// - `name`: serialized alignment string.
    pub fn from_name(name: &str) -> Self {
        // Match known lowercase alignment names.
        match name {
            // Top vertical alignment.
            "top" => Self::Top,
            // Bottom vertical alignment.
            "bottom" => Self::Bottom,
            // Choice: fall back to middle alignment for unknown values.
            _ => Self::Middle,
        }
    }

    /// Derives a vertical alignment from the second character of a text anchor code.
    /// - `anchor`: two-character anchor code such as `"lt"` or `"mb"`.
    pub fn from_anchor(anchor: &str) -> Self {
        // Inspect the second character that encodes vertical anchoring.
        match anchor.chars().nth(1) {
            // Treat top (`t`) and ascender (`a`) codes as top-aligned.
            Some('t' | 'a') => Self::Top,
            // Treat bottom (`b`), descender (`d`), and baseline (`s`) codes as bottom-aligned.
            Some('b' | 'd' | 's') => Self::Bottom,
            // Choice: default all other or missing codes to middle alignment.
            _ => Self::Middle,
        }
    }

    /// Returns the serialized lowercase name for this vertical alignment.
    pub fn name(self) -> &'static str {
        // Map each alignment variant to its serialized identifier.
        match self {
            // Serialized top alignment.
            Self::Top => "top",
            // Serialized middle alignment.
            Self::Middle => "middle",
            // Serialized bottom alignment.
            Self::Bottom => "bottom",
        }
    }

    /// Returns the localized display label for this vertical alignment.
    pub fn label(self) -> &'static str {
        // Select the translated label matching this alignment variant.
        match self {
            // Top-aligned text label.
            Self::Top => tr!(AnchorTop),
            // Middle-aligned text label.
            Self::Middle => tr!(AnchorMiddle),
            // Bottom-aligned text label.
            Self::Bottom => tr!(AnchorBottom),
        }
    }
}

/// Maps horizontal and vertical alignments to a two-character text anchor code.
/// - `horizontal`: horizontal text alignment.
/// - `vertical`: vertical text alignment.
pub fn text_anchor(horizontal: TextAlign, vertical: VerticalAlign) -> &'static str {
    // Combine the horizontal and vertical alignment axes into an anchor code.
    match (horizontal, vertical) {
        // Left-top anchor.
        (TextAlign::Left, VerticalAlign::Top) => "lt",
        // Left-middle anchor.
        (TextAlign::Left, VerticalAlign::Middle) => "lm",
        // Left-bottom anchor.
        (TextAlign::Left, VerticalAlign::Bottom) => "lb",
        // Center-top anchor.
        (TextAlign::Center, VerticalAlign::Top) => "mt",
        // Center-middle anchor.
        (TextAlign::Center, VerticalAlign::Middle) => "mm",
        // Center-bottom anchor.
        (TextAlign::Center, VerticalAlign::Bottom) => "mb",
        // Right-top anchor.
        (TextAlign::Right, VerticalAlign::Top) => "rt",
        // Right-middle anchor.
        (TextAlign::Right, VerticalAlign::Middle) => "rm",
        // Right-bottom anchor.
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
    /// Returns the default style settings for history graphs.
    fn default() -> Self {
        // Choice: keep 50 samples with fixed scaling, a 10 px axis font, and a 1 px line.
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
    /// Returns the YAML serialization name for this radial bar decoration.
    pub fn yaml_name(self) -> &'static str {
        // Map each decoration variant to its YAML token.
        match self {
            // Omit the field when no decoration is applied.
            Self::None => "",
            // Serialize ellipse end-caps with the expected capitalized name.
            Self::Ellipse => "Ellipse",
        }
    }

    /// Parses a radial bar decoration name, ignoring case and surrounding whitespace.
    /// - `name`: raw decoration name string.
    pub fn from_name(name: &str) -> Self {
        // Recognize the ellipse decoration case-insensitively after trimming.
        if name.trim().eq_ignore_ascii_case("ellipse") {
            Self::Ellipse
        // Choice: default unrecognized decoration names to none.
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
    /// Returns the default style settings for radial gauges.
    fn default() -> Self {
        // Choice: use a clockwise full sweep with 10 steps, visible text, and the standard track color.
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
    /// Returns the default hidden, unsnapped grid configuration.
    fn default() -> Self {
        // Choice: default to an 8 px grid step when grid settings are initialized.
        Self {
            visible: false,
            snap: false,
            step: 8,
        }
    }
}

impl GridSettings {
    pub const STEPS: [i32; 4] = [4, 8, 10, 16];

    /// Returns `step` when it is supported, or falls back to `8`.
    /// - `step`: candidate grid spacing in pixels.
    pub fn normalize_step(step: i32) -> i32 {
        // Choice: keep valid preset steps and fall back to 8 px for unsupported values.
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
    /// Creates a visible, unlocked item from a layer definition.
    /// - `content`: visual content carried by the item.
    /// - `rect`: initial bounding rectangle of the item.
    /// - `color`: primary foreground color of the item.
    /// - `imported`: optional style metadata parsed from an imported theme.
    pub fn from_layer(
        content: Content,
        rect: Rect,
        color: Color,
        imported: Option<ImportedStyle>,
    ) -> Self {
        // Choice: initialize new items as visible, unlocked, ungrouped, with background and label enabled.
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

    /// Captures a snapshot of this item's transferable style properties.
    pub fn style_snapshot(&self) -> BlockStyleSnapshot {
        // Choice: only record alignment, shape, radial, and history styles when supported by the item.
        BlockStyleSnapshot {
            color: self.color,
            font: self.font().map(str::to_owned),
            font_size: self.explicit_font_size(),
            alignment: self.has_alignment().then(|| self.alignment()),
            vertical_alignment: self.has_alignment().then(|| self.vertical_alignment()),
            show_background: self.show_background,
            show_metric_label: self.show_metric_label,
            // Include shape style only for shape items.
            shape_style: match self.content {
                // Capture shape styling fields.
                Content::Shape(_, style) => Some(style),
                // Omit shape styling for non-shape items.
                _ => None,
            },
            radial: matches!(self.content, Content::Metric(_, Presentation::Radial))
                .then(|| self.radial_style()),
            history: matches!(self.content, Content::Metric(_, Presentation::History))
                .then(|| self.history_style()),
        }
    }

    /// Returns the minimum allowed dimensions for this item.
    fn minimum_size(&self) -> Size {
        // Delegate to content defaults for native (non-imported) items.
        if self.imported.is_none() {
            return self.content.minimum_size();
        }
        // Choice: allow tighter bounds on imported items while keeping radial gauges at least 4x4.
        match self.content {
            // Keep imported radial gauges large enough to render a circle.
            Content::Metric(_, Presentation::Radial) => Size::new(4, 4),
            // Allow all other imported items down to 1x1.
            _ => Size::new(1, 1),
        }
    }

    /// Returns the effective value range `(min, max)` for this item's metric.
    /// - `metric`: metric used to supply the default scale maximum.
    pub fn range(&self, metric: Metric) -> (f64, f64) {
        // Choice: prefer explicit options, then imported range, then `0.0..metric.scale_max()`.
        self.options
            .range
            .or_else(|| self.imported.as_ref().and_then(|style| style.range))
            .unwrap_or((0.0, f64::from(metric.scale_max())))
    }

    /// Normalizes `value` into `0.0..=1.0` relative to this item's metric range.
    /// - `metric`: metric used to determine the fallback range.
    /// - `value`: raw sensor reading to normalize.
    pub fn fill_fraction(&self, metric: Metric, value: f64) -> f64 {
        let (min, max) = self.range(metric);
        let span = max - min;
        // Return zero when the configured range is empty or non-finite to avoid invalid division.
        if span <= 0.0 || !span.is_finite() {
            return 0.0;
        }
        // Choice: clamp normalized readings to `0.0..=1.0` so bars and gauges stay in bounds.
        ((value - min) / span).clamp(0.0, 1.0)
    }

    /// Returns the imported font size override for this item, or `fallback`.
    /// - `fallback`: font size to use when no imported override exists.
    pub fn preferred_font(&self, fallback: i32) -> i32 {
        // Choice: prefer the imported font size when available, otherwise use `fallback`.
        self.imported
            .as_ref()
            .and_then(|style| style.font_size)
            .unwrap_or(fallback)
    }

    /// Returns the effective history graph style for this item.
    pub fn history_style(&self) -> HistoryStyle {
        // Choice: prefer explicit options, then imported style, then `HistoryStyle::default()`.
        self.options
            .history
            .or_else(|| self.imported.as_ref().and_then(|style| style.history))
            .unwrap_or_default()
    }

    /// Returns the effective update interval override for this item, if any.
    pub fn interval(&self) -> Option<i32> {
        // Choice: prefer explicit options over imported style metadata.
        self.options
            .interval
            .or_else(|| self.imported.as_ref().and_then(|style| style.interval))
    }

    /// Returns the effective horizontal text alignment for this item.
    pub fn alignment(&self) -> TextAlign {
        // Choice: prefer explicit alignment, then imported alignment, then `TextAlign::Center`.
        self.alignment
            .or_else(|| self.imported.as_ref().map(|style| style.alignment))
            .unwrap_or(TextAlign::Center)
    }

    /// Returns the effective vertical text alignment for this item.
    pub fn vertical_alignment(&self) -> VerticalAlign {
        // Choice: prefer explicit alignment, then imported alignment, then `VerticalAlign::Middle`.
        self.vertical_alignment
            .or_else(|| self.imported.as_ref().map(|style| style.vertical_alignment))
            .unwrap_or(VerticalAlign::Middle)
    }

    /// Returns the effective numeric format string override for this item, if any.
    pub fn format(&self) -> Option<&str> {
        // Choice: prefer explicit options over imported format metadata.
        self.options
            .format
            .as_deref()
            .or_else(|| self.imported.as_ref().and_then(|style| style.format.as_deref()))
    }

    /// Reports whether this item displays its metric unit.
    pub fn show_unit(&self) -> bool {
        // Choice: prefer explicit options, then imported setting, then default to showing units.
        self.options
            .show_unit
            .or_else(|| self.imported.as_ref().and_then(|style| style.show_unit))
            .unwrap_or(true)
    }

    /// Returns the effective minimum size override for this item, if any.
    pub fn min_size(&self) -> Option<i32> {
        // Choice: prefer explicit options over imported minimum size metadata.
        self.options
            .min_size
            .or_else(|| self.imported.as_ref().and_then(|style| style.min_size))
    }

    /// Reports whether this item fills in the reversed direction.
    pub fn reverse_direction(&self) -> bool {
        // Choice: prefer explicit options, then imported setting, then default to forward direction.
        self.options
            .reverse_direction
            .or_else(|| {
                self.imported
                    .as_ref()
                    .and_then(|style| style.reverse_direction)
            })
            .unwrap_or(false)
    }

    /// Returns the custom metric label text override for this item, if any.
    pub fn metric_label_text(&self) -> Option<&str> {
        self.options.metric_label_text.as_deref()
    }

    /// Returns the custom metric label color override for this item, if any.
    pub fn metric_label_color(&self) -> Option<Color> {
        self.options.metric_label_color
    }

    /// Returns the effective block background color override for this item, if any.
    pub fn block_background_color(&self) -> Option<Color> {
        // Choice: prefer explicit options over imported background color metadata.
        self.options
            .block_background_color
            .or_else(|| self.imported.as_ref().and_then(|style| style.background))
    }

    /// Reports whether this item draws an outline around its progress bar.
    pub fn bar_outline(&self) -> bool {
        self.options.bar_outline
    }

    /// Returns the effective progress bar track color for this item.
    pub fn bar_track_color(&self) -> Color {
        // Choice: fall back to `METER_TRACK` when no custom track color is configured.
        self.options.bar_track_color.unwrap_or(METER_TRACK)
    }

    /// Returns the effective font path override for this item, if any.
    pub fn font(&self) -> Option<&str> {
        // Choice: prefer explicit font path over imported font metadata.
        self.font
            .as_deref()
            .or_else(|| self.imported.as_ref().and_then(|style| style.font.as_deref()))
    }

    /// Returns the explicit or imported font size override for this item, if any.
    pub fn explicit_font_size(&self) -> Option<i32> {
        // Choice: prefer explicit font size over imported font size metadata.
        self.font_size
            .or_else(|| self.imported.as_ref().and_then(|style| style.font_size))
    }

    /// Reports whether this item exposes a configurable font family.
    pub fn has_font(&self) -> bool {
        // Determine font availability based on content type and presentation.
        match &self.content {
            // Labels and value/radial built-in metrics always render text with a font.
            Content::Label(_)
            | Content::Metric(_, Presentation::Value | Presentation::Radial) => true,
            // Custom metrics with value or radial presentations also render text with a font.
            Content::CustomMetric(s)
                if matches!(s.presentation, Presentation::Value | Presentation::Radial) =>
            {
                true
            }
            // Bar and history metrics only need a font when their native label is shown.
            Content::Metric(..) | Content::CustomMetric(_) => {
                self.has_metric_label() && self.show_metric_label
            }
            // Shapes and images do not use fonts.
            Content::Shape(..) | Content::Image { .. } => false,
        }
    }

    /// Reports whether this item exposes a configurable font size.
    pub fn has_font_size(&self) -> bool {
        // Determine font size availability based on content type and presentation.
        match &self.content {
            // Labels and value/radial built-in metrics expose a font size setting.
            Content::Label(_)
            | Content::Metric(_, Presentation::Value | Presentation::Radial) => true,
            // Custom metrics expose a font size only for value or radial presentations.
            Content::CustomMetric(s) => {
                matches!(s.presentation, Presentation::Value | Presentation::Radial)
            }
            // All other items do not expose a configurable font size.
            _ => false,
        }
    }

    /// Reports whether this item supports text alignment settings.
    pub fn has_alignment(&self) -> bool {
        // Choice: exclude shapes and images because they carry no aligned text.
        !matches!(self.content, Content::Shape(..) | Content::Image { .. })
    }

    /// Reports whether this item is a shape that supports fill color.
    pub fn has_shape_fill(&self) -> bool {
        // Allow fill styling only on shapes whose geometry supports filling.
        matches!(self.content, Content::Shape(shape, _) if shape.supports_fill())
    }

    /// Reports whether this item is a shape with a configurable stroke width.
    pub fn has_shape_line_width(&self) -> bool {
        // Choice: expose line width for lines and unfilled shapes only.
        matches!(
            self.content,
            Content::Shape(Shape::Line, _)
                | Content::Shape(_, ShapeStyle { filled: false, .. })
        )
    }

    /// Returns the imported axis font path override for this item, if any.
    pub fn axis_font(&self) -> Option<&str> {
        self.imported
            .as_ref()
            .and_then(|style| style.axis_font.as_deref())
    }

    /// Returns the effective radial gauge style for this item.
    pub fn radial_style(&self) -> RadialStyle {
        // Choice: prefer explicit options, then imported style, then `RadialStyle::default()`.
        self.options
            .radial
            .or_else(|| self.imported.as_ref().and_then(|style| style.radial))
            .unwrap_or_default()
    }

    /// Returns the canvas element identifier referencing this item.
    pub fn element(&self) -> Element {
        Element::Item(self.id)
    }

    /// Builds the default display name derived from this item's content.
    pub fn name(&self) -> String {
        // Format the display name according to the content variant.
        match &self.content {
            // Use the label text verbatim.
            Content::Label(text) => text.clone(),
            // Combine localized metric and presentation labels.
            Content::Metric(metric, presentation) => {
                format!("{} · {}", metric.label(), presentation.label())
            }
            // Combine the custom sensor name with its presentation label.
            Content::CustomMetric(sensor) => {
                format!("{} · {}", sensor.name, sensor.presentation.label())
            }
            // Use the localized shape name.
            Content::Shape(shape, _) => shape.label().to_owned(),
            // Use the localized generic image layer name.
            Content::Image { .. } => tr!(ImageLayer).to_owned(),
        }
    }

    /// Returns the custom layer name if set, or the default content-derived name.
    pub fn layer_name(&self) -> String {
        // Choice: fall back to `self.name()` when no custom layer name is assigned.
        self.custom_name.clone().unwrap_or_else(|| self.name())
    }

    /// Computes the rectangle reserved for a native metric item's label.
    pub fn metric_label_rect(&self) -> Rect {
        let mut rect = self.rect;
        // Choice: allocate two fifths of the item width to the label, capped at 76 px.
        rect.size.width = (rect.size.width * 2 / 5).min(76);
        rect
    }

    /// Reports whether this item has a configurable block background.
    pub fn has_block_background(&self) -> bool {
        // Check imported background presence or fall back to native metric label rules.
        match &self.imported {
            // Imported items support a block background only if one was specified.
            Some(style) => style.background.is_some(),
            // Native items support a block background when they have a metric label.
            None => self.has_metric_label(),
        }
    }

    /// Reports whether this item displays a native metric label.
    pub fn has_metric_label(&self) -> bool {
        // Choice: only non-imported built-in or custom metric items have native labels.
        self.imported.is_none()
            && matches!(self.content, Content::Metric(..) | Content::CustomMetric(_))
    }

    /// Reports whether this item displays a built-in or custom metric.
    pub fn is_metric(&self) -> bool {
        matches!(self.content, Content::Metric(..) | Content::CustomMetric(_))
    }

    /// Reports whether this item is a metric using the `expected` presentation.
    /// - `expected`: presentation kind to match.
    pub fn is_presentation(&self, expected: Presentation) -> bool {
        // Compare the item's presentation when it is a built-in or custom metric.
        match &self.content {
            // Match built-in metric presentation.
            Content::Metric(_, p) => *p == expected,
            // Match custom metric presentation.
            Content::CustomMetric(s) => s.presentation == expected,
            // Non-metric items never match a presentation.
            _ => false,
        }
    }

    /// Reports whether this item renders the date or time as a value.
    pub fn is_clock_or_date(&self) -> bool {
        matches!(
            self.content,
            Content::Metric(Metric::Date | Metric::Time, Presentation::Value)
        )
    }

    /// Computes the rectangle reserved for this item's metric value rendering.
    /// - `presentation`: presentation layout used to size and pad the rectangle.
    pub fn metric_value_rect(&self, presentation: Presentation) -> Rect {
        // Imported items occupy their full rectangle without a native label split.
        if self.imported.is_some() {
            // Center radial gauges inside a square with an even diameter.
            if presentation == Presentation::Radial {
                // Choice: round the diameter down to an even pixel count for symmetric rendering.
                let diameter = self.rect.size.width.min(self.rect.size.height) / 2 * 2;
                return Rect::centered(self.rect.center(), Size::new(diameter, diameter));
            }
            return self.rect;
        }
        // Start after the label rectangle when the native metric label is visible.
        let x = if self.show_metric_label {
            self.metric_label_rect().right()
        // Otherwise use the full item width from its left edge.
        } else {
            self.rect.position.x
        };
        let y = self.rect.position.y;
        let width = self.rect.right() - x;
        let height = self.rect.size.height;
        // Compute padding and geometry according to the presentation kind.
        match presentation {
            // Use the full remaining area for value text.
            Presentation::Value => Rect::new(x, y, width, height),
            // Choice: inset history graphs by 2 px on each side.
            Presentation::History => Rect::new(x + 2, y + 2, width - 4, height - 4),
            // Center a horizontal bar track within the remaining area.
            Presentation::Bar => {
                // Choice: set track thickness to a quarter of the height, clamped to `6..=24` px.
                let track = (height / 4).clamp(6, 24);
                // Choice: pad bar ends by 4 px left and 8 px right.
                Rect::new(x + 4, y + (height - track) / 2, width - 12, track)
            }
            // Center an even-diameter radial gauge with 2 px margin.
            Presentation::Radial => {
                // Choice: reserve 4 px total margin and round the diameter down to an even value.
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

/// Computes the default stroke width for a radial gauge inside `rect`.
/// - `rect`: bounding rectangle of the radial gauge.
pub fn radial_width(rect: Rect) -> i32 {
    // Choice: use one tenth of the width, clamped to `2..=18` pixels for readability.
    (rect.size.width / 10).clamp(2, 18)
}

/// Computes the centered text rectangle inside a radial gauge.
/// - `rect`: bounding rectangle of the radial gauge.
pub fn radial_text_rect(rect: Rect) -> Rect {
    // Choice: scale the inner span to three quarters so text clears the gauge arc.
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
    /// Creates a visible, unlocked background layer from `image` and `rect`.
    /// - `image`: decoded background image pixbuf.
    /// - `rect`: initial placement rectangle on the screen.
    pub fn new(image: Pixbuf, rect: Rect) -> Self {
        // Choice: lock aspect ratio by default with no dim, blur, or custom name.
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

    /// Returns the display name of the background layer in `&self`.
    pub fn layer_name(&self) -> &str {
        // Choice: fall back to the localized default background label when unnamed.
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
    /// Returns whether `&self` has neither a background nor any items.
    pub fn is_empty(&self) -> bool {
        self.background.is_none() && self.items.is_empty()
    }

    /// Updates the sanitized author metadata stored on `&mut self`.
    /// - `author`: optional raw author string to sanitize.
    pub fn set_author(&mut self, author: Option<&str>) {
        self.author = author.and_then(sanitize_author);
    }

    /// Sets or clears the RGB LED color stored on `&mut self`.
    /// - `color`: optional target RGB LED color.
    pub fn set_rgb_led(&mut self, color: Option<Color>) {
        self.rgb_led = color;
    }

    /// Returns whether `&self` has a non-default backdrop, a visible background, or a visible item.
    pub fn has_visible_content(&self) -> bool {
        self.backdrop != BackdropFill::default()
            || self.background.as_ref().is_some_and(|bg| bg.visible)
            || self.items.iter().any(|item| item.visible)
    }

    /// Returns whether `element` exists in `&self` and is marked visible.
    /// - `element`: background or item element to query.
    pub fn is_element_visible(&self, element: Element) -> bool {
        match element {
            // Check visibility on the optional background layer.
            Element::Background => self.background.as_ref().is_some_and(|bg| bg.visible),
            // Check visibility on the referenced item, if present.
            Element::Item(_) => self.item(element).is_some_and(|item| item.visible),
        }
    }

    /// Returns whether `element` exists in `&self` and is marked locked.
    /// - `element`: background or item element to query.
    pub fn is_element_locked(&self, element: Element) -> bool {
        match element {
            // Check lock state on the optional background layer.
            Element::Background => self.background.as_ref().is_some_and(|bg| bg.locked),
            // Check lock state on the referenced item, if present.
            Element::Item(_) => self.item(element).is_some_and(|item| item.locked),
        }
    }

    /// Returns whether `layer` has visible content in `&self`.
    /// - `layer`: single item layer or group layer to query.
    pub fn is_layer_visible(&self, layer: Layer) -> bool {
        match layer {
            // Delegate visibility checks for single elements.
            Layer::Item(element) => self.is_element_visible(element),
            // Choice: treat a group as visible when at least one member is visible.
            Layer::Group(group) => self
                .items
                .iter()
                .any(|item| item.group == Some(group) && item.visible),
        }
    }

    /// Returns whether `layer` is fully locked in `&self`.
    /// - `layer`: single item layer or group layer to query.
    pub fn is_layer_locked(&self, layer: Layer) -> bool {
        match layer {
            // Delegate lock checks for single elements.
            Layer::Item(element) => self.is_element_locked(element),
            // Choice: treat a group as locked only when it is non-empty and all members are locked.
            Layer::Group(group) => {
                let mut members = self.items.iter().filter(|item| item.group == Some(group));
                members.clone().next().is_some() && members.all(|item| item.locked)
            }
        }
    }

    /// Updates the visibility of `layer` in `&mut self` and returns whether anything changed.
    /// - `layer`: single item layer or group layer to update.
    /// - `visible`: target visibility state.
    pub fn set_layer_visible(&mut self, layer: Layer, visible: bool) -> bool {
        match layer {
            // Update the background visibility only when present and different.
            Layer::Item(Element::Background) => {
                // Skip writes when no background exists or the flag already matches.
                if let Some(bg) = self.background.as_mut()
                    && bg.visible != visible
                {
                    bg.visible = visible;
                    return true;
                }
                false
            }
            // Update the item visibility only when present and different.
            Layer::Item(element) => {
                // Skip writes when the item is missing or the flag already matches.
                if let Some(item) = self.item_mut(element)
                    && item.visible != visible
                {
                    item.visible = visible;
                    return true;
                }
                false
            }
            // Update visibility across every member of the target group.
            Layer::Group(group) => {
                let mut changed = false;
                for item in &mut self.items {
                    // Only toggle group members whose current visibility differs.
                    if item.group == Some(group) && item.visible != visible {
                        item.visible = visible;
                        changed = true;
                    }
                }
                changed
            }
        }
    }

    /// Updates the lock state of `layer` in `&mut self` and returns whether anything changed.
    /// - `layer`: single item layer or group layer to update.
    /// - `locked`: target lock state.
    pub fn set_layer_locked(&mut self, layer: Layer, locked: bool) -> bool {
        match layer {
            // Update the background lock state only when present and different.
            Layer::Item(Element::Background) => {
                // Skip writes when no background exists or the flag already matches.
                if let Some(bg) = self.background.as_mut()
                    && bg.locked != locked
                {
                    bg.locked = locked;
                    return true;
                }
                false
            }
            // Update the item lock state only when present and different.
            Layer::Item(element) => {
                // Skip writes when the item is missing or the flag already matches.
                if let Some(item) = self.item_mut(element)
                    && item.locked != locked
                {
                    item.locked = locked;
                    return true;
                }
                false
            }
            // Update lock state across every member of the target group.
            Layer::Group(group) => {
                let mut changed = false;
                for item in &mut self.items {
                    // Only toggle group members whose current lock state differs.
                    if item.group == Some(group) && item.locked != locked {
                        item.locked = locked;
                        changed = true;
                    }
                }
                changed
            }
        }
    }

    /// Returns the visible, unlocked elements in `&self` intersected by `marquee`.
    /// - `marquee`: selection rectangle in canvas coordinates.
    pub fn elements_in_rect(&self, marquee: Rect) -> Vec<Element> {
        let mut selected = Vec::new();
        let mut seen = HashSet::new();
        for item in &self.items {
            // Skip hidden, locked, or non-intersecting items.
            if !item.visible || item.locked || !item.rect.intersects(marquee) {
                continue;
            }
            // Choice: expand each hit to its selection unit while avoiding locked, hidden, or duplicate members.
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

    /// Clones the items for `elements` and any groups they belong to from `&self`.
    /// - `elements`: elements whose items and owning groups should be extracted.
    pub fn extract_items(&self, elements: &[Element]) -> Vec<Item> {
        let wanted: HashSet<_> = elements.iter().copied().collect();
        let groups: HashSet<_> = self
            .items
            .iter()
            .filter(|item| wanted.contains(&item.element()))
            .filter_map(|item| item.group)
            .collect();
        // Choice: include every sibling sharing a group with a requested element so groups copy intact.
        self.items
            .iter()
            .filter(|item| {
                wanted.contains(&item.element())
                    || item.group.is_some_and(|group| groups.contains(&group))
            })
            .cloned()
            .collect()
    }

    /// Clones `items` into `&mut self` shifted by a clamped `offset` and returns the new elements.
    /// - `items`: source items to duplicate into the theme.
    /// - `offset`: requested translation offset in canvas coordinates.
    pub fn paste_items(&mut self, items: &[Item], offset: Point) -> Vec<Element> {
        // Return early when there is nothing to paste.
        if items.is_empty() {
            return Vec::new();
        }
        let mut group_counts: BTreeMap<i32, usize> = BTreeMap::new();
        for item in items {
            // Count how many pasted items belong to each original group id.
            if let Some(group) = item.group {
                *group_counts.entry(group).or_default() += 1;
            }
        }
        let mut available = self.available_group_ids();
        let mut mapped_groups = BTreeMap::new();
        for (old_group, count) in group_counts {
            // Choice: only allocate a new group id when at least two pasted items share the original group.
            if count >= 2
                && let Some(new_group) = available.next()
            {
                mapped_groups.insert(old_group, new_group);
            }
        }
        let screen = self.profile.size();
        let bounds = items.iter().map(|item| item.rect).reduce(Rect::union);
        // Clamp the translation so the combined bounds stay inside the screen whenever possible.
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
            // Fall back to no offset when no bounds are available.
            (0, 0)
        };
        let mut inserted = Vec::with_capacity(items.len());
        for item in items {
            let mut copy = item.clone();
            // Choice: remap surviving groups, unlock and unhide copies, and clamp each rect to the screen.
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

    /// Applies `snapshot` styling to unlocked `elements` in `&mut self` and returns whether anything changed.
    /// - `elements`: target elements to restyle.
    /// - `snapshot`: style values to copy onto compatible items.
    pub fn apply_style_snapshot(
        &mut self,
        elements: &[Element],
        snapshot: &BlockStyleSnapshot,
    ) -> bool {
        let mut changed = false;
        for &element in elements {
            // Skip elements that no longer resolve to an item.
            let Some(item) = self.item_mut(element) else {
                continue;
            };
            // Leave locked items unmodified.
            if item.locked {
                continue;
            }
            let before = item.clone();
            item.color = snapshot.color;
            // Update font settings only on items that support font selection.
            if item.has_font() {
                // Apply a valid font path to the item and any imported style override.
                if let Some(font) = &snapshot.font
                    && valid_font_path(font)
                {
                    item.font = Some(font.clone());
                    // Mirror the font path onto imported style overrides when present.
                    if let Some(imported) = item.imported.as_mut() {
                        imported.font = Some(font.clone());
                    }
                } else {
                    // Clear the font when no valid font path is supplied.
                    item.font = None;
                }
            }
            // Choice: clamp font size to `1..=128` on items that expose font sizing.
            if item.has_font_size() {
                item.font_size = snapshot.font_size.map(|s| s.clamp(1, 128));
            }
            // Update horizontal and vertical alignment when supported by the item.
            if item.has_alignment() {
                // Apply horizontal alignment when specified in the snapshot.
                if let Some(align) = snapshot.alignment {
                    item.alignment = Some(align);
                    // Mirror horizontal alignment onto imported style overrides when present.
                    if let Some(imported) = item.imported.as_mut() {
                        imported.alignment = align;
                    }
                }
                // Apply vertical alignment when specified in the snapshot.
                if let Some(valign) = snapshot.vertical_alignment {
                    item.vertical_alignment = Some(valign);
                    // Mirror vertical alignment onto imported style overrides when present.
                    if let Some(imported) = item.imported.as_mut() {
                        imported.vertical_alignment = valign;
                    }
                }
            }
            // Update background visibility for items that support block backgrounds.
            if item.has_block_background() {
                item.show_background = snapshot.show_background;
            }
            // Update metric label visibility for items that expose metric labels.
            if item.has_metric_label() {
                item.show_metric_label = snapshot.show_metric_label;
            }
            // Copy clamped shape styling onto shape items.
            if let (Content::Shape(shape, style), Some(src)) =
                (&mut item.content, snapshot.shape_style)
            {
                // Only toggle fill on shapes that support filled rendering.
                if shape.supports_fill() {
                    style.filled = src.filled;
                }
                // Choice: clamp line width and corner radius to their supported maximums.
                style.line_width = src.line_width.clamp(1, MAX_SHAPE_LINE_WIDTH);
                style.alpha = src.alpha;
                style.corner_radius = src.corner_radius.clamp(0, MAX_CORNER_RADIUS);
            }
            // Apply radial options on radial metric items and imported overrides.
            if matches!(item.content, Content::Metric(_, Presentation::Radial))
                && let Some(radial) = snapshot.radial
            {
                item.options.radial = Some(radial);
                // Mirror radial options onto imported style overrides when present.
                if let Some(imported) = item.imported.as_mut() {
                    imported.radial = Some(radial);
                }
            }
            // Apply history options on history metric items and imported overrides.
            if matches!(item.content, Content::Metric(_, Presentation::History))
                && let Some(history) = snapshot.history
            {
                item.options.history = Some(history);
                // Mirror history options onto imported style overrides when present.
                if let Some(imported) = item.imported.as_mut() {
                    imported.history = Some(history);
                }
            }
            // Mark the theme changed when any field actually differed.
            if *item != before {
                changed = true;
            }
        }
        changed
    }

    /// Validates and constructs a `Theme` from deserialized project data.
    /// - `profile`: target display profile defining screen bounds.
    /// - `background`: optional background image layer to validate.
    /// - `layers`: ordered list of items to validate and insert.
    pub fn from_project(
        profile: Profile,
        background: Option<Background>,
        layers: Vec<Item>,
    ) -> Result<Self, String> {
        let screen = profile.size();
        // Validate background dimensions and ensure it stays within clamped screen bounds.
        if let Some(background) = &background {
            let size = background.rect.size;
            // Reject oversized, empty, or out-of-bounds background geometry.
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
            // Reject invalid font paths on top-level items.
            if item.font.as_deref().is_some_and(|value| !valid_font_path(value)) {
                return Err(tr!(InvalidFont).into());
            }
            // Reject font sizes outside the valid `1..=128` range.
            if item.font_size.is_some_and(|size| !(1..=128).contains(&size)) {
                return Err(tr!(InvalidFontSize).into());
            }
            // Reject imported styles with invalid font sizes, numeric ranges, formats, paths, or radial widths.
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
                // Reject labels that fail length or character validation.
                Content::Label(text) if !valid_label(text) => {
                    return Err(tr!(InvalidProjectLabel).into());
                }
                // Reject metrics paired with unsupported presentation styles.
                Content::Metric(metric, presentation) if !metric.supports(*presentation) => {
                    return Err(tr!(
                        MetricStyleUnsupported,
                        style = presentation.label(),
                        metric = metric.label()
                    ));
                }
                // Reject shapes whose line width falls outside `1..=MAX_SHAPE_LINE_WIDTH`.
                Content::Shape(_, style)
                    if !(1..=MAX_SHAPE_LINE_WIDTH).contains(&style.line_width) =>
                {
                    return Err(tr!(InvalidLineWidth).into());
                }
                // Leave other content variants without extra content-specific checks.
                _ => {}
            }
            // Reject items whose rectangle does not stay within clamped screen bounds.
            if item.rect.clamped(screen, item.minimum_size()) != item.rect {
                return Err(tr!(InvalidItemGeometry).into());
            }
            theme.push_item(item);
        }
        // Choice: drop singleton group ids so only groups with at least two members remain.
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

    /// Switches `&mut self` to `profile` and proportionally rescales items and the background.
    /// - `profile`: new display profile to apply.
    pub fn change_profile(&mut self, profile: Profile) {
        let old = self.profile.size();
        let new = profile.size();
        self.profile = profile;
        // Skip rescaling when the old and new screen dimensions match.
        if old == new {
            return;
        }
        let sx = f64::from(new.width) / f64::from(old.width);
        let sy = f64::from(new.height) / f64::from(old.height);
        for item in &mut self.items {
            let rect = item.rect;
            // Scale edges independently along X and Y, then clamp to the new screen.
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
        // Rescale the background around its mapped center when present.
        if let Some(background) = &mut self.background {
            let center = background.rect.center();
            let image = Size::new(background.image.width(), background.image.height());
            let largest = background.rect.size.width.max(background.rect.size.height);
            // Choice: cap background scaling by `MAX_BACKGROUND_SIZE` so large images remain bounded.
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

    /// Loads a PNG or JPEG image from `path` as the background of `&mut self`.
    /// - `path`: filesystem path to the image file.
    pub fn load_background(&mut self, path: &Path) -> Result<(), String> {
        // Reject paths that do not point to regular files.
        if !path.is_file() {
            return Err(tr!(DropSupportedFile).into());
        }
        // Choice: accept only PNG and JPEG formats before decoding pixels.
        let (_, width, height) = Pixbuf::file_info(path)
            .filter(|(format, _, _)| matches!(format.name().as_deref(), Some("png" | "jpeg")))
            .ok_or(tr!(UnreadableImage))?;
        // Choice: decode large images directly at `IMAGE_SIZE` to limit memory use.
        let image = if width.max(height) <= IMAGE_SIZE {
            Pixbuf::from_file(path)
        } else {
            Pixbuf::from_file_at_scale(path, IMAGE_SIZE, IMAGE_SIZE, true)
        }
        .map_err(|error| tr!(ReadImageError, error = error))?;
        let screen = self.profile.size();
        // Fit the image proportionally within the screen and center it.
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
        // Choice: preserve any custom layer name from the previous background.
        background.custom_name = self.background.take().and_then(|old| old.custom_name);
        self.background = Some(background);
        Ok(())
    }

    /// Inserts a `metric` item into `&mut self` using `presentation` when supported.
    /// - `metric`: metric kind to place.
    /// - `presentation`: preferred presentation style.
    /// - `rect`: target bounding rectangle on the canvas.
    /// - `color`: initial foreground color.
    pub fn place_metric_with_style(
        &mut self,
        metric: Metric,
        presentation: Presentation,
        rect: Rect,
        color: Color,
    ) -> Element {
        // Choice: fall back to the metric's default presentation when `presentation` is unsupported.
        let style = if metric.supports(presentation) {
            presentation
        } else {
            metric.default_presentation()
        };
        self.insert(Content::Metric(metric, style), rect, color)
    }

    /// Moves an existing default-style `metric` in `&mut self` to `center` or inserts a new one.
    /// - `metric`: metric kind to move or create.
    /// - `center`: desired center point on the canvas.
    pub fn place_metric(&mut self, metric: Metric, center: Point) -> Element {
        let style = metric.default_presentation();
        // Reuse and reposition an existing item matching the metric and default style.
        if let Some((element, original, group)) = self
            .metric_item_mut(metric, style)
            .map(|item| (item.element(), item.rect, item.group))
        {
            // Move the entire group together when the existing metric belongs to a group.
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
                // Otherwise recenter only the standalone metric item.
                self.set_rect(element, Rect::centered(center, original.size));
            }
            return element;
        }
        let screen = self.profile.size();
        // Choice: choose default bar or text dimensions based on style and sample text length.
        let size = if style == Presentation::Bar {
            Size::new(190.min(screen.width), 46.min(screen.height))
        } else {
            // Widen non-bar metrics whose fitting text exceeds 10 characters.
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

    /// Inserts a new label item with `text` centered at `center` in `&mut self`.
    /// - `text`: label text to display.
    /// - `center`: desired center point on the canvas.
    pub fn place_label(&mut self, text: String, center: Point) -> Element {
        // Choice: estimate width at 12px per character plus 16px padding, bounded by 86 and screen width.
        let width = (text.chars().count() as i32 * 12 + 16)
            .max(86)
            .min(self.profile.size().width);
        self.insert(
            Content::Label(text),
            Rect::centered(center, Size::new(width, 38)),
            DEFAULT_FOREGROUND,
        )
    }

    /// Reads UTF-8 label text from `path` and updates a label at `point` or places a new one in `&mut self`.
    /// - `path`: filesystem path to the dropped text file.
    /// - `point`: drop position on the canvas.
    pub fn drop_label(&mut self, path: &Path, point: Point) -> Result<Element, String> {
        // Choice: cap label imports at 4 KiB to avoid loading oversized files.
        const MAX_BYTES: u64 = 4096;
        // Reject paths that do not point to regular files.
        if !path.is_file() {
            return Err(tr!(DropUtf8).into());
        }
        let mut raw = String::new();
        // Read one byte past `MAX_BYTES` to detect oversized inputs without loading the full file.
        File::open(path)
            .and_then(|file| file.take(MAX_BYTES + 1).read_to_string(&mut raw))
            .map_err(|error| tr!(ReadLabelError, error = error))?;
        // Reject files that exceed the 4 KiB limit.
        if raw.len() as u64 > MAX_BYTES {
            return Err(tr!(LabelFileTooLarge).into());
        }
        // Choice: strip a UTF-8 BOM and collapse whitespace runs into single spaces.
        let text = raw
            .trim_start_matches('\u{feff}')
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        // Reject normalized text that fails label validation.
        if !valid_label(&text) {
            return Err(tr!(LabelLength).into());
        }
        // Update the existing label in place when dropped directly onto one.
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

    /// Updates the text content of a label item in `&mut self`.
    /// - `element`: target label element to update.
    /// - `text`: replacement label text to validate and store.
    pub fn set_label_text(&mut self, element: Element, text: &str) -> Result<(), String> {
        let normalized = normalize_label(text).ok_or_else(|| tr!(LabelLength).to_owned())?;
        // Require the target element to exist and currently hold a label.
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

    /// Sets or clears the font override of an item in `&mut self`.
    /// - `element`: target element to update.
    /// - `font`: optional font path override, or `None` to clear it.
    pub fn set_font(&mut self, element: Element, font: Option<&str>) -> Result<(), String> {
        // Reject font paths that fail validation before mutating the item.
        if font.is_some_and(|value| !valid_font_path(value)) {
            return Err(tr!(InvalidFont).into());
        }
        // Choice: normalize the default font back to `None` so only overrides are stored.
        let normalized = font
            .filter(|&value| value != DEFAULT_FONT)
            .map(str::to_owned);
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Write into imported style data when present so it remains authoritative.
        if let Some(style) = &mut item.imported {
            style.font = normalized;
            item.font = None;
        // Otherwise store the override directly on the item.
        } else {
            item.font = normalized;
        }
        Ok(())
    }

    /// Sets or clears the font size override of an item in `&mut self`.
    /// - `element`: target element to update.
    /// - `size`: optional font size in points (`1..=128`), or `None` to clear it.
    pub fn set_font_size(&mut self, element: Element, size: Option<i32>) -> Result<(), String> {
        // Reject font sizes outside the supported range.
        if size.is_some_and(|value| !(1..=128).contains(&value)) {
            return Err(tr!(InvalidFontSize).into());
        }
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        item.font_size = size;
        // Keep the imported style synchronized when the item originates from an import.
        if let Some(style) = &mut item.imported {
            style.font_size = size;
        }
        Ok(())
    }

    /// Sets the horizontal text alignment of an item in `&mut self`.
    /// - `element`: target element to update.
    /// - `alignment`: desired horizontal `TextAlign` value.
    pub fn set_alignment(&mut self, element: Element, alignment: TextAlign) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Update imported style metadata when present so rendering uses the new alignment.
        if let Some(style) = &mut item.imported {
            style.alignment = alignment;
            item.alignment = None;
        // Otherwise store non-default alignments on the item.
        } else {
            // Choice: omit `TextAlign::Center` because it is the implicit default.
            item.alignment = (alignment != TextAlign::Center).then_some(alignment);
        }
        Ok(())
    }

    /// Sets the vertical text alignment of an item in `&mut self`.
    /// - `element`: target element to update.
    /// - `alignment`: desired vertical `VerticalAlign` value.
    pub fn set_vertical_alignment(
        &mut self,
        element: Element,
        alignment: VerticalAlign,
    ) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Update imported style metadata when present so rendering uses the new alignment.
        if let Some(style) = &mut item.imported {
            style.vertical_alignment = alignment;
            item.vertical_alignment = None;
        // Otherwise store non-default alignments on the item.
        } else {
            // Choice: omit `VerticalAlign::Middle` because it is the implicit default.
            item.vertical_alignment = (alignment != VerticalAlign::Middle).then_some(alignment);
        }
        Ok(())
    }

    /// Changes the `Presentation` style of a metric item in `&mut self`.
    /// - `element`: target metric element to restyle.
    /// - `presentation`: new `Presentation` to apply if supported and unique.
    pub fn apply_presentation(
        &mut self,
        element: Element,
        presentation: Presentation,
    ) -> Result<(), String> {
        // Ensure the target element exists and represents a metric.
        let Some(Item {
            content: Content::Metric(metric, current),
            ..
        }) = self.item(element)
        else {
            return Err(tr!(DropStyleOnMetric).into());
        };
        // Avoid redundant checks and mutation when the presentation is unchanged.
        if *current == presentation {
            return Ok(());
        }
        let metric = *metric;
        // Reject presentations not supported by this metric type.
        if !metric.supports(presentation) {
            return Err(tr!(
                MetricStyleUnsupported,
                style = presentation.label(),
                metric = metric.label()
            ));
        }
        // Prevent creating a duplicate metric/presentation pair in the theme.
        if self.metric_item_mut(metric, presentation).is_some() {
            return Err(tr!(
                MetricStyleDuplicate,
                metric = metric.label(),
                style = presentation.label()
            ));
        }
        let screen = self.profile.size();
        // Update the metric's presentation and resize if radial layout needs more room.
        if let Some(item) = self.item_mut(element) {
            item.content = Content::Metric(metric, presentation);
            // Choice: expand undersized radial gauges to at least `56x88` px for legibility.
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

    /// Assigns a foreground `Color` to an item in `&mut self`.
    /// - `element`: target element whose color is updated.
    /// - `color`: new `Color` to apply.
    pub fn apply_color(&mut self, element: Element, color: Color) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(DropColorOnItem))?;
        item.color = color;
        Ok(())
    }

    /// Creates and inserts a new shape item centered at `center` in `&mut self`.
    /// - `shape`: geometric `Shape` variant to place.
    /// - `center`: target center `Point` on the screen.
    /// - `color`: initial shape `Color`.
    /// - `style`: requested `ShapeStyle` to normalize before insertion.
    pub fn place_shape(
        &mut self,
        shape: Shape,
        center: Point,
        color: Color,
        style: ShapeStyle,
    ) -> Element {
        // Choice: clamp line width and corner radius to supported bounds.
        let line_width = style.line_width.clamp(1, MAX_SHAPE_LINE_WIDTH);
        let normalized_style = ShapeStyle {
            filled: shape.supports_fill() && style.filled,
            line_width,
            alpha: style.alpha,
            corner_radius: style.corner_radius.clamp(0, MAX_CORNER_RADIUS),
        };
        let screen = self.profile.size();
        let mut size = shape.default_size();
        // Keep line bounds at least as tall as the stroke width so it stays visible.
        if shape == Shape::Line {
            size.height = size.height.max(line_width);
        }
        // Choice: cap the default shape size to the active screen dimensions.
        size = Size::new(size.width.min(screen.width), size.height.min(screen.height));
        self.insert(
            Content::Shape(shape, normalized_style),
            Rect::centered(center, size),
            color,
        )
    }

    /// Toggles whether a fillable shape item is filled in `&mut self`.
    /// - `element`: target shape element to update.
    /// - `filled`: `true` to fill the shape, or `false` for outline only.
    pub fn set_shape_filled(&mut self, element: Element, filled: bool) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Only modify the fill flag for shapes that support filling.
        if let Content::Shape(shape, style) = &mut item.content
            && shape.supports_fill()
        {
            style.filled = filled;
        }
        Ok(())
    }

    /// Updates the stroke width of a shape item in `&mut self`.
    /// - `element`: target shape element to update.
    /// - `width`: new stroke width in pixels (`1..=MAX_SHAPE_LINE_WIDTH`).
    pub fn set_shape_line_width(&mut self, element: Element, width: i32) -> Result<(), String> {
        // Reject line widths outside the allowed range.
        if !(1..=MAX_SHAPE_LINE_WIDTH).contains(&width) {
            return Err(tr!(InvalidLineWidth).into());
        }
        let screen = self.profile.size();
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        let minimum = item.minimum_size();
        // Update line width only when the item holds a shape.
        if let Content::Shape(shape, style) = &mut item.content {
            style.line_width = width;
            // Expand line bounds along the thin axis so the thicker stroke fits.
            if *shape == Shape::Line {
                // Treat wider-than-tall or square lines as horizontal.
                if item.rect.size.width >= item.rect.size.height {
                    // Grow the height only when it is narrower than the new stroke.
                    if item.rect.size.height < width {
                        item.rect.size.height = width;
                    }
                // Treat taller lines as vertical and grow width if narrower than the stroke.
                } else if item.rect.size.width < width {
                    item.rect.size.width = width;
                }
                item.rect = item.rect.clamped(screen, minimum);
            }
        }
        Ok(())
    }

    /// Applies default font, size, and color settings to an element in `&mut self`.
    /// - `element`: target element to configure.
    /// - `font`: default font path to apply.
    /// - `font_size`: default font size in points.
    /// - `color`: default foreground `Color`.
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

    /// Clamps `rect` to the screen and inserts a new `Item` into `&mut self`.
    /// - `content`: item `Content` payload to insert.
    /// - `rect`: requested bounding `Rect`.
    /// - `color`: initial foreground `Color`.
    fn insert(&mut self, content: Content, rect: Rect, color: Color) -> Element {
        let rect = rect.clamped(self.profile.size(), content.minimum_size());
        self.push_item(Item::from_layer(content, rect, color, None))
    }

    /// Assigns the next unique ID to `item` and appends it to `&mut self`.
    /// - `item`: item instance to register and store.
    fn push_item(&mut self, mut item: Item) -> Element {
        self.next_id += 1;
        item.id = self.next_id;
        let element = item.element();
        self.items.push(item);
        element
    }

    /// Finds a mutable metric item matching both `metric` and `presentation` in `&mut self`.
    /// - `metric`: metric type to match.
    /// - `presentation`: presentation style to match.
    fn metric_item_mut(&mut self, metric: Metric, presentation: Presentation) -> Option<&mut Item> {
        self.items.iter_mut().find(|item| {
            // Match items whose content holds the requested metric/presentation pair.
            matches!(item.content, Content::Metric(m, p) if (m, p) == (metric, presentation))
        })
    }

    /// Returns a shared reference to the item identified by `element` in `&self`.
    /// - `element`: element identifier to look up.
    pub fn item(&self, element: Element) -> Option<&Item> {
        self.items.iter().find(|item| item.element() == element)
    }

    /// Returns a mutable reference to the item identified by `element` in `&mut self`.
    /// - `element`: element identifier to look up.
    pub fn item_mut(&mut self, element: Element) -> Option<&mut Item> {
        self.items.iter_mut().find(|item| item.element() == element)
    }

    /// Returns the topmost visible, unlocked element covering `point` in `&self`.
    /// - `point`: screen coordinate to hit-test.
    pub fn element_at(&self, point: Point) -> Option<Element> {
        // Choice: scan items in reverse z-order so the frontmost hit wins.
        self.items
            .iter()
            .rev()
            .find(|item| item.visible && !item.locked && item.rect.contains(point))
            .map(Item::element)
            .or_else(|| {
                // Fall back to the background when no foreground item matches.
                self.background
                    .as_ref()
                    .filter(|bg| bg.visible && !bg.locked && bg.rect.contains(point))
                    .map(|_| Element::Background)
            })
    }

    /// Returns the bounding `Rect` of `element` in `&self`, if it exists.
    /// - `element`: element identifier whose bounds are requested.
    pub fn rect(&self, element: Element) -> Option<Rect> {
        match element {
            // Read bounds directly from the background slot.
            Element::Background => self.background.as_ref().map(|background| background.rect),
            // Look up bounds from the matching foreground item.
            Element::Item(_) => self.item(element).map(|item| item.rect),
        }
    }

    /// Collects `(Element, Rect)` pairs for existing elements in `elements` from `&self`.
    /// - `elements`: slice of element identifiers to resolve.
    pub fn element_rects(&self, elements: &[Element]) -> Vec<(Element, Rect)> {
        elements
            .iter()
            .filter_map(|&element| self.rect(element).map(|rect| (element, rect)))
            .collect()
    }

    /// Returns the group identifier assigned to `element` in `&self`, if any.
    /// - `element`: element identifier to inspect.
    pub fn group_of(&self, element: Element) -> Option<i32> {
        self.item(element).and_then(|item| item.group)
    }

    /// Returns all elements belonging to `group` in `&self`.
    /// - `group`: group identifier to filter items by.
    pub fn group_elements(&self, group: i32) -> Vec<Element> {
        self.items
            .iter()
            .filter(|item| item.group == Some(group))
            .map(Item::element)
            .collect()
    }

    /// Returns the display name of `layer` in `&self`, if that layer exists.
    /// - `layer`: item or group `Layer` whose display name is requested.
    pub fn layer_name(&self, layer: Layer) -> Option<String> {
        match layer {
            // Return the background layer's display name when present.
            Layer::Item(Element::Background) => self
                .background
                .as_ref()
                .map(|background| background.layer_name().to_owned()),
            // Return the foreground item's display name when present.
            Layer::Item(element) => self.item(element).map(Item::layer_name),
            // Verify the group still exists before returning its name.
            Layer::Group(group) => self
                .layer_reference(layer)
                .map(|_| self.group_name(group)),
        }
    }

    /// Returns a representative `Element` for `layer` in `&self`, if it exists.
    /// - `layer`: item or group `Layer` to resolve.
    pub fn layer_reference(&self, layer: Layer) -> Option<Element> {
        match layer {
            // Confirm the individual element still exists before returning it.
            Layer::Item(element) => self.rect(element).map(|_| element),
            // Choice: pick the topmost item in the group as its reference element.
            Layer::Group(group) => self
                .items
                .iter()
                .rfind(|item| item.group == Some(group))
                .map(Item::element),
        }
    }

    /// Returns the custom name for `group` in `&self`, or its default localized name.
    /// - `group`: group identifier to look up.
    pub fn group_name(&self, group: i32) -> String {
        self.group_names
            .get(&group)
            .cloned()
            .unwrap_or_else(|| tr!(GroupId, group = group))
    }

    /// Yields all custom `(group_id, name)` entries stored in `&self`.
    pub fn named_groups(&self) -> impl Iterator<Item = (i32, &str)> {
        self.group_names
            .iter()
            .map(|(&id, name)| (id, name.as_str()))
    }

    /// Replaces custom group names in `&mut self`, keeping only existing groups.
    /// - `names`: map of group identifiers to custom names to restore.
    pub fn restore_group_names(&mut self, mut names: BTreeMap<i32, String>) {
        // Choice: prune stale entries for groups no longer assigned to any item.
        let groups: HashSet<_> = self.items.iter().filter_map(|item| item.group).collect();
        names.retain(|group, _| groups.contains(group));
        self.group_names = names;
    }

    /// Renames an item, background, or group `layer` in `&mut self`.
    /// - `layer`: target `Layer` to rename.
    /// - `name`: proposed display name to trim, validate, and store.
    pub fn rename_layer(&mut self, layer: Layer, name: &str) -> Result<(), &'static str> {
        let name = normalize_label(name.trim()).ok_or(tr!(LayerNameLength))?;
        match layer {
            // Update or reset the background's custom name.
            Layer::Item(Element::Background) => {
                let background = self.background.as_mut().ok_or(tr!(SelectedItemMissing))?;
                // Choice: clear custom name when reset to the default background label.
                background.custom_name = (name != tr!(Background)).then_some(name);
            }
            // Update or reset a foreground item's custom name.
            Layer::Item(element) => {
                let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
                // Choice: clear custom name when reset to the item's default name.
                item.custom_name = (name != item.name()).then_some(name);
            }
            // Update or clear a group's custom name after confirming it exists.
            Layer::Group(group) => {
                self.layer_reference(layer)
                    .ok_or(tr!(SelectedItemMissing))?;
                // Choice: remove stored entry when reset to the default group label.
                if name == tr!(GroupId, group = group) {
                    self.group_names.remove(&group);
                // Store the custom group name otherwise.
                } else {
                    self.group_names.insert(group, name);
                }
            }
        }
        Ok(())
    }

    /// Expands `element` into its full group selection in `&self`, or just itself if ungrouped.
    /// - `element`: clicked or reference element to expand.
    pub fn selection_unit(&self, element: Element) -> Vec<Element> {
        // Return only the element when it does not belong to a group.
        let Some(group) = self.group_of(element) else {
            return vec![element];
        };
        // Choice: append `element` last so it stays the primary reference item.
        self.items
            .iter()
            .filter(|item| item.group == Some(group) && item.element() != element)
            .map(Item::element)
            .chain(std::iter::once(element))
            .collect()
    }

    /// Reports whether every element in `selection` shares one group in `&self`.
    /// - `selection`: slice of selected elements to check.
    pub fn is_single_group(&self, selection: &[Element]) -> bool {
        self.selection_group(selection).is_some()
    }

    /// Returns the shared group ID of `selection` in `&self`, if all elements belong to it.
    /// - `selection`: slice of selected elements to inspect.
    fn selection_group(&self, selection: &[Element]) -> Option<i32> {
        let (&first, others) = selection.split_first()?;
        let group = self.group_of(first)?;
        // Verify every remaining element belongs to the same group as the first.
        others
            .iter()
            .all(|&element| self.group_of(element) == Some(group))
            .then_some(group)
    }

    /// Returns whether aspect-ratio locking is enabled for `selection` in `&self`.
    /// - `selection`: slice representing the background, one item, or a single group.
    pub fn aspect_lock(&self, selection: &[Element]) -> Option<bool> {
        match selection {
            // Read aspect lock from the background layer.
            [Element::Background] => self
                .background
                .as_ref()
                .map(|background| background.aspect_locked),
            // Read aspect lock directly from a single selected item.
            [element] => self.item(*element).map(|item| item.aspect_locked),
            // Choice: treat groups as locked by default unless listed in `unlocked_groups`.
            _ => self
                .selection_group(selection)
                .map(|group| !self.unlocked_groups.contains(&group)),
        }
    }

    /// Updates aspect-ratio locking for `selection` in `&mut self`.
    /// - `selection`: slice representing the background, one item, or a single group.
    /// - `locked`: `true` to preserve aspect ratio, or `false` to allow free scaling.
    pub fn set_aspect_lock(&mut self, selection: &[Element], locked: bool) {
        match selection {
            // Update the background aspect-lock flag when present.
            [Element::Background] => {
                if let Some(background) = &mut self.background {
                    background.aspect_locked = locked;
                }
            }
            // Update a single item's aspect-lock flag when present.
            [element] => {
                if let Some(item) = self.item_mut(*element) {
                    item.aspect_locked = locked;
                }
            }
            // Update the unlocked-group set when the selection forms a single group.
            _ => {
                if let Some(group) = self.selection_group(selection) {
                    // Remove the group from the unlocked set when locking it.
                    if locked {
                        self.unlocked_groups.remove(&group);
                    // Record the group as unlocked otherwise.
                    } else {
                        self.unlocked_groups.insert(group);
                    }
                }
            }
        }
    }

    /// Yields the IDs of all groups with aspect-ratio locking disabled in `&self`.
    pub fn unlocked_groups(&self) -> impl Iterator<Item = i32> + '_ {
        self.unlocked_groups.iter().copied()
    }

    /// Replaces the unlocked-group set in `&mut self`, keeping only existing groups.
    /// - `groups`: group IDs whose aspect-ratio locking should be disabled.
    pub fn restore_unlocked_groups(&mut self, groups: Vec<i32>) {
        // Choice: discard IDs that no longer belong to any item in the theme.
        let existing: HashSet<_> = self.items.iter().filter_map(|item| item.group).collect();
        self.unlocked_groups = groups
            .into_iter()
            .filter(|group| existing.contains(group))
            .collect();
    }

    /// Returns the union bounds of `selection` in `&self` when it contains multiple grouped items.
    /// - `selection`: slice of selected elements to measure.
    pub fn selected_group_bounds(&self, selection: &[Element]) -> Option<Rect> {
        // Require at least two elements belonging to the same group.
        if selection.len() < 2 || !self.is_single_group(selection) {
            return None;
        }
        self.selection_bounds(selection)
    }

    /// Returns the union bounding `Rect` covering all existing elements in `selection` from `&self`.
    /// - `selection`: slice of selected elements to combine.
    pub fn selection_bounds(&self, selection: &[Element]) -> Option<Rect> {
        selection
            .iter()
            .filter_map(|&element| self.rect(element))
            .reduce(Rect::union)
    }

    /// Updates position or size of `selection` in `&mut self` from a geometry field edit.
    /// - `selection`: slice of selected elements to move or resize.
    /// - `field`: `GeometryField` being edited.
    /// - `value`: new integer value for `field`.
    /// - `aspect_locked`: `true` to scale both axes proportionally.
    pub fn edit_geometry(
        &mut self,
        selection: &[Element],
        field: GeometryField,
        value: i32,
        aspect_locked: bool,
    ) -> Result<(), &'static str> {
        let originals = self.element_rects(selection);
        // Fail if any selected element is missing from the theme.
        if originals.len() != selection.len() {
            return Err(tr!(SelectedItemMissing));
        }
        let bounds = originals
            .iter()
            .map(|&(_, rect)| rect)
            .reduce(Rect::union)
            .ok_or(tr!(SelectItemOrGroup))?;
        // Skip work when the requested value matches the current bounds.
        if field.value(bounds) == value {
            return Ok(());
        }
        let mut target = bounds;
        field.set(&mut target, value);
        // Reject zero or negative resulting dimensions.
        if target.size.width < 1 || target.size.height < 1 {
            return Err(tr!(PositiveDimensions));
        }
        let screen = self.profile.size();
        let factor = field.scale_factor(bounds.size, value);
        // Handle background edits separately because backgrounds use larger limits and clamping.
        if selection == [Element::Background] {
            // Preserve aspect ratio when resizing the background with lock enabled.
            if aspect_locked && let Some(factor) = factor {
                target.size = Size::new(
                    scaled(bounds.size.width, factor).max(1),
                    scaled(bounds.size.height, factor).max(1),
                );
            }
            // Enforce the maximum background dimension limit.
            if target.size.width > MAX_BACKGROUND_SIZE || target.size.height > MAX_BACKGROUND_SIZE {
                return Err(tr!(BackgroundLimit));
            }
            // Reject background positions or sizes that exceed allowed bounds.
            if target.clamped_background(screen) != target {
                return Err(tr!(BackgroundOutOfBounds));
            }
            self.set_rect(Element::Background, target);
            return Ok(());
        }
        // Reject foreground selections whose target bounds fall outside the screen.
        if target.clamped(screen, Size::new(1, 1)) != target {
            return Err(tr!(SelectionOutOfBounds));
        }
        // Translate the selection without scaling when the edited field is a position.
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
        // Use uniform scaling when locked, or independent axis ratios otherwise.
        let (sx, sy) = if aspect_locked {
            (factor, factor)
        } else {
            (
                f64::from(target.size.width) / f64::from(bounds.size.width),
                f64::from(target.size.height) / f64::from(bounds.size.height),
            )
        };

        // Validate every scaled element before mutating any item so edits stay atomic.
        let planned = originals
            .into_iter()
            .map(|(element, original)| {
                let item = self.item(element).ok_or(tr!(SelectedItemMissing))?;
                let rect = original.scaled_from(bounds.position, sx, sy);
                let fitted = rect.clamped(screen, item.minimum_size());
                // Distinguish screen overflow from shrinking below an item's minimum size.
                if fitted.size != rect.size {
                    // Report out-of-bounds when the scaled size exceeds the screen.
                    if rect.size.width > screen.width || rect.size.height > screen.height {
                        return Err(tr!(SelectionOutOfBounds));
                    }
                    // Otherwise report that an item would shrink below its minimum size.
                    return Err(tr!(DimensionTooSmall));
                }
                // Reject elements whose scaled position extends outside the screen.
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

    /// Combines all items in `selection` (and their existing groups) into one group in `&mut self`.
    /// - `selection`: slice of foreground elements to group together.
    pub fn group_selection(&mut self, selection: &[Element]) -> Result<(), &'static str> {
        let selected: HashSet<_> = selection.iter().copied().collect();
        // Require at least two distinct existing foreground items.
        if selected.len() < 2 || !selected.iter().all(|&element| self.item(element).is_some()) {
            return Err(tr!(SelectTwoToGroup));
        }
        // Leave existing membership and metadata untouched when already one group.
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
        // Choice: carry over the custom name when expanding a single existing group.
        if previous_groups.len() == 1
            && let Some(previous_group) = previous_groups.iter().next()
            && let Some(name) = self.group_names.remove(previous_group)
        {
            self.group_names.insert(group, name);
        }
        self.group_names
            .retain(|group, _| !previous_groups.contains(group));
        for item in &mut self.items {
            // Reassign selected items and any members merged from previous groups.
            if selected.contains(&item.element())
                || item.group.is_some_and(|id| previous_groups.contains(&id))
            {
                item.group = Some(group);
            }
        }
        Ok(())
    }

    /// Duplicates `selection` and any groups it touches in `&mut self`, returning the new elements.
    /// - `selection`: slice of foreground elements to duplicate.
    pub fn duplicate_selection(
        &mut self,
        selection: &[Element],
    ) -> Result<Vec<Element>, &'static str> {
        let selected: HashSet<_> = selection.iter().copied().collect();
        // Disallow duplicating the background layer.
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
                // Include directly selected items plus full membership of touched groups.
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
        // Choice: offset copies by up to `10` px, flipping direction if less room exists ahead.
        let offset = |before: i32, after: i32| {
            // Shift backward when the far edge is tight and the near edge has more room.
            if after < 10 && before > after {
                -before.min(10)
            // Otherwise shift forward within the remaining margin.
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
            // Preserve the unlocked aspect-ratio setting on duplicated groups.
            if self.unlocked_groups.contains(&group) {
                self.unlocked_groups.insert(copy);
            }
            // Copy any custom group name onto the new group ID.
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
            // Choice: append the duplicate of `selection.last()` last to keep it as reference.
            if selection.last() == Some(&original) {
                reference = Some(copy);
            // Push all other duplicates in their original stacking order.
            } else {
                copies.push(copy);
            }
        }
        copies.extend(reference);
        Ok(copies)
    }

    /// Yields unused positive group identifiers for `&self`.
    fn available_group_ids(&self) -> impl Iterator<Item = i32> + use<> {
        let occupied: HashSet<_> = self.items.iter().filter_map(|item| item.group).collect();
        // Choice: start group IDs at `1` and skip values already assigned to items.
        (1..=i32::MAX).filter(move |id| !occupied.contains(id))
    }

    /// Clears group membership and metadata for all groups touched by `selection` in `&mut self`.
    /// - `selection`: elements whose groups should be dissolved.
    pub fn ungroup_selection(&mut self, selection: &[Element]) {
        let groups = self.selection_groups(selection);
        self.unlocked_groups.retain(|group| !groups.contains(group));
        self.group_names.retain(|group, _| !groups.contains(group));
        for item in &mut self.items {
            // Detach items belonging to any removed group.
            if item.group.is_some_and(|id| groups.contains(&id)) {
                item.group = None;
            }
        }
    }

    /// Collects the distinct group identifiers owned by elements in `selection` on `&self`.
    /// - `selection`: elements to inspect for group membership.
    fn selection_groups(&self, selection: &[Element]) -> HashSet<i32> {
        selection
            .iter()
            .filter_map(|&element| self.group_of(element))
            .collect()
    }

    /// Deletes `element` from `&mut self` unless it is locked, dissolving any resulting singleton group.
    /// - `element`: background or item element to remove.
    pub fn remove(&mut self, element: Element) {
        // Guard against removing locked elements.
        if self.is_element_locked(element) {
            return;
        }
        // Dispatch removal between the background slot and the item stack.
        match element {
            // Clear the optional background layer.
            Element::Background => self.background = None,
            // Remove the matching item from the layer stack.
            Element::Item(_) => {
                // Return early if the item is no longer present.
                let Some(index) = self.items.iter().position(|item| item.element() == element)
                else {
                    return;
                };
                // Clean up the item's former group if fewer than two members remain.
                if let Some(group) = self.items.remove(index).group {
                    self.dissolve_small_group(group);
                }
            }
        }
    }

    /// Removes `group` from `&mut self` when fewer than two items still belong to it.
    /// - `group`: identifier of the group to check and potentially dissolve.
    fn dissolve_small_group(&mut self, group: i32) {
        let mut remaining = self
            .items
            .iter_mut()
            .filter(|item| item.group == Some(group));
        let first = remaining.next();
        // Dissolve empty or single-item groups so groups always represent two or more layers.
        if remaining.next().is_none() {
            // Detach the sole remaining member if one exists.
            if let Some(item) = first {
                item.group = None;
            }
            self.unlocked_groups.remove(&group);
            self.group_names.remove(&group);
        }
    }

    /// Reorders `source` within the layer stack of `&mut self` according to `destination` and returns whether it moved.
    /// - `source`: item or group layer being dragged.
    /// - `destination`: target drop position and grouping behavior.
    pub fn move_layer(&mut self, source: Layer, destination: LayerDrop) -> bool {
        // Abort when the source layer has no matching items.
        let Some(first) = self.items.iter().find(|item| source.contains(item)) else {
            return false;
        };
        // Resolve the anchor layer, relative side, and destination group.
        let (anchor, above, mut group) = match destination {
            // Insert directly above or below the target layer, inheriting a target item's group.
            LayerDrop::Above(target) | LayerDrop::Below(target) => {
                // Keep groups ungrouped when dropping beside another group.
                let group = match target {
                    // Inherit the target item's group when present.
                    Layer::Item(element) => self.group_of(element),
                    // Drops next to a group remain top-level.
                    Layer::Group(_) => None,
                };
                (
                    Some(target),
                    matches!(destination, LayerDrop::Above(_)),
                    group,
                )
            }
            // Drop an item onto another item to share or create a group.
            LayerDrop::OntoItem(element) => {
                // Disallow nesting a whole group inside another item's group.
                if matches!(source, Layer::Group(_)) {
                    return false;
                }
                (Some(Layer::Item(element)), true, self.group_of(element))
            }
            // Append the moved layer at the top of the target group.
            LayerDrop::IntoGroup(group) => (Some(Layer::Group(group)), true, Some(group)),
            // Move the layer to the bottom of the stack outside any group.
            LayerDrop::Bottom => (None, false, None),
        };
        // Reject self-drops and attempts to nest a group inside another group.
        if anchor == Some(source) || (matches!(source, Layer::Group(_)) && group.is_some()) {
            return false;
        }
        // Compute the raw insertion index in the current stack order.
        let boundary = match anchor {
            // Place relative to the anchor's frontmost item.
            Some(target) => {
                // Abort if the anchor layer no longer exists.
                let Some(front) = self.items.iter().rposition(|item| target.contains(item)) else {
                    return false;
                };
                // Insert immediately after the frontmost item when placing above.
                if above {
                    front + 1
                // Keep a group together behind its frontmost position when placing below.
                } else if matches!(target, Layer::Group(_)) {
                    // The tree places a group at its frontmost layer, even if an old stack splits it.
                    self.items[..front]
                        .iter()
                        .rposition(|item| !target.contains(item) && !source.contains(item))
                        .map_or(0, |index| index + 1)
                // Insert directly before the target item when placing below.
                } else {
                    front
                }
            }
            // Place at the very bottom of the stack.
            None => 0,
        };
        // Choice: keep untouched layers in their original order because old projects may have interleaved groups.
        let insertion = self.items[..boundary]
            .iter()
            .filter(|item| !source.contains(item))
            .count();
        let old_group = first.group;
        // Allocate a new group when dropping an item onto an ungrouped item.
        if let LayerDrop::OntoItem(element) = destination
            && group.is_none()
        {
            // Abort if no group ID is left or the target item disappeared.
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
        // Update group membership only when moving a single item layer.
        if matches!(source, Layer::Item(_)) {
            moved[0].group = group;
        }
        self.items.splice(insertion..insertion, moved);
        // Dissolve the previous group if moving an item out left fewer than two members.
        if let Layer::Item(_) = source
            && let Some(old_group) = old_group
            && Some(old_group) != group
        {
            self.dissolve_small_group(old_group);
        }
        true
    }

    /// Sets the fill alpha for the shape referenced by `element` on `&mut self`.
    /// - `element`: target element expected to contain a shape.
    /// - `alpha`: new opacity value in `0..=255`.
    pub fn set_shape_alpha(&mut self, element: Element, alpha: u8) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Update alpha only when the item is a shape.
        if let Content::Shape(_, style) = &mut item.content {
            style.alpha = alpha;
        }
        Ok(())
    }

    /// Sets the clamped corner radius for a square shape referenced by `element` on `&mut self`.
    /// - `element`: target element expected to contain a `Shape::Square`.
    /// - `corner_radius`: requested corner radius clamped to `0..=MAX_CORNER_RADIUS`.
    pub fn set_shape_corner_radius(
        &mut self,
        element: Element,
        corner_radius: i32,
    ) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Apply corner rounding only to square shapes.
        if let Content::Shape(Shape::Square, style) = &mut item.content {
            // Choice: clamp to `MAX_CORNER_RADIUS` so the geometry stays valid.
            style.corner_radius = corner_radius.clamp(0, MAX_CORNER_RADIUS);
        }
        Ok(())
    }

    /// Replaces the canvas backdrop fill mode on `&mut self`.
    /// - `backdrop`: new `BackdropFill` value to store.
    pub fn set_backdrop_fill(&mut self, backdrop: BackdropFill) {
        self.backdrop = backdrop;
    }

    /// Sets the clamped dim overlay opacity on `&mut self`'s background image, if present.
    /// - `dim_opacity`: requested dim opacity capped at `MAX_DIM_OPACITY`.
    pub fn set_background_dim(&mut self, dim_opacity: u8) {
        // Apply the opacity only when a background layer exists.
        if let Some(bg) = self.background.as_mut() {
            // Choice: cap dimming at `MAX_DIM_OPACITY` to keep the background visible.
            bg.dim_opacity = dim_opacity.min(MAX_DIM_OPACITY);
        }
    }

    /// Sets the clamped blur radius on `&mut self`'s background image, if present.
    /// - `blur_radius`: requested blur radius capped at `MAX_BLUR_RADIUS`.
    pub fn set_background_blur(&mut self, blur_radius: u8) {
        // Apply the blur radius only when a background layer exists.
        if let Some(bg) = self.background.as_mut() {
            // Choice: cap blur at `MAX_BLUR_RADIUS` to bound rendering cost.
            bg.blur_radius = blur_radius.min(MAX_BLUR_RADIUS);
        }
    }

    /// Inserts an image layer centered near `center` into `&mut self` and returns its element handle.
    /// - `asset`: decoded image asset to place.
    /// - `center`: desired center point on the canvas.
    /// - `name`: optional display name applied only if it passes `valid_label`.
    pub fn place_image(
        &mut self,
        asset: ImageAsset,
        center: Point,
        name: Option<String>,
    ) -> Element {
        let screen = self.profile.size();
        // Choice: floor dimensions at `1` to prevent division by zero.
        let iw = asset.pixbuf().width().max(1);
        let ih = asset.pixbuf().height().max(1);
        // Choice: fit new images within half the screen (at least `16` px) without upscaling.
        let max_w = (screen.width / 2).max(16);
        let max_h = (screen.height / 2).max(16);
        let scale = (f64::from(max_w) / f64::from(iw))
            .min(f64::from(max_h) / f64::from(ih))
            .min(1.0);
        // Choice: enforce an `8` px minimum side so the placed image stays selectable.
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
        // Choice: lock aspect ratio by default for image layers.
        item.aspect_locked = true;
        // Keep the suggested name only when it satisfies label validation rules.
        item.custom_name = name.filter(|n| valid_label(n));
        self.push_item(item)
    }

    /// Loads a supported image file from `path`, scales it if needed, and places it on `&mut self`.
    /// - `path`: filesystem path to a PNG, JPEG, or SVG file.
    /// - `center`: desired center point for the placed layer.
    pub fn load_image_layer(&mut self, path: &Path, center: Point) -> Result<Element, String> {
        // Reject directories and missing files before reading image metadata.
        if !path.is_file() {
            return Err(tr!(DropSupportedFile).into());
        }
        // Accept only PNG, JPEG, and SVG formats reported by `Pixbuf::file_info`.
        let (_, width, height) = Pixbuf::file_info(path)
            .filter(|(format, _, _)| {
                matches!(format.name().as_deref(), Some("png" | "jpeg" | "svg"))
            })
            .ok_or(tr!(UnreadableImage))?;
        // Choice: limit decoded size to the larger screen dimension capped at `IMAGE_SIZE`.
        let max_side = self
            .profile
            .size()
            .width
            .max(self.profile.size().height)
            .min(IMAGE_SIZE);
        // Load directly when within bounds; otherwise downscale while preserving aspect ratio.
        let image = if width.max(height) <= max_side {
            Pixbuf::from_file(path)
        // Downscale oversized images on load to avoid excessive memory usage.
        } else {
            Pixbuf::from_file_at_scale(path, max_side, max_side, true)
        }
        .map_err(|error| tr!(ReadImageError, error = error))?;
        // Derive a default layer name from the file stem when it passes label validation.
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .filter(|s| valid_label(s));
        Ok(self.place_image(ImageAsset::from_pixbuf(image), center, name))
    }

    /// Sets the opacity of an image layer referenced by `element` on `&mut self`.
    /// - `element`: target element expected to contain an image.
    /// - `opacity`: new opacity value in `0..=255`.
    pub fn set_image_opacity(&mut self, element: Element, opacity: u8) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Update opacity only when the item is an image layer.
        if let Content::Image { opacity: current, .. } = &mut item.content {
            *current = opacity;
        }
        Ok(())
    }

    /// Inserts a custom metric widget centered at `center` on `&mut self` and returns its element handle.
    /// - `sensor`: custom sensor configuration to insert.
    /// - `center`: desired center point on the canvas.
    pub fn place_custom_metric(&mut self, sensor: CustomSensor, center: Point) -> Element {
        // Choice: pick default widget dimensions tailored to each presentation style.
        let size = match sensor.presentation {
            // Compact label/value readout box.
            Presentation::Value => Size::new(152, 54),
            // Wide horizontal progress bar layout.
            Presentation::Bar => Size::new(190, 46),
            // Square bounds for a circular radial gauge.
            Presentation::Radial => Size::new(112, 112),
            // Wide area suitable for a sparkline history chart.
            Presentation::History => Size::new(200, 72),
        };
        let screen = self.profile.size();
        // Clamp default widget dimensions to the active screen size.
        let rect = Rect::centered(
            center,
            Size::new(size.width.min(screen.width), size.height.min(screen.height)),
        );
        self.insert(Content::CustomMetric(sensor), rect, DEFAULT_FOREGROUND)
    }

    /// Renames the custom sensor referenced by `element` on `&mut self` after trimming and validating `name`.
    /// - `element`: target element expected to contain a custom metric.
    /// - `name`: proposed sensor name, which must be valid and not `"INTERVAL"`.
    pub fn set_custom_sensor_name(&mut self, element: Element, name: &str) -> Result<(), String> {
        let clean = name.trim();
        // Reject invalid labels and the reserved `"INTERVAL"` sensor name.
        if !valid_label(clean) || clean == "INTERVAL" {
            return Err(tr!(LayerNameLength).into());
        }
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Update the sensor name only when the item is a custom metric.
        if let Content::CustomMetric(sensor) = &mut item.content {
            sensor.name = clean.to_owned();
        }
        Ok(())
    }

    /// Updates the trimmed sample text of the custom sensor referenced by `element` on `&mut self`.
    /// - `element`: target element expected to contain a custom metric.
    /// - `sample`: preview sample string to assign.
    pub fn set_custom_sensor_sample(
        &mut self,
        element: Element,
        sample: &str,
    ) -> Result<(), String> {
        let clean = sample.trim();
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Update the sample string only when the item is a custom metric.
        if let Content::CustomMetric(sensor) = &mut item.content {
            sensor.sample = clean.to_owned();
        }
        Ok(())
    }

    /// Changes the display presentation of the custom sensor referenced by `element` on `&mut self`.
    /// - `element`: target element expected to contain a custom metric.
    /// - `presentation`: new `Presentation` variant to apply.
    pub fn set_custom_sensor_presentation(
        &mut self,
        element: Element,
        presentation: Presentation,
    ) -> Result<(), String> {
        let item = self.item_mut(element).ok_or(tr!(SelectedItemMissing))?;
        // Update the presentation only when the item is a custom metric.
        if let Content::CustomMetric(sensor) = &mut item.content {
            sensor.presentation = presentation;
        }
        Ok(())
    }

    /// Yields pairs of distinct visible non-decorative items in `&self` whose rectangles intersect.
    pub fn overlaps(&self) -> impl Iterator<Item = (&Item, &Item)> {
        self.items.iter().enumerate().flat_map(|(index, item)| {
            self.items[index + 1..]
                .iter()
                // Choice: ignore hidden items, shapes, and images when reporting overlaps.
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

    /// Moves `element` to `rect` on `&mut self` with optional alignment and grid snapping, returning active guides.
    /// - `element`: background or item element to move.
    /// - `rect`: desired destination rectangle before snapping and clamping.
    /// - `grid_step`: optional grid spacing in pixels used for non-background snapping.
    pub fn move_element_with_grid(
        &mut self,
        element: Element,
        mut rect: Rect,
        grid_step: Option<i32>,
    ) -> Guides {
        // Leave locked elements untouched and emit no guides.
        if self.is_element_locked(element) {
            return Guides::default();
        }
        // Choice: allow the background to move across the full screen without item snapping,
        // while items snap inside the visible bounds.
        let (extent, snap_to_items) = if element == Element::Background {
            (self.profile.size(), false)
        // Use visible bounds and item anchors for foreground layers.
        } else {
            (self.profile.visible_size(), true)
        };
        let others = || {
            self.items
                .iter()
                // Skip hidden items and the moved element itself when gathering snap anchors.
                .filter(|item| snap_to_items && item.visible && item.element() != element)
                .map(|item| item.rect)
        };
        let (x, snap_x) = snap_axis(
            rect.position.x,
            rect.size.width,
            extent.width,
            others().flat_map(|other| anchors(other.position.x, other.size.width)),
            // Disable grid snapping when moving the background layer.
            grid_step.filter(|_| element != Element::Background),
        );
        let (y, snap_y) = snap_axis(
            rect.position.y,
            rect.size.height,
            extent.height,
            others().flat_map(|other| anchors(other.position.y, other.size.height)),
            // Disable grid snapping when moving the background layer.
            grid_step.filter(|_| element != Element::Background),
        );
        rect.position = Point { x, y };
        let adjusted = self.set_rect(element, rect);
        Guides {
            // Suppress a guide if clamping pushed the element off the snapped coordinate.
            x: snap_x.filter(|_| adjusted.position.x == x),
            y: snap_y.filter(|_| adjusted.position.y == y),
        }
    }

    /// Aligns or resizes all earlier elements in `selection` relative to the last element on `&mut self`.
    /// - `selection`: elements to arrange, with the final element serving as the reference.
    /// - `operation`: alignment or size-matching operation to perform.
    pub fn arrange(
        &mut self,
        selection: &[Element],
        operation: ObjectOperation,
    ) -> Result<(), &'static str> {
        // Require a reference element plus at least one target element.
        let Some((reference, others @ [_, ..])) = selection.split_last() else {
            return Err(tr!(SelectMultiple));
        };
        let reference = self.item(*reference).ok_or(tr!(ReferenceMissing))?.rect;

        let screen = self.profile.size();
        // Choice: validate all target rectangles before mutating any item so failures are atomic.
        let mut planned = Vec::with_capacity(others.len());
        for &element in others {
            let item = self.item(element).ok_or(tr!(SelectedItemMissing))?;
            let mut rect = item.rect;
            // Compute the candidate position or size from the reference rectangle.
            match operation {
                // Align along the requested horizontal edge or center.
                ObjectOperation::Horizontal(edge) => {
                    rect.position.x = reference.position.x + edge.offset(reference.size.width)
                        - edge.offset(rect.size.width);
                }
                // Align along the requested vertical edge or center.
                ObjectOperation::Vertical(edge) => {
                    rect.position.y = reference.position.y + edge.offset(reference.size.height)
                        - edge.offset(rect.size.height);
                }
                // Match only width to the reference element.
                ObjectOperation::SameWidth => rect.size.width = reference.size.width,
                // Match only height to the reference element.
                ObjectOperation::SameHeight => rect.size.height = reference.size.height,
                // Match both width and height to the reference element.
                ObjectOperation::SameSize => rect.size = reference.size,
            }
            let fitted = rect.clamped(screen, item.minimum_size());
            // Fail if the reference size cannot satisfy the item's minimum or screen bounds.
            if fitted.size != rect.size {
                return Err(tr!(ReferenceTooSmall));
            }
            // Fail if alignment would move the element outside the screen boundaries.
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

    /// Evenly distributes interior elements of `selection` along `axis` between the outermost ones on `&mut self`.
    /// - `selection`: elements to distribute, requiring at least three items.
    /// - `axis`: horizontal or vertical distribution axis.
    pub fn distribute(&mut self, selection: &[Element], axis: Axis) -> Result<(), &'static str> {
        // Require at least three elements so there is at least one interior gap to adjust.
        if selection.len() < 3 {
            return Err(tr!(SelectThreeToDistribute));
        }
        // Extract start coordinate and length along the selected axis.
        let geometry = |rect: Rect| match axis {
            // Project onto X position and width.
            Axis::Horizontal => (rect.position.x, rect.size.width),
            // Project onto Y position and height.
            Axis::Vertical => (rect.position.y, rect.size.height),
        };
        let mut ordered: Vec<_> = self
            .items
            .iter()
            // Keep only items included in the selection slice.
            .filter(|item| selection.contains(&item.element()))
            .map(|item| (item.element(), item.rect))
            .collect();
        // Abort when any selected element could not be found among items.
        if ordered.len() != selection.len() {
            return Err(tr!(SelectedItemMissing));
        }
        // Choice: order by leading edge along the distribution axis before measuring gaps.
        ordered.sort_by_key(|&(_, rect)| geometry(rect).0);
        let last_index = ordered.len() - 1;
        let (first_start, first_length) = geometry(ordered[0].1);
        let (last_start, last_length) = geometry(ordered[last_index].1);
        let mut free_space = last_start + last_length - first_start;
        for &(_, rect) in &ordered {
            free_space -= geometry(rect).1;
            // Fail when the elements do not fit within the outer span without overlapping.
            if free_space < 0 {
                return Err(tr!(InsufficientDistributionSpace));
            }
        }

        let gap_count = last_index as i32;
        let mut packed_start = first_start + first_length;
        for (index, &(element, mut rect)) in ordered[1..last_index].iter().enumerate() {
            // Choice: spread leftover pixels evenly so consecutive gaps differ by at most one pixel.
            let start = packed_start + free_space * (index as i32 + 1) / gap_count;
            packed_start += geometry(rect).1;
            // Write back only the coordinate along the distributed axis.
            match axis {
                // Update X position for horizontal distribution.
                Axis::Horizontal => rect.position.x = start,
                // Update Y position for vertical distribution.
                Axis::Vertical => rect.position.y = start,
            }
            self.set_rect(element, rect);
        }
        Ok(())
    }

    /// Translates every element in `originals` by `delta` on `&mut self`, keeping the group within screen bounds.
    /// - `originals`: starting `(Element, Rect)` pairs captured when the drag began.
    /// - `delta`: requested pixel offset from the original positions.
    pub fn move_group(&mut self, originals: &[(Element, Rect)], mut delta: Point) {
        // Abort the entire move if any participating element is locked.
        if originals
            .iter()
            .any(|&(element, _)| self.is_element_locked(element))
        {
            return;
        }
        // Allow a lone background layer to move freely with saturating arithmetic.
        if let &[(Element::Background, mut rect)] = originals {
            rect.position.x = rect.position.x.saturating_add(delta.x);
            rect.position.y = rect.position.y.saturating_add(delta.y);
            self.set_rect(Element::Background, rect);
            return;
        }
        // Return early when there are no elements to move.
        let Some(bounds) = originals.iter().map(|&(_, rect)| rect).reduce(Rect::union) else {
            return;
        };
        let screen = self.profile.size();
        // Choice: clamp delta against the union bounds so relative spacing stays intact inside the screen.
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

    /// Scales every element in `originals` relative to `bounds`'s top-left anchor on `&mut self`.
    /// - `bounds`: union rectangle defining the scaling anchor and reference size.
    /// - `originals`: starting `(Element, Rect)` pairs captured when resizing began.
    /// - `delta`: pointer displacement from the bottom-right corner.
    /// - `aspect_locked`: whether to apply uniform scaling along both axes.
    pub fn resize_group(
        &mut self,
        bounds: Rect,
        originals: &[(Element, Rect)],
        delta: Point,
        aspect_locked: bool,
    ) {
        // Abort resizing if any element in the group is locked.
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
        // Choice: derive lower scale bounds from the strictest member minimum size ratio.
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
        // Apply a shared clamped scale factor when aspect ratio is locked.
        let (sx, sy) = if aspect_locked {
            let factor = corner_scale(bounds.size, delta).clamp(min_x.max(min_y), max_x.min(max_y));
            (factor, factor)
        // Otherwise clamp each axis independently.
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

    /// Resizes `element` from `original` by `delta` on `&mut self`, honoring lock state and optional aspect lock.
    /// - `element`: background or item element to resize.
    /// - `original`: rectangle captured when resizing began.
    /// - `delta`: pointer displacement from the bottom-right corner.
    /// - `aspect_locked`: whether to preserve the original aspect ratio.
    pub fn resize_element(
        &mut self,
        element: Element,
        original: Rect,
        delta: Point,
        aspect_locked: bool,
    ) {
        // Leave locked elements unchanged.
        if self.is_element_locked(element) {
            return;
        }
        // Delegate item resizing to `resize_group` to share clamping logic.
        if element != Element::Background {
            self.resize_group(original, &[(element, original)], delta, aspect_locked);
            return;
        }
        let mut rect = original;
        // Scale the background proportionally when aspect lock is enabled.
        if aspect_locked {
            let largest = f64::from(original.size.width.max(original.size.height));
            // Choice: clamp the largest side between `12` px and `MAX_BACKGROUND_SIZE`.
            let factor = corner_scale(original.size, delta)
                .clamp(12.0 / largest, f64::from(MAX_BACKGROUND_SIZE) / largest);
            rect.size = Size::new(
                scaled(original.size.width, factor).max(1),
                scaled(original.size.height, factor).max(1),
            );
        // Otherwise resize width and height independently within `1..=MAX_BACKGROUND_SIZE`.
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

    /// Clamps and stores `rect` on `element` in `&mut self`, returning the resulting rectangle.
    /// - `element`: target background or item element.
    /// - `rect`: proposed rectangle to clamp and assign.
    fn set_rect(&mut self, element: Element, rect: Rect) -> Rect {
        let screen = self.profile.size();
        // Use background-specific clamping for the background layer and item clamping otherwise.
        match element {
            // Clamp against background limits and update the background slot if present.
            Element::Background => {
                let rect = rect.clamped_background(screen);
                // Store only when a background layer is currently set.
                if let Some(background) = self.background.as_mut() {
                    background.rect = rect;
                }
                rect
            }
            // Clamp against screen bounds and the item's minimum size.
            Element::Item(_) => {
                // Return the clamped rectangle when the item exists.
                if let Some(item) = self.item_mut(element) {
                    item.rect = rect.clamped(screen, item.minimum_size());
                    return item.rect;
                }
                rect
            }
        }
    }
}

/// Projects a corner drag `delta` onto the diagonal of `size` to compute a uniform scale factor.
/// - `size`: original bounding dimensions.
/// - `delta`: corner drag displacement in pixels.
fn corner_scale(size: Size, delta: Point) -> f64 {
    let width = f64::from(size.width);
    let height = f64::from(size.height);
    // Choice: orthogonal projection onto `(width, height)` yields smooth proportional scaling.
    1.0 + (width * f64::from(delta.x) + height * f64::from(delta.y))
        / (width * width + height * height)
}

/// Multiplies `value` by `ratio` and rounds to the nearest integer.
/// - `value`: original pixel dimension.
/// - `ratio`: multiplicative scale factor.
fn scaled(value: i32, ratio: f64) -> i32 {
    (f64::from(value) * ratio).round() as i32
}

/// Computes the smallest scale factor that fits `image` inside `screen` without clipping.
/// - `image`: source image dimensions.
/// - `screen`: target screen dimensions.
fn fit_ratio(image: Size, screen: Size) -> f64 {
    (f64::from(screen.width) / f64::from(image.width))
        .min(f64::from(screen.height) / f64::from(image.height))
}

/// Strips control characters and noncharacters from `text`, truncating to 120 characters.
/// - `text`: raw author string to sanitize.
pub(crate) fn sanitize_author(text: &str) -> Option<String> {
    // Choice: strip control chars and Unicode noncharacters and cap length at `120` chars.
    let cleaned: String = text
        .trim()
        .chars()
        .filter(|&c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .take(120)
        .collect();
    let trimmed = cleaned.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Returns whether `text` is a non-empty single-line label of at most 80 characters without unsafe chars.
/// - `text`: candidate label string to validate.
pub(crate) fn valid_label(text: &str) -> bool {
    // Choice: allow only ASCII spaces as whitespace, reject control/noncharacter code points, and cap at `80` chars.
    !text.trim().is_empty()
        && text.chars().count() <= 80
        && !text.chars().any(|character| {
            character.is_control()
                || (character.is_whitespace() && character != ' ')
                || matches!(character, '\u{fffe}' | '\u{ffff}')
        })
}

/// Replaces whitespace in `text` with ASCII spaces and returns it if it passes `valid_label`.
/// - `text`: raw label text to normalize and validate.
fn normalize_label(text: &str) -> Option<String> {
    // Reject control characters, line/paragraph separators, and Unicode noncharacters.
    if text
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{fffe}' | '\u{ffff}'))
    {
        return None;
    }
    let normalized: String = text
        .chars()
        // Collapse other whitespace characters into plain ASCII spaces.
        .map(|ch| if ch.is_whitespace() { ' ' } else { ch })
        .collect();
    valid_label(&normalized).then_some(normalized)
}

/// Returns whether `value` is a safe relative font path of at most 128 characters.
/// - `value`: candidate relative font path to validate.
pub fn valid_font_path(value: &str) -> bool {
    // Choice: reject empty, overly long (`> 128`), absolute, traversal (`..`), or delimiter/control characters.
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

/// Returns whether `value` is a non-empty date format string of at most 128 safe characters.
/// - `value`: candidate date format string to validate.
pub fn valid_date_format(value: &str) -> bool {
    // Choice: cap length at `128` chars and reject control, line separator, and noncharacter code points.
    !value.trim().is_empty()
        && value.chars().count() <= 128
        && !value.chars().any(|ch| {
            ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{fffe}' | '\u{ffff}')
        })
}

/// Returns the start, midpoint, and end coordinates along an axis for a span.
/// - `position`: leading coordinate of the span.
/// - `length`: span length along the axis.
fn anchors(position: i32, length: i32) -> [i32; 3] {
    [position, position + length / 2, position + length]
}

/// Snaps a span starting at `position` to the nearest anchor guide or grid line within 5 pixels.
/// - `position`: current leading coordinate of the span.
/// - `length`: span length along the axis.
/// - `extent`: container length providing outer and center guides.
/// - `others`: iterator of anchor coordinates contributed by other items.
/// - `grid_step`: optional positive grid spacing in pixels.
fn snap_axis(
    position: i32,
    length: i32,
    extent: i32,
    others: impl Iterator<Item = i32>,
    grid_step: Option<i32>,
) -> (i32, Option<i32>) {
    let offsets = [0, length / 2, length];
    // Choice: use a `5` px snap threshold and prefer the closest edge/center guide match.
    let best_guide = anchors(0, extent)
        .into_iter()
        .chain(others)
        .flat_map(|guide| offsets.map(|offset| (guide - offset, guide)))
        .filter(|(candidate, _)| (candidate - position).abs() <= 5)
        .min_by_key(|(candidate, _)| (candidate - position).abs());
    // Snap only leading or trailing edges to positive grid steps within the same `5` px threshold.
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
    // Pick the nearest snap candidate, breaking ties in favor of alignment guides.
    match (best_guide, best_grid) {
        // Prefer the grid line only when it is strictly closer than the best guide.
        (Some(g), Some(gr)) if (gr.0 - position).abs() < (g.0 - position).abs() => {
            (gr.0, Some(gr.1))
        }
        // Use the alignment guide when it exists and is at least as close as the grid.
        (Some(g), _) => (g.0, Some(g.1)),
        // Fall back to the grid snap when no guide is within threshold.
        (None, Some(gr)) => (gr.0, Some(gr.1)),
        // Leave the coordinate unchanged when nothing is within snap distance.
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
