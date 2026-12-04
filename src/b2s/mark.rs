//! Draw the DMD rectangles that a B2S file *already stores* onto its exported
//! images, so a `b2s extract --markdmd` run leaves a picture you can eyeball.
//!
//! The rectangles are not guessed. Native B2S files carry no DMD box at all
//! (only `DMDType`, `DMDDefaultLocation` at 0,0 and a `GrillHeight`); boxes
//! exist in files this tool has stamped, as `<DMD Target="..." X Y W H/>`.
//! We read those tags back with [`xml::probe`] and mark exactly what they say:
//!
//! - `Target="Backglass"` marks the `BackglassImage`, in backglass pixels,
//!   in yellow, labelled `Backglass DMD`;
//! - `Target="ScoreView"` marks the `DMDImage`, in DMDImage pixels,
//!   in magenta, labelled `ScoreView DMD`.
//!
//! The marks live on their own layer: the artwork is copied untouched, and a
//! fully transparent overlay of the same size carries the 1px outline, the
//! label and the chroma-key green. The green covers every pixel with
//! transparency inside the box (the DMD is a see-through cut-out, so that is
//! exactly where transparency belongs); it is laid down under the outline and
//! the label, which therefore stay in their marker colours.

use image::{GenericImageView, ImageBuffer, Rgba, RgbaImage};

use crate::b2s::Rect;
use crate::b2s::xml::{B2sFile, DmdTag};

/// Chroma-key green (`#00B140`), the green-screen colour.
const KEY: Rgba<u8> = Rgba([0x00, 0xB1, 0x40, 255]);
/// Marker yellow, the `Backglass` box and label.
const YELLOW: Rgba<u8> = Rgba([0xFF, 0xE5, 0x00, 255]);
/// Marker magenta, the `ScoreView` box and label. Distinct from yellow and
/// from the green, so both marks stay separable in one image.
const MAGENTA: Rgba<u8> = Rgba([0xFF, 0x00, 0xFF, 255]);

/// One image that [`mark`] annotated.
#[derive(Debug)]
pub struct Marked {
    /// the `<DMD Target="...">` this mark came from, e.g. `Backglass`
    pub target: String,
    /// the `<Images>` element whose payload was annotated, e.g. `BackglassImage`
    pub element: String,
    /// the rectangle drawn, in this image's pixels
    pub rect: Rect,
    /// pixels with transparency recoloured to chroma-key green
    pub keyed: u64,
}

/// The `<Images>` element a `<DMD>` target belongs to, lowercased to match the
/// names [`crate::b2s::extract`] writes. The two documented targets name their
/// image; anything else falls back to the backglass.
fn element_for_target(target: &str) -> &'static str {
    match target.to_ascii_lowercase().as_str() {
        "scoreview" => "dmdimage",
        _ => "backglassimage",
    }
}

/// The label drawn with the box, naming the target.
pub fn label_for_target(target: &str) -> String {
    format!("{} DMD", target.trim())
}

/// The colour of this target's mark.
pub fn color_for_target(target: &str) -> Rgba<u8> {
    match target.to_ascii_lowercase().as_str() {
        "scoreview" => MAGENTA,
        _ => YELLOW,
    }
}

/// The `<DMD>` tags of the file, de-duplicated per target (the parser keeps
/// them in document order; the first of a target wins).
pub fn dmd_tags(b2s: &B2sFile) -> Vec<DmdTag> {
    let mut out: Vec<DmdTag> = Vec::new();
    for tag in &b2s.dmds {
        if !out.iter().any(|t| t.target == tag.target) {
            out.push(tag.clone());
        }
    }
    out
}

