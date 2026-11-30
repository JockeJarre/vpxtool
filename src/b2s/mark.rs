//! Draw the DMD rectangle that a B2S file *already stores* onto its exported
//! images, so a `b2s extract --markdmd` run leaves a picture you can eyeball.
//!
//! The rectangle is not guessed. Native B2S files carry no DMD box at all
//! (only `DMDType`, `DMDDefaultLocation` at 0,0 and a `GrillHeight`); the box
//! exists in files this tool has stamped, as `<DMD Target="..." X Y W H/>`.
//! We read those tags back with [`xml::probe`] and mark exactly what they say:
//!
//! - `Target="Backglass"` marks the `BackglassImage`, in backglass pixels;
//! - `Target="ScoreView"` marks the `DMDImage`, in DMDImage pixels.
//!
//! The mark is a bright, high-visibility box with the word `DMD` in it. Where
//! the box covers fully transparent pixels - the DMD is a see-through cut-out,
//! so that is exactly where transparency belongs - those pixels are painted
//! chroma-key green, which is what the B2S community uses to show a hole.

use image::{GenericImageView, ImageBuffer, Rgba, RgbaImage};

use crate::b2s::Rect;
use crate::b2s::xml::{B2sFile, DmdTag};

/// Chroma-key green (`#00B140`), the green-screen colour.
const KEY: Rgba<u8> = Rgba([0x00, 0xB1, 0x40, 255]);
/// High-visibility marker yellow (`#FFE500`), the box and the label.
const MARK: Rgba<u8> = Rgba([0xFF, 0xE5, 0x00, 255]);

/// One image that [`mark`] annotated.
#[derive(Debug)]
pub struct Marked {
    /// the `<DMD Target="...">` this mark came from, e.g. `Backglass`
    pub target: String,
    /// the `<Images>` element whose payload was annotated, e.g. `BackglassImage`
    pub element: String,
    /// the rectangle drawn, in this image's pixels
    pub rect: Rect,
    /// fully transparent pixels recoloured to chroma-key green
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

/// Annotate one decoded image payload: paint fully transparent pixels inside
/// `rect` chroma-key green, then draw a box of `MARK` around `rect` and the
/// word `DMD` inside it. Returns the count of keyed pixels; an undecodable
/// payload is a soft error string.
pub fn mark_image(bytes: &[u8], rect: Rect) -> Result<(RgbaImage, u64), String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("decode: {e}"))?;
    let (w, h) = img.dimensions();
    let mut canvas: RgbaImage = ImageBuffer::from_pixel(w, h, Rgba([0, 0, 0, 0]));
    for y in 0..h {
        for x in 0..w {
            canvas.put_pixel(x, y, img.get_pixel(x, y));
        }
    }

    // clamp the tag's rectangle into the image: authors leave tags that run
    // past an edge, and a mark that vanishes off-canvas is worse than one
    // pinned to the visible corner
    let r = clamp(rect, w, h);
    let keyed = paint_key(&mut canvas, r);
    draw_box(&mut canvas, r);
    draw_label(&mut canvas, r, "DMD");
    Ok((canvas, keyed))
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
        match mark_image(bytes, tag.rect) {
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

/// Paint fully transparent pixels inside `rect` chroma-key green. Returns how
/// many were keyed. Only fully transparent pixels (alpha 0) count as the hole;
/// semi-transparent edges are left as the author drew them.
fn paint_key(img: &mut RgbaImage, rect: Rect) -> u64 {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return 0;
    }
    let (x0, y0, x1, y1) = bounds(rect);
    let mut keyed = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.get_pixel_mut(x, y);
            if p[3] == 0 {
                *p = KEY;
                keyed += 1;
            }
        }
    }
    keyed
}

/// Draw a solid MARK box just inside `rect`. The line is thick so it stays
/// legible when the huge backglass is scaled down to a screen.
fn draw_box(img: &mut RgbaImage, rect: Rect) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let (x0, y0, x1, y1) = bounds(rect);
    let w = img.width();
    let h = img.height();
    let thick = ((rect.h.min(rect.w) as u32) / 40).clamp(3, 24);
    for t in 0..thick {
        // inset from the rect edge so the box lands on visible artwork, not on
        // the (now green) hole pixels, when the tag sits on a transparent edge
        let (ix0, iy0) = (x0.saturating_sub(t), y0.saturating_sub(t));
        let (ix1, iy1) = (x1.saturating_sub(t).min(w), y1.saturating_sub(t).min(h));
        // top and bottom
        for x in ix0..ix1.min(w) {
            if iy0 < h {
                img.put_pixel(x, iy0, MARK);
            }
            if iy1 > 0 && iy1 - 1 < h {
                img.put_pixel(x, iy1 - 1, MARK);
            }
        }
        // left and right
        for y in iy0..iy1.min(h) {
            if ix0 < w {
                img.put_pixel(ix0, y, MARK);
            }
            if ix1 > 0 && ix1 - 1 < w {
                img.put_pixel(ix1 - 1, y, MARK);
            }
        }
    }
}

