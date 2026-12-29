use serde::{Deserialize, Serialize};

pub const GFPGAN_INPUT_SIZE: u32 = 512;

/// Standard FFHQ 5-point facial landmark template for `512×512` GFPGAN alignment
/// (left eye, right eye, nose tip, left mouth corner, right mouth corner).
pub const GFPGAN_FFHQ_TEMPLATE_512: [[f32; 2]; 5] = [
    [192.98138, 239.94708],
    [318.90277, 240.1936],
    [256.63416, 314.01935],
    [201.26117, 371.41043],
    [313.08905, 371.15118],
];

/// Request DTO for local GFPGAN face restoration (optionally chained with 2x upscaling).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct FaceRestoreRequest {
    pub asset_id: String,
    pub strength: f32,
    pub upscale_after: bool,
    pub upscale_preset: Option<String>,
}

/// Detected face bounding box and 5 facial keypoints in original image pixel coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct DetectedFace {
    pub bbox: [f32; 4],
    pub landmarks: [[f32; 2]; 5],
    pub score: f32,
}

/// Decodes one feature-pyramid stride (`8`, `16`, or `32`) of OpenCV YuNet (`face_detection_yunet_2023mar.onnx`).
#[allow(clippy::too_many_arguments)]
pub fn decode_yunet_stride(
    cls: &[f32],
    obj: &[f32],
    bbox: &[f32],
    kps: &[f32],
    grid_w: u32,
    grid_h: u32,
    stride: f32,
    scale_x: f32,
    scale_y: f32,
    score_thresh: f32,
) -> Vec<DetectedFace> {
    let count = (grid_w as usize) * (grid_h as usize);
    if cls.len() < count || obj.len() < count || bbox.len() < count * 4 || kps.len() < count * 10 {
        return Vec::new();
    }

    let mut out = Vec::new();
    for row in 0..grid_h {
        for col in 0..grid_w {
            let i = (row * grid_w + col) as usize;
            let score = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
            if score < score_thresh {
                continue;
            }

            let cx = (col as f32 + bbox[4 * i]) * stride;
            let cy = (row as f32 + bbox[4 * i + 1]) * stride;
            let bw = bbox[4 * i + 2].exp() * stride;
            let bh = bbox[4 * i + 3].exp() * stride;
            let x = (cx - bw * 0.5) * scale_x;
            let y = (cy - bh * 0.5) * scale_y;

            let mut landmarks = [[0.0f32; 2]; 5];
            for (k, lm) in landmarks.iter_mut().enumerate() {
                lm[0] = (col as f32 + kps[10 * i + 2 * k]) * stride * scale_x;
                lm[1] = (row as f32 + kps[10 * i + 2 * k + 1]) * stride * scale_y;
            }

            out.push(DetectedFace {
                bbox: [x, y, bw * scale_x, bh * scale_y],
                landmarks,
                score,
            });
        }
    }
    out
}

fn box_iou(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let ax2 = a[0] + a[2];
    let ay2 = a[1] + a[3];
    let bx2 = b[0] + b[2];
    let by2 = b[1] + b[3];

    let ix0 = a[0].max(b[0]);
    let iy0 = a[1].max(b[1]);
    let ix1 = ax2.min(bx2);
    let iy1 = ay2.min(by2);
    let iw = (ix1 - ix0).max(0.0);
    let ih = (iy1 - iy0).max(0.0);
    let inter = iw * ih;
    let union = (a[2].max(0.0) * a[3].max(0.0)) + (b[2].max(0.0) * b[3].max(0.0)) - inter;
    if union <= 1e-6 {
        0.0
    } else {
        inter / union
    }
}