/// Annotate one decoded image payload. The artwork is copied untouched; a
/// transparent overlay layer gets: chroma-key green on every pixel with
/// transparency inside `rect`, then the 1px outline of `rect` and the label
/// in `color` on top of the green. Returns the count of keyed pixels; an
/// undecodable payload is a soft error string.
pub fn mark_image(
    bytes: &[u8],
    rect: Rect,
    label: &str,
    color: Rgba<u8>,
) -> Result<(RgbaImage, u64), String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("decode: {e}"))?;
    let (w, h) = img.dimensions();
    let base: RgbaImage = img.to_rgba8();

    // the mark layer: fully transparent, same size as the artwork
    let mut layer: RgbaImage = ImageBuffer::from_pixel(w, h, Rgba([0, 0, 0, 0]));

    // clamp the tag's rectangle into the image: authors leave tags that run
    // past an edge, and a mark that vanishes off-canvas is worse than one
    // pinned to the visible corner
    let r = clamp(rect, w, h);
    let keyed = paint_key(&mut layer, &base, r);
    draw_box(&mut layer, r, color);
    draw_label(&mut layer, r, label, color);

    // composite: the layer is opaque wherever it was painted (key, outline,
    // label), so those pixels replace the artwork; its transparent pixels
    // leave the artwork untouched. `imageops::overlay` is not usable here -
    // it only copies fully opaque pixels.
    let mut out = base;
    for (x, y, px) in layer.enumerate_pixels().filter(|p| p.2[3] > 0) {
        out.put_pixel(x, y, *px);
    }
    Ok((out, keyed))
}

/// Annotate every image a file's `<DMD>` tags point at, decoding payloads
/// from `b2s` (which must have been probed with `want_images`). A tag whose
/// image is missing or undecodable is reported as a note, not a failure.
pub fn mark(b2s: &B2sFile) -> (Vec<Marked>, Vec<String>) {
    let mut marked = Vec::new();
    let mut notes = Vec::new();
    for tag in dmd_tags(b2s) {
        let element = element_for_target(&tag.target);
        let Some(bytes) = b2s
            .images
            .iter()
            .find(|i| i.element.eq_ignore_ascii_case(element))
            .and_then(|i| i.bytes.as_deref())
        else {
            notes.push(format!(
                "DMD Target=\"{}\": no {element} image in the file, nothing marked",
                tag.target
            ));
            continue;
        };
        let label = label_for_target(&tag.target);
        let color = color_for_target(&tag.target);
        match mark_image(bytes, tag.rect, &label, color) {
            Ok((_img, keyed)) => marked.push(Marked {
                target: tag.target.clone(),
                element: element.to_string(),
                rect: tag.rect,
                keyed,
            }),
            Err(e) => notes.push(format!(
                "{}: {e}, DMD Target=\"{}\" not marked",
                tag.target, element
            )),
        }
    }
    (marked, notes)
}

/// Crop `rect` to the image. A rectangle entirely off-canvas collapses to a
/// zero-size rect at the nearest edge.
fn clamp(rect: Rect, w: u32, h: u32) -> Rect {
    let w = w as f64;
    let h = h as f64;
    let x0 = rect.x.max(0.0).min(w);
    let y0 = rect.y.max(0.0).min(h);
    let x1 = (rect.x + rect.w).max(0.0).min(w);
    let y1 = (rect.y + rect.h).max(0.0).min(h);
    Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
}

/// The integer pixel bounds of a clamped rect.
fn bounds(rect: Rect) -> (u32, u32, u32, u32) {
    (
        rect.x as u32,
        rect.y as u32,
        (rect.x + rect.w) as u32,
        (rect.y + rect.h) as u32,
    )
}

/// Paint every pixel with transparency (alpha < 255) inside `rect`
/// chroma-key green on the layer. Returns how many were keyed; the artwork
/// itself is not touched.
fn paint_key(layer: &mut RgbaImage, base: &RgbaImage, rect: Rect) -> u64 {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return 0;
    }
    let (x0, y0, x1, y1) = bounds(rect);
    let mut keyed = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            if base.get_pixel(x, y)[3] < 255 {
                layer.put_pixel(x, y, KEY);
                keyed += 1;
            }
        }
    }
    keyed
}

/// Draw the 1px outline of `rect` on the layer, in the target's colour.
fn draw_box(layer: &mut RgbaImage, rect: Rect, color: Rgba<u8>) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let (x0, y0, x1, y1) = bounds(rect);
    let w = layer.width();
    let h = layer.height();
    let (x0, x1, y0, y1) = (
        x0.min(w.saturating_sub(1)),
        x1.min(w),
        y0.min(h.saturating_sub(1)),
        y1.min(h),
    );
    for x in x0..x1 {
        layer.put_pixel(x, y0, color);
        if y1 > 0 {
            layer.put_pixel(x, y1 - 1, color);
        }
    }
    for y in y0..y1 {
        layer.put_pixel(x0, y, color);
        if x1 > 0 {
            layer.put_pixel(x1 - 1, y, color);
        }
    }
}

