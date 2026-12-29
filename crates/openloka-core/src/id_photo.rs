use serde::{Deserialize, Serialize};

use crate::error::AppError;

pub const ID_PHOTO_DEFAULT_DPI: u32 = 300;
pub const ID_PHOTO_DEFAULT_GAP_MM: f32 = 2.5;
const PRINT_SHEET_MIN_MARGIN_PX: u32 = 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct IdPhotoPresetSpec {
    pub id: String,
    pub width_mm: f32,
    pub height_mm: f32,
    pub width_px: u32,
    pub height_px: u32,
    pub dpi: u32,
    pub top_margin_ratio: f32,
    pub head_fill_ratio: f32,
    pub sheet_cols: u32,
    pub sheet_rows: u32,
    pub sheet_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct IdPhotoRequest {
    pub preset_id: String,
    pub bg_hex: String,
    pub zoom: Option<f32>,
    pub offset_x: Option<f32>,
    pub offset_y: Option<f32>,
    pub skip_bg_remove: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct PrintSheetCell {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct PrintSheetLayout {
    pub sheet_width: u32,
    pub sheet_height: u32,
    pub cols: u32,
    pub rows: u32,
    pub cells: Vec<PrintSheetCell>,
    pub gap_px: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct IdPhotoCropRect {
    pub src_x: f32,
    pub src_y: f32,
    pub src_w: f32,
    pub src_h: f32,
}

/// Converts millimeters to integer pixels at 300 DPI.
pub fn mm_to_px_300dpi(mm: f32) -> u32 {
    ((mm / 25.4) * ID_PHOTO_DEFAULT_DPI as f32)
        .round()
        .max(1.0) as u32
}

/// Computes an optimal upright grid layout for 4x6-inch photo paper at `dpi`.
/// Compares landscape (`6*dpi x 4*dpi`) vs portrait (`4*dpi x 6*dpi`) and picks
/// whichever orientation fits strictly more upright photos (tie-break: landscape).
pub fn compute_print_sheet_layout(
    photo_w: u32,
    photo_h: u32,
    dpi: u32,
    gap_mm: f32,
) -> PrintSheetLayout {
    let dpi = dpi.max(72);
    let photo_w = photo_w.max(1);
    let photo_h = photo_h.max(1);
    let gap_px = ((gap_mm.max(0.0) / 25.4) * dpi as f32)
        .round()
        .max(8.0) as u32;

    let calc = |sheet_w: u32, sheet_h: u32| -> (u32, u32) {
        let avail_w = sheet_w.saturating_sub(2 * PRINT_SHEET_MIN_MARGIN_PX);
        let avail_h = sheet_h.saturating_sub(2 * PRINT_SHEET_MIN_MARGIN_PX);
        let cols = (avail_w.saturating_add(gap_px)) / (photo_w.saturating_add(gap_px));
        let rows = (avail_h.saturating_add(gap_px)) / (photo_h.saturating_add(gap_px));
        (cols, rows)
    };

    let land_w = 6 * dpi;
    let land_h = 4 * dpi;
    let (land_cols, land_rows) = calc(land_w, land_h);
    let land_count = land_cols.saturating_mul(land_rows);

    let port_w = 4 * dpi;
    let port_h = 6 * dpi;
    let (port_cols, port_rows) = calc(port_w, port_h);
    let port_count = port_cols.saturating_mul(port_rows);

    let (sheet_width, sheet_height, cols, rows) = if port_count > land_count {
        (port_w, port_h, port_cols, port_rows)
    } else {
        (land_w, land_h, land_cols, land_rows)
    };

    let mut cells = Vec::with_capacity((cols.saturating_mul(rows)) as usize);
    if cols > 0 && rows > 0 {
        let grid_w = cols * photo_w + (cols - 1) * gap_px;
        let grid_h = rows * photo_h + (rows - 1) * gap_px;
        let start_x = sheet_width.saturating_sub(grid_w) / 2;
        let start_y = sheet_height.saturating_sub(grid_h) / 2;

        for r in 0..rows {
            for c in 0..cols {
                cells.push(PrintSheetCell {
                    x: start_x + c * (photo_w + gap_px),
                    y: start_y + r * (photo_h + gap_px),
                    width: photo_w,
                    height: photo_h,
                });
            }
        }
    }

    PrintSheetLayout {
        sheet_width,
        sheet_height,
        cols,
        rows,
        cells,
        gap_px,
    }
}

fn build_preset(
    id: &str,
    width_mm: f32,
    height_mm: f32,
    top_margin_ratio: f32,
    head_fill_ratio: f32,
) -> IdPhotoPresetSpec {
    let width_px = mm_to_px_300dpi(width_mm);
    let height_px = mm_to_px_300dpi(height_mm);
    let layout = compute_print_sheet_layout(
        width_px,
        height_px,
        ID_PHOTO_DEFAULT_DPI,
        ID_PHOTO_DEFAULT_GAP_MM,
    );
    let sheet_count = layout.cells.len() as u32;
    IdPhotoPresetSpec {
        id: id.to_string(),
        width_mm,
        height_mm,
        width_px,
        height_px,
        dpi: ID_PHOTO_DEFAULT_DPI,
        top_margin_ratio,
        head_fill_ratio,
        sheet_cols: layout.cols,
        sheet_rows: layout.rows,
        sheet_count,
    }
}

/// Returns the built-in 300 DPI ID photo preset catalog.
pub fn list_id_photo_presets() -> Vec<IdPhotoPresetSpec> {
    vec![
        build_preset("tw_2inch_head", 35.0, 45.0, 0.10, 0.90),
        build_preset("tw_2inch_half", 42.0, 47.0, 0.11, 0.89),
        build_preset("tw_1inch", 28.0, 35.0, 0.10, 0.90),
        build_preset("us_visa", 51.0, 51.0, 0.11, 0.89),
        build_preset("resume", 35.0, 45.0, 0.14, 0.86),
    ]
}

/// Finds a built-in ID photo preset by ID.
pub fn find_id_photo_preset(id: &str) -> Option<IdPhotoPresetSpec> {
    list_id_photo_presets().into_iter().find(|p| p.id == id)
}

/// Parses `#RRGGBB` or `RRGGBB` hex color strings into RGB bytes.
pub fn parse_bg_hex(hex: &str) -> Result<[u8; 3], AppError> {
    let trimmed = hex.trim();
    let raw = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::InvalidArgument(format!(
            "Invalid background hex color: {hex}"
        )));
    }
    let r = u8::from_str_radix(&raw[0..2], 16)
        .map_err(|_| AppError::InvalidArgument(format!("Invalid red channel in {hex}")))?;
    let g = u8::from_str_radix(&raw[2..4], 16)
        .map_err(|_| AppError::InvalidArgument(format!("Invalid green channel in {hex}")))?;
    let b = u8::from_str_radix(&raw[4..6], 16)
        .map_err(|_| AppError::InvalidArgument(format!("Invalid blue channel in {hex}")))?;
    Ok([r, g, b])
}

/// Computes the source crop rectangle in image coordinates (may extend slightly
/// outside `[0, img_w] x [0, img_h]` so tightly cropped portraits receive solid
/// background headroom).
#[allow(clippy::too_many_arguments)]
pub fn compute_id_photo_crop(
    img_w: u32,
    img_h: u32,
    subject_bbox: Option<(u32, u32, u32, u32)>,
    target_w: u32,
    target_h: u32,
    top_margin_ratio: f32,
    head_fill_ratio: f32,
    zoom: f32,
    offset_x: f32,
    offset_y: f32,
) -> IdPhotoCropRect {
    let zoom = if zoom.is_finite() {
        zoom.clamp(0.6, 1.8)
    } else {
        1.0
    };
    let offset_x = if offset_x.is_finite() {
        offset_x.clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let offset_y = if offset_y.is_finite() {
        offset_y.clamp(-0.5, 0.5)
    } else {
        0.0
    };

    let target_aspect = target_w.max(1) as f32 / target_h.max(1) as f32;
    let img_wf = img_w.max(1) as f32;
    let img_hf = img_h.max(1) as f32;

    if let Some((min_x, min_y, max_x, max_y)) = subject_bbox {
        let min_xf = min_x.min(img_w.saturating_sub(1)) as f32;
        let min_yf = min_y.min(img_h.saturating_sub(1)) as f32;
        let max_xf = max_x.max(min_x).min(img_w.saturating_sub(1)) as f32;
        let max_yf = max_y.max(min_y).min(img_h.saturating_sub(1)) as f32;

        let subj_w = (max_xf - min_xf + 1.0).max(1.0);
        let subj_h = (max_yf - min_yf + 1.0).max(1.0);

        let h_from_height = subj_h / head_fill_ratio.clamp(0.5, 0.98);
        let w_needed = subj_w * 1.15;
        let h_from_width = w_needed / target_aspect;
        let base_crop_h = h_from_height.max(h_from_width).min(img_hf * 1.35);

        let crop_h = (base_crop_h / zoom).max(32.0);
        let crop_w = crop_h * target_aspect;
        let cx = (min_xf + max_xf) * 0.5;
        let src_x = cx - crop_w * 0.5 - offset_x * crop_w;
        let mut src_y = min_yf - top_margin_ratio.clamp(0.0, 0.4) * crop_h - offset_y * crop_h;

        // When a subject's torso is already cut by the bottom edge of the photo,
        // keep the bottom flush so the subject never floats above a solid background strip.
        let touches_bottom = max_y >= img_h.saturating_sub(4);
        if touches_bottom && src_y + crop_h > img_hf {
            src_y = img_hf - crop_h;
        }

        return IdPhotoCropRect {
            src_x,
            src_y,
            src_w: crop_w,
            src_h: crop_h,
        };
    }

    let img_aspect = img_wf / img_hf;
    let (base_w, base_h) = if img_aspect > target_aspect {
        (img_hf * target_aspect, img_hf)
    } else {
        (img_wf, img_wf / target_aspect)
    };
    let crop_h = (base_h / zoom).max(32.0);
    let crop_w = (base_w / zoom).max(32.0 * target_aspect);
    let src_x = (img_wf - crop_w) * 0.5 - offset_x * crop_w;
    let src_y = (img_hf - crop_h) * 0.5 - offset_y * crop_h;

    IdPhotoCropRect {
        src_x,
        src_y,
        src_w: crop_w,
        src_h: crop_h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_dimensions_and_sheet_counts_match_specs() {
        let presets = list_id_photo_presets();
        assert_eq!(presets.len(), 5);

        let head = find_id_photo_preset("tw_2inch_head").unwrap();
        assert_eq!((head.width_px, head.height_px, head.dpi), (413, 531, 300));
        assert_eq!((head.sheet_cols, head.sheet_rows, head.sheet_count), (4, 2, 8));

        let half = find_id_photo_preset("tw_2inch_half").unwrap();
        assert_eq!((half.width_px, half.height_px), (496, 555));
        assert_eq!((half.sheet_cols, half.sheet_rows, half.sheet_count), (3, 2, 6));

        let one = find_id_photo_preset("tw_1inch").unwrap();
        assert_eq!((one.width_px, one.height_px), (331, 413));
        assert_eq!((one.sheet_cols, one.sheet_rows, one.sheet_count), (3, 4, 12));

        let us = find_id_photo_preset("us_visa").unwrap();
        assert_eq!((us.width_px, us.height_px), (602, 602));
        assert!(us.sheet_count >= 2);

        let resume = find_id_photo_preset("resume").unwrap();
        assert_eq!((resume.width_px, resume.height_px), (413, 531));
        assert_eq!(resume.sheet_count, 8);
    }

    #[test]
    fn print_sheet_cells_stay_in_bounds_and_never_overlap() {
        for preset in list_id_photo_presets() {
            let layout = compute_print_sheet_layout(
                preset.width_px,
                preset.height_px,
                preset.dpi,
                ID_PHOTO_DEFAULT_GAP_MM,
            );
            assert_eq!(layout.cells.len() as u32, preset.sheet_count);
            for (i, a) in layout.cells.iter().enumerate() {
                assert!(a.x + a.width <= layout.sheet_width);
                assert!(a.y + a.height <= layout.sheet_height);
                for b in layout.cells.iter().skip(i + 1) {
                    let sep_x = a.x + a.width <= b.x || b.x + b.width <= a.x;
                    let sep_y = a.y + a.height <= b.y || b.y + b.height <= a.y;
                    assert!(
                        sep_x || sep_y,
                        "overlapping cells in preset {}",
                        preset.id
                    );
                }
            }
        }
    }

    #[test]
    fn parse_bg_hex_validates_format() {
        assert_eq!(parse_bg_hex("#FFFFFF").unwrap(), [255, 255, 255]);
        assert_eq!(parse_bg_hex("2563eb").unwrap(), [0x25, 0x63, 0xeb]);
        assert_eq!(parse_bg_hex(" #dc2626 ").unwrap(), [0xdc, 0x26, 0x26]);
        assert!(parse_bg_hex("#FFF").is_err());
        assert!(parse_bg_hex("nothex").is_err());
        assert!(parse_bg_hex("#12345Z").is_err());
    }

    #[test]
    fn compute_id_photo_crop_preserves_headroom_centering_and_zoom() {
        let base = compute_id_photo_crop(
            1000,
            1200,
            Some((300, 100, 700, 1100)),
            413,
            531,
            0.10,
            0.90,
            1.0,
            0.0,
            0.0,
        );
        let subj_cx = 500.0;
        assert!(((base.src_x + base.src_w * 0.5) - subj_cx).abs() < 1.0);
        // Top of subject sits at top_margin_ratio down from src_y.
        let head_ratio = (100.0 - base.src_y) / base.src_h;
        assert!((head_ratio - 0.10).abs() < 0.01);

        let zoomed = compute_id_photo_crop(
            1000,
            1200,
            Some((300, 100, 700, 1100)),
            413,
            531,
            0.10,
            0.90,
            1.5,
            0.0,
            0.0,
        );
        assert!(zoomed.src_h < base.src_h);
        assert!(((zoomed.src_h / base.src_h) - (1.0 / 1.5)).abs() < 0.01);

        let shifted = compute_id_photo_crop(
            1000,
            1200,
            Some((300, 100, 700, 1100)),
            413,
            531,
            0.10,
            0.90,
            1.0,
            0.1,
            0.1,
        );
        assert!(shifted.src_x < base.src_x);
        assert!(shifted.src_y < base.src_y);
    }

    #[test]
    fn compute_id_photo_crop_without_bbox_center_crops() {
        let rect = compute_id_photo_crop(1600, 1000, None, 413, 531, 0.10, 0.90, 1.0, 0.0, 0.0);
        let expected_aspect = 413.0 / 531.0;
        assert!(((rect.src_w / rect.src_h) - expected_aspect).abs() < 0.01);
        assert!(((rect.src_x + rect.src_w * 0.5) - 800.0).abs() < 1.0);
        assert!(((rect.src_y + rect.src_h * 0.5) - 500.0).abs() < 1.0);
    }

    #[test]
    fn bottom_touching_wide_shoulders_never_float_above_bg() {
        let rect = compute_id_photo_crop(
            864,
            1152,
            Some((40, 140, 824, 1151)),
            413,
            531,
            0.10,
            0.90,
            1.0,
            0.0,
            0.0,
        );
        assert!(
            rect.src_y + rect.src_h <= 1152.01,
            "crop bottom {} exceeded source height 1152",
            rect.src_y + rect.src_h
        );
    }
}
