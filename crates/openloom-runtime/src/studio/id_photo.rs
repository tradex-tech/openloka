use image::imageops::{self, FilterType};
use image::{Rgba, RgbaImage};
use openloom_core::{
    compute_id_photo_crop, parse_bg_hex, AppError, IdPhotoPresetSpec, IdPhotoRequest,
    PrintSheetLayout,
};

/// Returns `true` when at least 5% of top/left/right border pixels are transparent
/// (`alpha < 200`), indicating the source image has already been cut out.
pub fn is_already_transparent(img: &RgbaImage) -> bool {
    let w = img.width();
    let h = img.height();
    if w == 0 || h == 0 {
        return false;
    }

    let mut total = 0usize;
    let mut transparent = 0usize;

    for x in 0..w {
        total += 1;
        if img.get_pixel(x, 0)[3] < 200 {
            transparent += 1;
        }
    }
    for y in 1..h {
        total += 2;
        if img.get_pixel(0, y)[3] < 200 {
            transparent += 1;
        }
        if img.get_pixel(w - 1, y)[3] < 200 {
            transparent += 1;
        }
    }

    total > 0 && (transparent * 20) >= total
}

/// Detects the foreground subject bounding box `(min_x, min_y, max_x, max_y)`
/// while ignoring tiny stray alpha noise rows/columns.
pub fn detect_foreground_bbox(
    img: &RgbaImage,
    alpha_threshold: u8,
) -> Option<(u32, u32, u32, u32)> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 {
        return None;
    }

    let mut row_counts = vec![0usize; h];
    let mut col_counts = vec![0usize; w];
    for (x, y, px) in img.enumerate_pixels() {
        if px[3] >= alpha_threshold {
            row_counts[y as usize] += 1;
            col_counts[x as usize] += 1;
        }
    }

    let max_row = row_counts.iter().copied().max().unwrap_or(0);
    let max_col = col_counts.iter().copied().max().unwrap_or(0);
    if max_row == 0 || max_col == 0 {
        return None;
    }

    let row_min = ((max_row as f32) * 0.005).ceil() as usize;
    let col_min = ((max_col as f32) * 0.005).ceil() as usize;
    let row_thresh = row_min.max(2).min(max_row);
    let col_thresh = col_min.max(2).min(max_col);

    let min_y = row_counts.iter().position(|&c| c >= row_thresh)? as u32;
    let max_y = row_counts.iter().rposition(|&c| c >= row_thresh)? as u32;
    let min_x = col_counts.iter().position(|&c| c >= col_thresh)? as u32;
    let max_x = col_counts.iter().rposition(|&c| c >= col_thresh)? as u32;

    Some((min_x, min_y, max_x, max_y))
}