/// Draw `text` on the layer inside the top-left of `rect`, in the target's
/// colour, at the font's native 8px size - one pixel per font cell, no
/// scaling. The label is skipped only when the box is smaller than the text.
fn draw_label(layer: &mut RgbaImage, rect: Rect, text: &str, color: Rgba<u8>) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let (x0, y0, x1, y1) = bounds(rect);
    let box_w = x1.saturating_sub(x0);
    let box_h = y1.saturating_sub(y0);

    // native size, 2px margin inside the box; skip when the box cannot host
    // the whole word at that size
    if box_w < text_width(text) + 4 || box_h < FONT_HEIGHT + 4 {
        return;
    }
    let mut pen = x0 + 2;
    let pen_y = y0 + 2;
    for ch in text.chars() {
        let g = glyph(ch);
        for (gy, rows) in g.iter().enumerate() {
            for (gx, on) in rows.iter().enumerate() {
                if *on {
                    let px = pen + gx as u32;
                    let py = pen_y + gy as u32;
                    if px < layer.width() && py < layer.height() {
                        layer.put_pixel(px, py, color);
                    }
                }
            }
        }
        pen += FONT_WIDTH + 1; // glyph width + one-col gap
    }
}

/// The pixel width of `text` in the 5x8 font: 5 per glyph, 1 gap between.
fn text_width(text: &str) -> u32 {
    let n = text.chars().count() as u32;
    if n == 0 { 0 } else { 5 * n + (n - 1) }
}

/// Font cell metrics. Glyphs are drawn 1:1, so a letter is exactly
/// `FONT_HEIGHT` (8) pixels tall - no scaling.
pub const FONT_WIDTH: u32 = 5;
pub const FONT_HEIGHT: u32 = 8;