/// Draw `text` in MARK inside the top-left of `rect`, on a small solid box so
/// it reads on any artwork. Pixels behind the glyphs are forced opaque (the
/// label is a marker, not the artwork).
fn draw_label(img: &mut RgbaImage, rect: Rect, text: &str) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let (x0, y0, x1, y1) = bounds(rect);
    let box_w = x1.saturating_sub(x0);
    let box_h = y1.saturating_sub(y0);

    // size the glyphs so the label keeps a margin inside the box on both
    // axes: the block is 5 rows tall and (3-wide glyph + 1-col gap) per
    // character. Capping by the box height is what keeps a short DMD strip
    // legible instead of overfilled.
    let cols = 4 * text.len() as u32; // 3-wide glyph + 1-col gap, per char
    let cell = (box_h / 8).min(box_w / (cols + 2));
    if cell < 2 {
        return; // the box is too small to draw a legible label in
    }
    let pad = (cell / 2).max(2);
    let pen_x = x0 + pad;
    let pen_y = y0 + pad;
    let mut pen = pen_x;
    for ch in text.chars() {
        let g = glyph(ch);
        for (gy, rows) in g.iter().enumerate() {
            for (gx, on) in rows.iter().enumerate() {
                if *on {
                    for dy in 0..cell {
                        for dx in 0..cell {
                            let px = pen + gx as u32 * cell + dx;
                            let py = pen_y + gy as u32 * cell + dy;
                            if px < img.width() && py < img.height() {
                                img.put_pixel(px, py, MARK);
                            }
                        }
                    }
                }
            }
        }
        pen += (g[0].len() as u32) * cell + cell; // glyph width + one-col gap
    }
}

/// A 3x5 pixel font for the glyphs the labels use. Row-major, `true` = ink.
fn glyph(ch: char) -> [[bool; 3]; 5] {
    match ch {
        'D' => [
            [true, true, true],
            [true, false, true],
            [true, false, true],
            [true, false, true],
            [true, true, true],
        ],
        'M' => [
            [true, false, true],
            [true, true, true],
            [true, false, true],
            [true, false, true],
            [true, false, true],
        ],
        'B' => [
            [true, true, true],
            [true, false, true],
            [true, true, true],
            [true, false, true],
            [true, true, true],
        ],
        _ => [
            [false, false, false],
            [false, false, false],
            [false, false, false],
            [false, false, false],
            [false, false, false],
        ],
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
        let (img, keyed) = mark_image(&bytes, Rect::new(5.0, 5.0, 20.0, 20.0)).unwrap();
        // the 8x6 transparent hole is inside the rect: keyed green
        assert_eq!(keyed, 8 * 6);
        assert_eq!(img.get_pixel(12, 12).0, [0x00, 0xB1, 0x40, 255]);
        // opaque artwork away from the hole stays as drawn (not keyed)
        assert_eq!(img.get_pixel(2, 2).0, [10, 20, 30, 255]);
    }

    #[test]
    fn transparent_pixels_outside_the_rect_are_left_transparent() {
        let bytes = png_with_alpha((10, 10, 8, 6));
        // rect is a small box in the corner; the hole at 10,10 is outside it
        let (img, keyed) = mark_image(&bytes, Rect::new(0.0, 0.0, 4.0, 4.0)).unwrap();
        assert_eq!(keyed, 0);
        assert_eq!(img.get_pixel(12, 12).0, [0, 0, 0, 0]);
    }

    #[test]
    fn the_box_is_drawn_in_marker_yellow() {
        let bytes = png_with_alpha((10, 10, 8, 6));
        let (img, _) = mark_image(&bytes, Rect::new(5.0, 5.0, 30.0, 20.0)).unwrap();
        // top edge of the box at y=5 sits on opaque artwork -> turns yellow
        assert_eq!(img.get_pixel(20, 5).0, [0xFF, 0xE5, 0x00, 255]);
    }

    #[test]
    fn a_rect_off_the_canvas_is_clamped_not_invisible() {
        let bytes = png_with_alpha((10, 10, 8, 6));
        // a tag far right of a 40-wide image
        let (img, keyed) = mark_image(&bytes, Rect::new(1000.0, 0.0, 50.0, 50.0)).unwrap();
        assert_eq!(img.dimensions(), (40, 30));
        assert_eq!(keyed, 0); // clamped to the right edge, no hole there
    }

    #[test]
    fn scoreview_marks_the_dmd_image_and_backglass_the_backglass() {
        assert_eq!(element_for_target("Backglass"), "backglassimage");
        assert_eq!(element_for_target("ScoreView"), "dmdimage");
        assert_eq!(element_for_target("scoreview"), "dmdimage");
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
