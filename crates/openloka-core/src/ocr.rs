use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// A single recognized text line/region with pixel-space bounding box `[x, y, w, h]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct OcrTextBlock {
    pub text: String,
    pub confidence: f32,
    pub bbox: [f32; 4],
}

/// Complete offline OCR output returned to the Studio frontend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct OcrResult {
    pub blocks: Vec<OcrTextBlock>,
    pub full_text: String,
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub elapsed_ms: u64,
    pub image_width: u32,
    pub image_height: u32,
}

/// Pure DBNet probability-map post-processor.
///
/// Thresholds `prob_map` (`map_w * map_h`), runs 4-connected BFS labeling, filters tiny
/// noise components and low-mean-probability regions, applies DBNet box unclip expansion
/// `d = (area * unclip_ratio) / perimeter`, scales back to `(img_w, img_h)`, and sorts in
/// natural top-to-bottom / left-to-right reading order.
#[allow(clippy::too_many_arguments)]
pub fn extract_text_boxes(
    prob_map: &[f32],
    map_w: u32,
    map_h: u32,
    img_w: u32,
    img_h: u32,
    pixel_thresh: f32,
    box_thresh: f32,
    unclip_ratio: f32,
) -> Vec<[u32; 4]> {
    let mw = map_w as usize;
    let mh = map_h as usize;
    if mw == 0 || mh == 0 || img_w == 0 || img_h == 0 || prob_map.len() < mw * mh {
        return Vec::new();
    }

    let mut visited = vec![false; mw * mh];
    let mut queue = VecDeque::new();
    let mut raw_boxes: Vec<[f32; 4]> = Vec::new();

    for sy in 0..mh {
        for sx in 0..mw {
            let start_idx = sy * mw + sx;
            if visited[start_idx] || prob_map[start_idx] <= pixel_thresh {
                continue;
            }
            visited[start_idx] = true;
            queue.push_back((sx, sy));

            let mut min_x = sx;
            let mut max_x = sx;
            let mut min_y = sy;
            let mut max_y = sy;
            let mut count = 0usize;
            let mut prob_sum = 0.0f32;

            while let Some((cx, cy)) = queue.pop_front() {
                let idx = cy * mw + cx;
                count += 1;
                prob_sum += prob_map[idx];
                if cx < min_x {
                    min_x = cx;
                }
                if cx > max_x {
                    max_x = cx;
                }
                if cy < min_y {
                    min_y = cy;
                }
                if cy > max_y {
                    max_y = cy;
                }

                let neighbors = [
                    (cx.wrapping_sub(1), cy),
                    (cx + 1, cy),
                    (cx, cy.wrapping_sub(1)),
                    (cx, cy + 1),
                ];
                for (nx, ny) in neighbors {
                    if nx < mw && ny < mh {
                        let nidx = ny * mw + nx;
                        if !visited[nidx] && prob_map[nidx] > pixel_thresh {
                            visited[nidx] = true;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }

            if count < 4 {
                continue;
            }
            let mean_prob = prob_sum / count as f32;
            if mean_prob < box_thresh {
                continue;
            }

            let bw = (max_x - min_x + 1) as f32;
            let bh = (max_y - min_y + 1) as f32;
            if bw < 2.0 || bh < 2.0 {
                continue;
            }

            // DBNet rectangular unclip distance: d = (area * unclip_ratio) / perimeter
            let area = bw * bh;
            let perimeter = 2.0 * (bw + bh);
            let expand = (area * unclip_ratio) / perimeter.max(1e-6);

            let scale_x = img_w as f32 / mw as f32;
            let scale_y = img_h as f32 / mh as f32;

            let x0 = ((min_x as f32 - expand).max(0.0) * scale_x).clamp(0.0, (img_w - 1) as f32);
            let y0 = ((min_y as f32 - expand).max(0.0) * scale_y).clamp(0.0, (img_h - 1) as f32);
            let x1 = ((max_x as f32 + 1.0 + expand) * scale_x).clamp(x0 + 1.0, img_w as f32);
            let y1 = ((max_y as f32 + 1.0 + expand) * scale_y).clamp(y0 + 1.0, img_h as f32);
            raw_boxes.push([x0, y0, x1 - x0, y1 - y0]);
        }
    }

    sort_boxes_reading_order(&mut raw_boxes);
    raw_boxes
        .into_iter()
        .map(|[x, y, w, h]| {
            let rx = x.floor() as u32;
            let ry = y.floor() as u32;
            let rw = (w.ceil() as u32).max(1).min(img_w.saturating_sub(rx));
            let rh = (h.ceil() as u32).max(1).min(img_h.saturating_sub(ry));
            [rx, ry, rw, rh]
        })
        .collect()
}

/// Groups text boxes into visual rows when vertical centers overlap by > 50% of the
/// shorter box height, then sorts each row left-to-right.
pub fn sort_boxes_reading_order(boxes: &mut [[f32; 4]]) {
    boxes.sort_by(|a, b| {
        let ay = a[1] + a[3] * 0.5;
        let by = b[1] + b[3] * 0.5;
        ay.partial_cmp(&by).unwrap_or(std::cmp::Ordering::Equal)
    });

    if boxes.len() <= 1 {
        return;
    }

    let mut row_start = 0usize;
    while row_start < boxes.len() {
        let ref_y = boxes[row_start][1] + boxes[row_start][3] * 0.5;
        let ref_h = boxes[row_start][3].max(1.0);
        let mut row_end = row_start + 1;
        while row_end < boxes.len() {
            let cy = boxes[row_end][1] + boxes[row_end][3] * 0.5;
            let ch = boxes[row_end][3].max(1.0);
            let tol = ref_h.min(ch) * 0.5;
            if (cy - ref_y).abs() <= tol {
                row_end += 1;
            } else {
                break;
            }
        }
        boxes[row_start..row_end]
            .sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
        row_start = row_end;
    }
}

/// Pure CTC greedy decoder for PaddleOCR v4 recognition outputs (`[1, seq_len, num_classes]`).
///
/// Class index `0` is always the CTC blank token. Consecutive duplicate indices are collapsed.
/// Non-blank index `k` maps to `dict[k - 1]`, or `" "` when `k - 1 == dict.len()` (PaddleOCR's
/// appended trailing space token).
pub fn ctc_greedy_decode(
    probs: &[f32],
    seq_len: usize,
    num_classes: usize,
    dict: &[String],
) -> (String, f32) {
    if seq_len == 0 || num_classes == 0 || probs.len() < seq_len * num_classes {
        return (String::new(), 0.0);
    }

    let mut text = String::new();
    let mut conf_sum = 0.0f32;
    let mut conf_count = 0usize;
    let mut prev_idx = 0usize;

    for t in 0..seq_len {
        let row = &probs[t * num_classes..(t + 1) * num_classes];
        let mut best_idx = 0usize;
        let mut best_prob = f32::NEG_INFINITY;
        for (c, &p) in row.iter().enumerate() {
            if p > best_prob {
                best_prob = p;
                best_idx = c;
            }
        }

        if best_idx != 0 && best_idx != prev_idx {
            let dict_idx = best_idx - 1;
            if dict_idx < dict.len() {
                text.push_str(&dict[dict_idx]);
                conf_sum += best_prob.clamp(0.0, 1.0);
                conf_count += 1;
            } else if dict_idx == dict.len() {
                text.push(' ');
                conf_sum += best_prob.clamp(0.0, 1.0);
                conf_count += 1;
            }
        }
        prev_idx = best_idx;
    }

    let mean_conf = if conf_count > 0 {
        conf_sum / conf_count as f32
    } else {
        0.0
    };
    (text.trim().to_string(), mean_conf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_two_rows_in_reading_order() {
        let mw = 64u32;
        let mh = 64u32;
        let mut prob = vec![0.0f32; (mw * mh) as usize];
        let fill_rect = |buf: &mut [f32], x0: u32, y0: u32, x1: u32, y1: u32, v: f32| {
            for y in y0..y1 {
                for x in x0..x1 {
                    buf[(y * mw + x) as usize] = v;
                }
            }
        };

        // Row 2 placed earlier in memory? No, row 1 right then left, then row 2.
        fill_rect(&mut prob, 36, 10, 56, 16, 0.9);
        fill_rect(&mut prob, 6, 11, 24, 17, 0.85);
        fill_rect(&mut prob, 10, 40, 42, 46, 0.92);
        // Low-confidence noise blob should be filtered out.
        fill_rect(&mut prob, 50, 50, 55, 55, 0.35);

        let boxes = extract_text_boxes(&prob, mw, mh, 640, 640, 0.3, 0.5, 1.5);
        assert_eq!(boxes.len(), 3);
        // Row 1 left box comes first, then row 1 right, then row 2.
        assert!(boxes[0][0] < boxes[1][0]);
        assert!(boxes[0][1] < boxes[2][1]);
        assert!(boxes[1][1] < boxes[2][1]);
    }

    #[test]
    fn ctc_decode_collapses_repeats_blanks_and_space_token() {
        // dict: ["H", "i", "!"] -> indices: 0=blank, 1="H", 2="i", 3="!", 4=" " (trailing)
        let dict = vec!["H".to_string(), "i".to_string(), "!".to_string()];
        let num_classes = 5;
        let seq: Vec<usize> = vec![0, 1, 1, 0, 2, 4, 3, 3, 0];
        let mut probs = vec![0.01f32; seq.len() * num_classes];
        for (t, &cls) in seq.iter().enumerate() {
            probs[t * num_classes + cls] = 0.95;
        }

        let (text, conf) = ctc_greedy_decode(&probs, seq.len(), num_classes, &dict);
        assert_eq!(text, "Hi !");
        assert!((conf - 0.95).abs() < 1e-4);
    }
}