/// A 5x8 pixel font (the classic 5x7 cell plus a baseline row), row-major,
/// `true` = ink. Covers the letters the two target labels use (uppercase and
/// lowercase); unknown characters render blank.
fn glyph(ch: char) -> [[bool; 5]; 8] {
    match ch {
        ' ' => [[false; 5]; 8],
        'a' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [false, true, true, true, false],
            [false, false, false, false, true],
            [false, true, true, true, true],
            [true, false, true, false, true],
            [true, true, true, false, true],
            [false, true, true, true, true],
        ],
        'b' => [
            [false, false, false, false, false],
            [true, false, false, false, false],
            [true, true, true, true, false],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, true, true, true, false],
        ],
        'c' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [false, true, true, true, false],
            [true, false, false, false, true],
            [true, false, false, false, false],
            [true, false, false, false, false],
            [true, false, false, false, true],
            [false, true, true, true, false],
        ],
        'd' => [
            [false, false, false, false, true],
            [false, false, false, false, true],
            [false, true, true, true, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [false, true, true, true, true],
        ],
        'e' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [false, true, true, true, false],
            [true, false, true, false, true],
            [true, true, true, true, true],
            [true, false, false, false, false],
            [true, false, false, false, true],
            [false, true, true, true, false],
        ],
        'g' => [
            [false, false, false, false, false],
            [false, true, true, true, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [false, true, true, true, true],
            [true, true, true, true, false],
        ],
        'i' => [
            [false, true, true, true, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, true, true, true, false],
        ],
        'k' => [
            [false, false, false, false, false],
            [true, false, false, false, false],
            [true, false, false, true, false],
            [true, false, true, false, false],
            [true, true, true, false, false],
            [true, false, true, false, false],
            [true, false, false, true, false],
            [true, false, false, false, true],
        ],
        'l' => [
            [false, true, true, true, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, false, true, false, false],
            [false, true, true, true, false],
        ],
        'm' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [true, true, true, true, false],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
        ],
        'n' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [true, true, true, true, false],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
        ],
        'o' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [false, true, true, true, false],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [false, true, true, true, false],
        ],
        'p' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [true, true, true, true, false],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, true, true, true, false],
            [true, false, false, false, false],
        ],
        'r' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [true, true, true, true, false],
            [true, false, true, false, true],
            [true, false, true, false, false],
            [true, false, false, false, false],
            [true, false, false, false, false],
            [true, false, false, false, false],
        ],
        's' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [false, true, true, true, true],
            [true, false, false, false, false],
            [false, true, true, true, false],
            [false, false, false, false, true],
            [true, false, false, false, true],
            [true, true, true, true, false],
        ],
        'v' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, false, true, false, true],
            [false, true, false, true, false],
            [false, true, true, true, false],
        ],
        'w' => [
            [false, false, false, false, false],
            [false, false, false, false, false],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, true, false, true, true],
            [false, true, true, true, false],
        ],
        'D' => [
            [true, true, true, true, false],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, true, true, true, false],
        ],
        'M' => [
            [true, false, false, false, true],
            [true, true, false, true, true],
            [true, true, false, true, true],
            [true, false, true, false, true],
            [true, false, true, false, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
            [true, false, false, false, true],
        ],
        'S' => [
            [false, true, true, true, true],
            [true, false, false, false, false],
            [true, false, false, false, false],
            [false, true, true, true, false],
            [false, false, false, false, true],
            [false, false, false, false, true],
            [true, false, false, false, true],
            [true, true, true, true, false],
        ],
        _ => [[false; 5]; 8],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba, RgbaImage};

    fn png_with_alpha(hole: (u32, u32, u32, u32)) -> Vec<u8> {
        // 40x30 image: opaque everywhere, a fully transparent 8x6 hole at 10,10
        let mut img: RgbaImage = ImageBuffer::from_pixel(40, 30, Rgba([10, 20, 30, 255]));
        for y in hole.1..hole.1 + hole.3 {
            for x in hole.0..hole.0 + hole.2 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            }
        }
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn transparent_pixels_inside_the_rect_become_chroma_key_green() {
        let bytes = png_with_alpha((10, 10, 8, 6));
        let (img, keyed) = mark_image(
            &bytes,
            Rect::new(5.0, 5.0, 20.0, 20.0),
            "Backglass DMD",
            YELLOW,
        )
        .unwrap();
        // the 8x6 transparent hole is inside the rect: keyed green
        assert_eq!(keyed, 8 * 6);
        assert_eq!(img.get_pixel(12, 12).0, [0x00, 0xB1, 0x40, 255]);
        // opaque artwork away from the hole stays as drawn (not keyed)
        assert_eq!(img.get_pixel(2, 2).0, [10, 20, 30, 255]);
    }

    #[test]
    fn semi_transparent_pixels_are_keyed_too() {
        // a 40x30 image with a 50%-alpha band inside the rect
        let mut img: RgbaImage = ImageBuffer::from_pixel(40, 30, Rgba([9, 9, 9, 255]));
        for y in 12..16 {
            for x in 12..18 {
                img.put_pixel(x, y, Rgba([200, 100, 50, 93]));
            }
        }
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        let (img, keyed) = mark_image(
            &out.into_inner(),
            Rect::new(5.0, 5.0, 30.0, 20.0),
            "Backglass DMD",
            YELLOW,
        )
        .unwrap();
        assert_eq!(keyed, 6 * 4);
        assert_eq!(img.get_pixel(14, 14).0, [0x00, 0xB1, 0x40, 255]);
    }

    #[test]
    fn transparent_pixels_outside_the_rect_are_left_as_drawn() {
        let bytes = png_with_alpha((10, 10, 8, 6));
        // rect is a small box in the corner; the hole at 10,10 is outside it
        let (img, keyed) = mark_image(
            &bytes,
            Rect::new(0.0, 0.0, 4.0, 4.0),
            "Backglass DMD",
            YELLOW,
        )
        .unwrap();
        assert_eq!(keyed, 0);
        assert_eq!(img.get_pixel(12, 12).0, [0, 0, 0, 0]);
    }

    #[test]
    fn the_outline_is_one_pixel_wide() {
        let bytes = png_with_alpha((10, 10, 8, 6));
        let (img, _) = mark_image(
            &bytes,
            Rect::new(5.0, 5.0, 30.0, 20.0),
            "Backglass DMD",
            YELLOW,
        )
        .unwrap();
        // top edge of the box at y=5 turns yellow, its neighbours stay artwork
        assert_eq!(img.get_pixel(20, 5).0, [0xFF, 0xE5, 0x00, 255]);
        assert_eq!(img.get_pixel(20, 4).0, [10, 20, 30, 255]);
        assert_eq!(img.get_pixel(20, 6).0, [10, 20, 30, 255]);
        // left edge at x=5 too
        assert_eq!(img.get_pixel(5, 15).0, [0xFF, 0xE5, 0x00, 255]);
        assert_eq!(img.get_pixel(4, 15).0, [10, 20, 30, 255]);
    }

    #[test]
    fn scoreview_is_magenta_and_backglass_yellow() {
        assert_eq!(color_for_target("Backglass"), YELLOW);
        assert_eq!(color_for_target("ScoreView"), MAGENTA);
        assert_eq!(color_for_target("scoreview"), MAGENTA);
        assert_eq!(label_for_target("Backglass"), "Backglass DMD");
        assert_eq!(label_for_target("ScoreView"), "ScoreView DMD");
    }

    #[test]
    fn scoreview_marks_the_dmd_image_and_backglass_the_backglass() {
        assert_eq!(element_for_target("Backglass"), "backglassimage");
        assert_eq!(element_for_target("ScoreView"), "dmdimage");
        assert_eq!(element_for_target("scoreview"), "dmdimage");
    }

    #[test]
    fn the_label_is_legible_text_on_the_layer() {
        // a wide box: "ScoreView DMD" is 13 characters, so the box needs
        // room; at cell 5 the first glyph stroke (the top bar of the S)
        // lands two pixels inside the box edge
        let mut img: RgbaImage = ImageBuffer::from_pixel(400, 200, Rgba([7, 7, 7, 255]));
        for y in 5..195 {
            for x in 5..395 {
                img.put_pixel(x, y, Rgba([30, 40, 50, 255]));
            }
        }
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        let (img, _) = mark_image(
            &out.into_inner(),
            Rect::new(5.0, 5.0, 390.0, 190.0),
            "ScoreView DMD",
            MAGENTA,
        )
        .unwrap();
        // the label starts two pixels inside the box; the first glyph is
        // 'S', whose top row starts at column 1 of the 5x8 cell
        assert_eq!(img.get_pixel(7, 7).0, [30, 40, 50, 255]);
        assert_eq!(img.get_pixel(8, 7).0, [0xFF, 0x00, 0xFF, 255]);
        // and the artwork beside the label is untouched
        assert_eq!(img.get_pixel(200, 150).0, [30, 40, 50, 255]);
    }

    #[test]
    fn a_rect_off_the_canvas_is_clamped_not_invisible() {
        let bytes = png_with_alpha((10, 10, 8, 6));
        // a tag far right of a 40-wide image
        let (img, keyed) = mark_image(
            &bytes,
            Rect::new(1000.0, 0.0, 50.0, 50.0),
            "Backglass DMD",
            YELLOW,
        )
        .unwrap();
        assert_eq!(img.dimensions(), (40, 30));
        assert_eq!(keyed, 0); // clamped to the right edge, no hole there
    }

    #[test]
    fn dmd_tags_keep_one_per_target() {
        let mut b2s = B2sFile::default();
        b2s.dmds.push(DmdTag {
            target: "Backglass".into(),
            rect: Rect::new(1.0, 2.0, 3.0, 4.0),
            glass_roughness: None,
        });
        b2s.dmds.push(DmdTag {
            target: "Backglass".into(),
            rect: Rect::new(9.0, 9.0, 9.0, 9.0),
            glass_roughness: None,
        });
        b2s.dmds.push(DmdTag {
            target: "ScoreView".into(),
            rect: Rect::new(5.0, 6.0, 7.0, 8.0),
            glass_roughness: None,
        });
        let tags = dmd_tags(&b2s);
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0].rect, Rect::new(1.0, 2.0, 3.0, 4.0));
        assert_eq!(tags[1].target, "ScoreView");
    }
}