/// Greedy Non-Maximum Suppression keeping highest-scoring non-overlapping faces.
pub fn nms_faces(
    mut faces: Vec<DetectedFace>,
    iou_thresh: f32,
    max_faces: usize,
) -> Vec<DetectedFace> {
    faces.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut kept: Vec<DetectedFace> = Vec::new();
    for candidate in faces {
        if kept.len() >= max_faces {
            break;
        }
        let overlaps = kept
            .iter()
            .any(|k| box_iou(&k.bbox, &candidate.bbox) > iou_thresh);
        if !overlaps {
            kept.push(candidate);
        }
    }
    kept
}

/// Closed-form 2D similarity transform (least squares without reflection) mapping `src` → `dst`.
///
/// Returned matrix `[a, -b, tx, b, a, ty]` satisfies:
/// - `x' = a * x - b * y + tx`
/// - `y' = b * x + a * y + ty`
pub fn estimate_similarity_transform(src: &[[f32; 2]; 5], dst: &[[f32; 2]; 5]) -> [f32; 6] {
    let n = 5.0f64;
    let (mut sx, mut sy, mut dx, mut dy) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..5 {
        sx += src[i][0] as f64;
        sy += src[i][1] as f64;
        dx += dst[i][0] as f64;
        dy += dst[i][1] as f64;
    }
    sx /= n;
    sy /= n;
    dx /= n;
    dy /= n;

    let mut denom = 0.0f64;
    let mut num_a = 0.0f64;
    let mut num_b = 0.0f64;
    for i in 0..5 {
        let px = src[i][0] as f64 - sx;
        let py = src[i][1] as f64 - sy;
        let qx = dst[i][0] as f64 - dx;
        let qy = dst[i][1] as f64 - dy;
        denom += px * px + py * py;
        num_a += px * qx + py * qy;
        num_b += px * qy - py * qx;
    }

    if denom <= 1e-12 {
        return [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    }

    let a = num_a / denom;
    let b = num_b / denom;
    let tx = dx - (a * sx - b * sy);
    let ty = dy - (b * sx + a * sy);
    [a as f32, (-b) as f32, tx as f32, b as f32, a as f32, ty as f32]
}

/// Exact inverse of a 2D affine/similarity matrix `[m0, m1, m2, m3, m4, m5]`.
pub fn invert_similarity_transform(m: &[f32; 6]) -> [f32; 6] {
    let m0 = m[0] as f64;
    let m1 = m[1] as f64;
    let m2 = m[2] as f64;
    let m3 = m[3] as f64;
    let m4 = m[4] as f64;
    let m5 = m[5] as f64;
    let det = m0 * m4 - m1 * m3;
    if det.abs() <= 1e-12 {
        return [1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    }
    let inv = 1.0 / det;
    let a = m4 * inv;
    let b = -m1 * inv;
    let c = -m3 * inv;
    let d = m0 * inv;
    let tx = -(a * m2 + b * m5);
    let ty = -(c * m2 + d * m5);
    [a as f32, b as f32, tx as f32, c as f32, d as f32, ty as f32]
}

fn sample_rgba_bilinear(src: &[u8], w: u32, h: u32, x: f32, y: f32) -> [f32; 4] {
    let cx = x.clamp(0.0, (w - 1) as f32);
    let cy = y.clamp(0.0, (h - 1) as f32);
    let x0 = cx.floor() as u32;
    let y0 = cy.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = cx - x0 as f32;
    let fy = cy - y0 as f32;

    let idx = |px: u32, py: u32| ((py * w + px) * 4) as usize;
    let p00 = idx(x0, y0);
    let p10 = idx(x1, y0);
    let p01 = idx(x0, y1);
    let p11 = idx(x1, y1);

    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = src[p00 + c] as f32 * (1.0 - fx) + src[p10 + c] as f32 * fx;
        let bot = src[p01 + c] as f32 * (1.0 - fx) + src[p11 + c] as f32 * fx;
        out[c] = top * (1.0 - fy) + bot * fy;
    }
    out
}

/// Warps an RGBA8 image using inverse mapping `dst_to_src` (`[a, b, tx, c, d, ty]`) with bilinear filtering.
pub fn warp_rgba_affine(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    dst_to_src: &[f32; 6],
) -> Vec<u8> {
    let mut dst = vec![0u8; (dst_w * dst_h * 4) as usize];
    if src_w == 0 || src_h == 0 || src.len() < (src_w * src_h * 4) as usize {
        return dst;
    }

    for dy in 0..dst_h {
        let yf = dy as f32;
        for dx in 0..dst_w {
            let xf = dx as f32;
            let sx = dst_to_src[0] * xf + dst_to_src[1] * yf + dst_to_src[2];
            let sy = dst_to_src[3] * xf + dst_to_src[4] * yf + dst_to_src[5];
            let sampled = sample_rgba_bilinear(src, src_w, src_h, sx, sy);
            let off = ((dy * dst_w + dx) * 4) as usize;
            dst[off] = sampled[0].round().clamp(0.0, 255.0) as u8;
            dst[off + 1] = sampled[1].round().clamp(0.0, 255.0) as u8;
            dst[off + 2] = sampled[2].round().clamp(0.0, 255.0) as u8;
            dst[off + 3] = sampled[3].round().clamp(0.0, 255.0) as u8;
        }
    }
    dst
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Composites a restored `face_size×face_size` RGBA8 crop back onto `canvas` using a smooth
/// elliptical/soft-box feathered mask (`~12%` border taper) scaled by `strength`.
/// Pixels outside the mapped face square remain bit-for-bit untouched.
pub fn composite_restored_face(
    canvas: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    restored: &[u8],
    face_size: u32,
    canvas_to_face: &[f32; 6],
    strength: f32,
) {
    if canvas_w == 0
        || canvas_h == 0
        || face_size == 0
        || canvas.len() < (canvas_w * canvas_h * 4) as usize
        || restored.len() < (face_size * face_size * 4) as usize
    {
        return;
    }

    let s = strength.clamp(0.0, 1.0);
    if s <= 0.0 {
        return;
    }

    // Compute tight bounding box in canvas space from the 4 face corners.
    let face_to_canvas = invert_similarity_transform(canvas_to_face);
    let max_f = (face_size - 1) as f32;
    let corners = [[0.0, 0.0], [max_f, 0.0], [0.0, max_f], [max_f, max_f]];
    let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
    let (mut max_x, mut max_y) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    for [cx, cy] in corners {
        let px = face_to_canvas[0] * cx + face_to_canvas[1] * cy + face_to_canvas[2];
        let py = face_to_canvas[3] * cx + face_to_canvas[4] * cy + face_to_canvas[5];
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }

    let bx0 = min_x.floor().max(0.0) as u32;
    let by0 = min_y.floor().max(0.0) as u32;
    let bx1 = (max_x.ceil().max(0.0) as u32).min(canvas_w - 1);
    let by1 = (max_y.ceil().max(0.0) as u32).min(canvas_h - 1);

    let border = 0.12f32;
    for y in by0..=by1 {
        let yf = y as f32;
        for x in bx0..=bx1 {
            let xf = x as f32;
            let fx = canvas_to_face[0] * xf + canvas_to_face[1] * yf + canvas_to_face[2];
            let fy = canvas_to_face[3] * xf + canvas_to_face[4] * yf + canvas_to_face[5];
            if fx < 0.0 || fy < 0.0 || fx >= max_f || fy >= max_f {
                continue;
            }

            let u = fx / max_f;
            let v = fy / max_f;
            let edge_dist = u.min(1.0 - u).min(v.min(1.0 - v));
            let mask_alpha = smoothstep(0.0, border, edge_dist) * s;
            if mask_alpha <= 1e-4 {
                continue;
            }

            let sample = sample_rgba_bilinear(restored, face_size, face_size, fx, fy);
            let off = ((y * canvas_w + x) * 4) as usize;
            let inv_a = 1.0 - mask_alpha;
            canvas[off] = (canvas[off] as f32 * inv_a + sample[0] * mask_alpha)
                .round()
                .clamp(0.0, 255.0) as u8;
            canvas[off + 1] = (canvas[off + 1] as f32 * inv_a + sample[1] * mask_alpha)
                .round()
                .clamp(0.0, 255.0) as u8;
            canvas[off + 2] = (canvas[off + 2] as f32 * inv_a + sample[2] * mask_alpha)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_transform_roundtrips_under_subpixel_error() {
        let src = GFPGAN_FFHQ_TEMPLATE_512;
        // Scale by 0.5, rotate ~12 degrees, translate by (80, 40)
        let angle = 12.0f32.to_radians();
        let sc = 0.5f32;
        let a = sc * angle.cos();
        let b = sc * angle.sin();
        let tx = 80.0f32;
        let ty = 40.0f32;

        let mut dst = [[0.0f32; 2]; 5];
        for i in 0..5 {
            dst[i][0] = a * src[i][0] - b * src[i][1] + tx;
            dst[i][1] = b * src[i][0] + a * src[i][1] + ty;
        }

        let m = estimate_similarity_transform(&src, &dst);
        let inv = invert_similarity_transform(&m);
        for i in 0..5 {
            let px = m[0] * src[i][0] + m[1] * src[i][1] + m[2];
            let py = m[3] * src[i][0] + m[4] * src[i][1] + m[5];
            assert!((px - dst[i][0]).abs() < 1e-3);
            assert!((py - dst[i][1]).abs() < 1e-3);

            let rx = inv[0] * px + inv[1] * py + inv[2];
            let ry = inv[3] * px + inv[4] * py + inv[5];
            assert!((rx - src[i][0]).abs() < 1e-3);
            assert!((ry - src[i][1]).abs() < 1e-3);
        }
    }

    #[test]
    fn nms_suppresses_overlapping_lower_score_face() {
        let f1 = DetectedFace {
            bbox: [10.0, 10.0, 100.0, 100.0],
            landmarks: [[0.0; 2]; 5],
            score: 0.92,
        };
        let f2 = DetectedFace {
            bbox: [14.0, 12.0, 100.0, 100.0],
            landmarks: [[0.0; 2]; 5],
            score: 0.78,
        };
        let f3 = DetectedFace {
            bbox: [200.0, 20.0, 80.0, 80.0],
            landmarks: [[0.0; 2]; 5],
            score: 0.85,
        };

        let kept = nms_faces(vec![f2, f3, f1], 0.3, 10);
        assert_eq!(kept.len(), 2);
        assert!((kept[0].score - 0.92).abs() < 1e-5);
        assert!((kept[1].score - 0.85).abs() < 1e-5);
    }

    #[test]
    fn composite_preserves_out_of_face_pixels_bit_for_bit() {
        let w = 64u32;
        let h = 64u32;
        let mut canvas = vec![42u8; (w * h * 4) as usize];
        for i in (3..canvas.len()).step_by(4) {
            canvas[i] = 255;
        }
        let original = canvas.clone();
        let restored = vec![240u8; (16 * 16 * 4) as usize];
        // Map canvas (20..35, 20..35) -> restored (0..15, 0..15)
        let canvas_to_face = [1.0, 0.0, -20.0, 0.0, 1.0, -20.0];
        composite_restored_face(&mut canvas, w, h, &restored, 16, &canvas_to_face, 1.0);

        // Center pixel updated to restored value
        let center_off = ((28 * w + 28) * 4) as usize;
        assert_eq!(canvas[center_off], 240);
        // Corner pixel far outside face untouched bit-for-bit
        assert_eq!(&canvas[0..4], &original[0..4]);
        let far_off = ((55 * w + 55) * 4) as usize;
        assert_eq!(&canvas[far_off..far_off + 4], &original[far_off..far_off + 4]);
    }
}
