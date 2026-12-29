use std::collections::HashMap;

use gtk::gdk_pixbuf::Pixbuf;

use crate::theme::Color;

type BucketMap = HashMap<(u8, u8, u8), (u64, u64, u64, u64)>;

/// Extracts up to `count` visually distinct dominant colors from an image.
/// - `pixbuf`: source image whose pixels are sampled.
/// - `count`: maximum number of dominant colors to return.
pub fn extract_dominant_colors(pixbuf: &Pixbuf, count: usize) -> Vec<Color> {
    // Return immediately when no colors are requested.
    if count == 0 {
        return Vec::new();
    }
    let width = pixbuf.width().max(0) as usize;
    let height = pixbuf.height().max(0) as usize;
    // Skip empty images to avoid unnecessary work.
    if width == 0 || height == 0 {
        return Vec::new();
    }
    // Choice: clamp channels to at least 3 and stride to non-negative values for safe indexing.
    let channels = pixbuf.n_channels().max(3) as usize;
    let has_alpha = pixbuf.has_alpha();
    let stride = pixbuf.rowstride().max(0) as usize;
    let bytes = pixbuf.read_pixel_bytes();
    let data = bytes.as_ref();

    // Choice: sample roughly a 48x48 grid to stay fast on large images.
    let step_x = (width / 48).max(1);
    let step_y = (height / 48).max(1);
    let mut buckets: BucketMap = HashMap::new();

    for y in (0..height).step_by(step_y) {
        let row_start = y * stride;
        for x in (0..width).step_by(step_x) {
            let idx = row_start + x * channels;
            // Guard against reading past the end of the pixel buffer.
            if idx + channels > data.len() {
                continue;
            }
            // Choice: ignore pixels with alpha below 64 so transparent backgrounds do not skew results.
            if has_alpha && channels >= 4 && data[idx + 3] < 64 {
                continue;
            }
            let r = data[idx];
            let g = data[idx + 1];
            let b = data[idx + 2];
            // Choice: quantize to 4 bits per channel for fast color clustering.
            let key = (r >> 4, g >> 4, b >> 4);
            let entry = buckets.entry(key).or_insert((0, 0, 0, 0));
            entry.0 += u64::from(r);
            entry.1 += u64::from(g);
            entry.2 += u64::from(b);
            entry.3 += 1;
        }
    }

    let mut ranked: Vec<(u64, Color)> = buckets
        .into_values()
        // Skip empty buckets before averaging channel totals.
        .filter(|entry| entry.3 > 0)
        .map(|(sr, sg, sb, n)| (n, [(sr / n) as u8, (sg / n) as u8, (sb / n) as u8]))
        .collect();
    // Choice: sort buckets by sample count descending so the most frequent shades are tried first.
    ranked.sort_by_key(|entry| std::cmp::Reverse(entry.0));

    let mut picked: Vec<Color> = Vec::with_capacity(count);
    for (_, color) in &ranked {
        // Choice: first pass enforces a minimum RGB distance of 48 for strongly distinct colors.
        if picked.iter().all(|other| color_distance(*color, *other) >= 48) {
            picked.push(*color);
            // Stop early once the requested number of colors is collected.
            if picked.len() == count {
                return picked;
            }
        }
    }
    // Fill remaining slots with closer shades if the strict pass found too few colors.
    if picked.len() < count {
        for (_, color) in &ranked {
            // Choice: second pass relaxes the minimum RGB distance to 20 to reach `count`.
            if picked.iter().all(|other| color_distance(*color, *other) >= 20) {
                picked.push(*color);
                // Stop as soon as enough colors have been gathered.
                if picked.len() == count {
                    break;
                }
            }
        }
    }
    picked
}

/// Computes the integer Euclidean distance between two RGB colors.
/// - `a`: first RGB color.
/// - `b`: second RGB color.
fn color_distance(a: Color, b: Color) -> u32 {
    let dr = i32::from(a[0]) - i32::from(b[0]);
    let dg = i32::from(a[1]) - i32::from(b[1]);
    let db = i32::from(a[2]) - i32::from(b[2]);
    // Choice: truncate the Euclidean RGB distance to `u32` as a simple separation threshold metric.
    ((dr * dr + dg * dg + db * db) as f64).sqrt() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::gdk_pixbuf::Colorspace;

    #[test]
    fn extracts_dominant_colors_from_solid_and_mixed_pixbufs() {
        let solid = Pixbuf::new(Colorspace::Rgb, false, 8, 16, 16).unwrap();
        solid.fill(0x11aa_55ff);
        let colors = extract_dominant_colors(&solid, 5);
        assert_eq!(colors, vec![[0x11, 0xaa, 0x55]]);

        let mixed = Pixbuf::new(Colorspace::Rgb, false, 8, 40, 20).unwrap();
        let stride = mixed.rowstride() as usize;
        let channels = mixed.n_channels() as usize;
        unsafe {
            let pixels = mixed.pixels();
            for y in 0..20usize {
                for x in 0..40usize {
                    let i = y * stride + x * channels;
                    let (r, g, b) = if x < 20 { (240, 40, 40) } else { (30, 140, 250) };
                    pixels[i] = r;
                    pixels[i + 1] = g;
                    pixels[i + 2] = b;
                }
            }
        }
        let colors = extract_dominant_colors(&mixed, 5);
        assert_eq!(colors.len(), 2);
        assert!(colors.contains(&[240, 40, 40]));
        assert!(colors.contains(&[30, 140, 250]));
    }
}