#[inline]
fn sample_premultiplied(img: &RgbaImage, sx: f32, sy: f32) -> (f32, f32, f32, f32) {
    let w = img.width() as i32;
    let h = img.height() as i32;
    let x0 = sx.floor() as i32;
    let y0 = sy.floor() as i32;
    let fx = sx - x0 as f32;
    let fy = sy - y0 as f32;

    let fetch = |x: i32, y: i32| -> (f32, f32, f32, f32) {
        if x < 0 || y < 0 || x >= w || y >= h {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let px = img.get_pixel(x as u32, y as u32);
        let a = px[3] as f32 / 255.0;
        (
            px[0] as f32 * a,
            px[1] as f32 * a,
            px[2] as f32 * a,
            a,
        )
    };

    let c00 = fetch(x0, y0);
    let c10 = fetch(x0 + 1, y0);
    let c01 = fetch(x0, y0 + 1);
    let c11 = fetch(x0 + 1, y0 + 1);

    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    (
        c00.0 * w00 + c10.0 * w10 + c01.0 * w01 + c11.0 * w11,
        c00.1 * w00 + c10.1 * w10 + c01.1 * w01 + c11.1 * w11,
        c00.2 * w00 + c10.2 * w10 + c01.2 * w01 + c11.2 * w11,
        c00.3 * w00 + c10.3 * w10 + c01.3 * w01 + c11.3 * w11,
    )
}

/// Renders an ID photo centered on the foreground subject over a solid `bg_hex`
/// background using premultiplied bilinear sampling to prevent dark edge halos.
pub fn render_id_photo(
    cutout: &RgbaImage,
    preset: &IdPhotoPresetSpec,
    req: &IdPhotoRequest,
) -> Result<RgbaImage, AppError> {
    let bg_rgb = parse_bg_hex(&req.bg_hex)?;
    let bbox = detect_foreground_bbox(cutout, 48);
    let crop = compute_id_photo_crop(
        cutout.width(),
        cutout.height(),
        bbox,
        preset.width_px,
        preset.height_px,
        preset.top_margin_ratio,
        preset.head_fill_ratio,
        req.zoom.unwrap_or(1.0),
        req.offset_x.unwrap_or(0.0),
        req.offset_y.unwrap_or(0.0),
    );

    let out_w = preset.width_px.max(1);
    let out_h = preset.height_px.max(1);
    let br = bg_rgb[0] as f32;
    let bg = bg_rgb[1] as f32;
    let bb = bg_rgb[2] as f32;

    let out = RgbaImage::from_fn(out_w, out_h, |x, y| {
        let sx = crop.src_x + ((x as f32 + 0.5) / out_w as f32) * crop.src_w - 0.5;
        let sy = crop.src_y + ((y as f32 + 0.5) / out_h as f32) * crop.src_h - 0.5;
        let (pr, pg, pb, a) = sample_premultiplied(cutout, sx, sy);
        let inv_a = 1.0 - a;
        let r = (pr + br * inv_a).round().clamp(0.0, 255.0) as u8;
        let g = (pg + bg * inv_a).round().clamp(0.0, 255.0) as u8;
        let b = (pb + bb * inv_a).round().clamp(0.0, 255.0) as u8;
        Rgba([r, g, b, 255])
    });

    Ok(out)
}

#[inline]
fn set_pixel_checked(img: &mut RgbaImage, x: i32, y: i32, color: Rgba<u8>) {
    if x >= 0 && y >= 0 && (x as u32) < img.width() && (y as u32) < img.height() {
        img.put_pixel(x as u32, y as u32, color);
    }
}

/// Renders a 4x6-inch print sheet containing repeated upright tiles of `id_photo`
/// with subtle borders and outer corner cut marks inside the gap spacing.
pub fn render_print_sheet(id_photo: &RgbaImage, layout: &PrintSheetLayout) -> RgbaImage {
    let mut sheet = RgbaImage::from_pixel(
        layout.sheet_width.max(1),
        layout.sheet_height.max(1),
        Rgba([255, 255, 255, 255]),
    );

    let border_color = Rgba([226, 232, 240, 255]);
    let tick_color = Rgba([190, 198, 208, 255]);

    for cell in &layout.cells {
        let tile = if id_photo.width() != cell.width || id_photo.height() != cell.height {
            std::borrow::Cow::Owned(imageops::resize(
                id_photo,
                cell.width.max(1),
                cell.height.max(1),
                FilterType::Lanczos3,
            ))
        } else {
            std::borrow::Cow::Borrowed(id_photo)
        };

        imageops::overlay(&mut sheet, tile.as_ref(), cell.x as i64, cell.y as i64);

        // Subtle 1px inner border so white-background photos remain easy to cut.
        let x0 = cell.x as i32;
        let y0 = cell.y as i32;
        let x1 = (cell.x + cell.width.saturating_sub(1)) as i32;
        let y1 = (cell.y + cell.height.saturating_sub(1)) as i32;
        for x in x0..=x1 {
            set_pixel_checked(&mut sheet, x, y0, border_color);
            set_pixel_checked(&mut sheet, x, y1, border_color);
        }
        for y in y0..=y1 {
            set_pixel_checked(&mut sheet, x0, y, border_color);
            set_pixel_checked(&mut sheet, x1, y, border_color);
        }

        // Clean outer corner crop tick marks (10px long, 2px outside each corner).
        let offset = 2i32;
        let tick_len = 10i32;
        for d in 0..tick_len {
            // Top-left
            set_pixel_checked(&mut sheet, x0 - offset - d, y0, tick_color);
            set_pixel_checked(&mut sheet, x0, y0 - offset - d, tick_color);
            // Top-right
            set_pixel_checked(&mut sheet, x1 + offset + d, y0, tick_color);
            set_pixel_checked(&mut sheet, x1, y0 - offset - d, tick_color);
            // Bottom-left
            set_pixel_checked(&mut sheet, x0 - offset - d, y1, tick_color);
            set_pixel_checked(&mut sheet, x0, y1 + offset + d, tick_color);
            // Bottom-right
            set_pixel_checked(&mut sheet, x1 + offset + d, y1, tick_color);
            set_pixel_checked(&mut sheet, x1, y1 + offset + d, tick_color);
        }
    }

    sheet
}

#[cfg(test)]
mod tests {
    use super::*;
    use openloom_core::{compute_print_sheet_layout, find_id_photo_preset, ID_PHOTO_DEFAULT_GAP_MM};

    #[test]
    fn detect_transparent_and_bbox_ignore_corner_specks() {
        let mut img = RgbaImage::from_pixel(200, 240, Rgba([0, 0, 0, 0]));
        assert!(is_already_transparent(&img));

        for y in 40..220 {
            for x in 60..140 {
                img.put_pixel(x, y, Rgba([210, 170, 140, 255]));
            }
        }
        // Single stray corner speck should not pull the bbox.
        img.put_pixel(2, 2, Rgba([255, 255, 255, 255]));

        let bbox = detect_foreground_bbox(&img, 48).unwrap();
        assert_eq!(bbox, (60, 40, 139, 219));
    }

    #[test]
    fn render_id_photo_produces_exact_dimensions_and_solid_bg() {
        let mut cutout = RgbaImage::from_pixel(400, 500, Rgba([0, 0, 0, 0]));
        for y in 60..480 {
            for x in 120..280 {
                cutout.put_pixel(x, y, Rgba([220, 180, 150, 255]));
            }
        }
        let preset = find_id_photo_preset("tw_2inch_head").unwrap();
        let req = IdPhotoRequest {
            preset_id: preset.id.clone(),
            bg_hex: "#2563EB".to_string(),
            zoom: Some(1.0),
            offset_x: Some(0.0),
            offset_y: Some(0.0),
            skip_bg_remove: Some(true),
        };
        let rendered = render_id_photo(&cutout, &preset, &req).unwrap();
        assert_eq!((rendered.width(), rendered.height()), (413, 531));
        assert_eq!(rendered.get_pixel(0, 0), &Rgba([0x25, 0x63, 0xEB, 255]));
        assert_eq!(
            rendered.get_pixel(preset.width_px - 1, 0),
            &Rgba([0x25, 0x63, 0xEB, 255])
        );
        // Center pixel should be foreground skin tone.
        assert_eq!(rendered.get_pixel(206, 265), &Rgba([220, 180, 150, 255]));
    }

    #[test]
    fn render_print_sheet_produces_exact_4x6_with_cut_marks() {
        let tile = RgbaImage::from_pixel(413, 531, Rgba([0x25, 0x63, 0xEB, 255]));
        let preset = find_id_photo_preset("tw_2inch_head").unwrap();
        let layout = compute_print_sheet_layout(
            preset.width_px,
            preset.height_px,
            preset.dpi,
            ID_PHOTO_DEFAULT_GAP_MM,
        );
        let sheet = render_print_sheet(&tile, &layout);
        assert_eq!((sheet.width(), sheet.height()), (1800, 1200));

        let first = layout.cells[0];
        // Inside the tile is solid blue.
        assert_eq!(
            sheet.get_pixel(first.x + 10, first.y + 10),
            &Rgba([0x25, 0x63, 0xEB, 255])
        );
        // Corner cut mark tick exists just outside top-left corner.
        assert_eq!(
            sheet.get_pixel(first.x - 4, first.y),
            &Rgba([190, 198, 208, 255])
        );
        // Far sheet corner remains pure white.
        assert_eq!(sheet.get_pixel(0, 0), &Rgba([255, 255, 255, 255]));
    }
}
