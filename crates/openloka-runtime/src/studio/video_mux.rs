use std::path::Path;

use image::RgbImage;
use openloka_core::AppError;

/// Aligns `(w, h)` down to even dimensions required by H.264 YUV420 encoders (min 2x2).
pub fn align_even_video_dims(w: u32, h: u32) -> (u32, u32) {
    ((w & !1).max(2), (h & !1).max(2))
}

/// Converts a top-down RGB image to a bottom-up BGRA (`RGB32`) buffer matching
/// Windows Media Foundation's default uncompressed input stride orientation.
#[cfg(any(windows, test))]
pub(crate) fn rgb_to_bottom_up_bgra(img: &RgbImage, dst_w: u32, dst_h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    let src_w = img.width().min(dst_w);
    let src_h = img.height().min(dst_h);
    for y in 0..src_h {
        let dst_row = (dst_h - 1 - y) as usize * dst_w as usize * 4;
        for x in 0..src_w {
            let p = img.get_pixel(x, y);
            let off = dst_row + x as usize * 4;
            out[off] = p[2]; // B
            out[off + 1] = p[1]; // G
            out[off + 2] = p[0]; // R
            out[off + 3] = 255; // A
        }
    }
    out
}

/// Encodes a sequence of RGB frames to an H.264 `.mp4` file using native Windows Media
/// Foundation (`IMFSinkWriter`) with zero FFmpeg or Python dependencies.
#[cfg(windows)]
pub fn encode_frames_to_mp4(
    frames: &[RgbImage],
    fps: u32,
    output_path: &Path,
) -> Result<(), AppError> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
    use windows::Win32::Media::MediaFoundation::{
        IMFMediaBuffer, IMFMediaType, IMFSample, IMFSinkWriter, MFCreateMediaType,
        MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL, MFMediaType_Video,
        MFShutdown, MFStartup, MFVideoFormat_H264, MFVideoFormat_RGB32,
        MFVideoInterlace_Progressive, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
        MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
        MF_VERSION, MFSTARTUP_NOSOCKET,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    if frames.is_empty() {
        return Err(AppError::InvalidArgument("Cannot encode empty video frame list".to_string()));
    }
    if fps == 0 {
        return Err(AppError::InvalidArgument("Video FPS must be greater than zero".to_string()));
    }

    let (width, height) = align_even_video_dims(frames[0].width(), frames[0].height());
    let frame_duration_hns = (10_000_000u64 / fps as u64).max(1) as i64;
    let avg_bitrate = ((width as u64 * height as u64 * fps as u64) / 4).clamp(1_000_000, 16_000_000) as u32;
    let frame_size_attr = ((width as u64) << 32) | (height as u64);
    let frame_rate_attr = ((fps as u64) << 32) | 1u64;
    let par_attr = (1u64 << 32) | 1u64;
    let out_str = HSTRING::from(output_path.to_string_lossy().as_ref());

    if let Some(parent) = output_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::remove_file(output_path);

    unsafe {
        let com_hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let should_uninit_com = com_hr == S_OK || com_hr == S_FALSE;
        if com_hr.is_err() && com_hr != RPC_E_CHANGED_MODE {
            return Err(AppError::EngineStartFailed(format!(
                "CoInitializeEx failed: {com_hr:?}"
            )));
        }

        struct ComMfGuard(bool);
        impl Drop for ComMfGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = MFShutdown();
                    if self.0 {
                        CoUninitialize();
                    }
                }
            }
        }

        MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)
            .map_err(|e| {
                if should_uninit_com {
                    CoUninitialize();
                }
                AppError::EngineStartFailed(format!("MFStartup failed: {e}"))
            })?;
        let _guard = ComMfGuard(should_uninit_com);

        let writer: IMFSinkWriter = MFCreateSinkWriterFromURL(&out_str, None, None)
            .map_err(|e| AppError::EngineStartFailed(format!("MFCreateSinkWriterFromURL failed: {e}")))?;

        let out_type: IMFMediaType = MFCreateMediaType()
            .map_err(|e| AppError::EngineStartFailed(format!("MFCreateMediaType(out) failed: {e}")))?;
        out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(mf_err)?;
        out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).map_err(mf_err)?;
        out_type.SetUINT32(&MF_MT_AVG_BITRATE, avg_bitrate).map_err(mf_err)?;
        out_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(mf_err)?;
        out_type.SetUINT64(&MF_MT_FRAME_SIZE, frame_size_attr).map_err(mf_err)?;
        out_type.SetUINT64(&MF_MT_FRAME_RATE, frame_rate_attr).map_err(mf_err)?;
        out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, par_attr).map_err(mf_err)?;

        let stream_index = writer.AddStream(&out_type).map_err(mf_err)?;

        let in_type: IMFMediaType = MFCreateMediaType()
            .map_err(|e| AppError::EngineStartFailed(format!("MFCreateMediaType(in) failed: {e}")))?;
        in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(mf_err)?;
        in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(mf_err)?;
        in_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(mf_err)?;
        in_type.SetUINT64(&MF_MT_FRAME_SIZE, frame_size_attr).map_err(mf_err)?;
        in_type.SetUINT64(&MF_MT_FRAME_RATE, frame_rate_attr).map_err(mf_err)?;
        in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, par_attr).map_err(mf_err)?;

        writer.SetInputMediaType(stream_index, &in_type, None).map_err(mf_err)?;
        writer.BeginWriting().map_err(mf_err)?;

        let byte_len = (width as usize) * (height as usize) * 4;
        for (idx, frame) in frames.iter().enumerate() {
            let bgra = rgb_to_bottom_up_bgra(frame, width, height);
            let buffer: IMFMediaBuffer = MFCreateMemoryBuffer(byte_len as u32).map_err(mf_err)?;
            let mut ptr: *mut u8 = std::ptr::null_mut();
            buffer.Lock(&mut ptr, None, None).map_err(mf_err)?;
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), ptr, byte_len);
            buffer.Unlock().map_err(mf_err)?;
            buffer.SetCurrentLength(byte_len as u32).map_err(mf_err)?;

            let sample: IMFSample = MFCreateSample().map_err(mf_err)?;
            sample.AddBuffer(&buffer).map_err(mf_err)?;
            sample.SetSampleTime(idx as i64 * frame_duration_hns).map_err(mf_err)?;
            sample.SetSampleDuration(frame_duration_hns).map_err(mf_err)?;
            writer.WriteSample(stream_index, &sample).map_err(mf_err)?;
        }

        writer.Finalize().map_err(mf_err)?;
    }

    Ok(())
}

#[cfg(windows)]
fn mf_err(e: windows::core::Error) -> AppError {
    AppError::EngineStartFailed(format!("Windows Media Foundation error: {e}"))
}

#[cfg(not(windows))]
pub fn encode_frames_to_mp4(
    _frames: &[RgbImage],
    _fps: u32,
    _output_path: &Path,
) -> Result<(), AppError> {
    Err(AppError::EngineUnsupported(
        "Native MP4 muxer is currently implemented for Windows Media Foundation".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_odd_dims_down_to_even() {
        assert_eq!(align_even_video_dims(833, 481), (832, 480));
        assert_eq!(align_even_video_dims(1, 1), (2, 2));
    }

    #[cfg(windows)]
    #[test]
    fn encodes_synthetic_rgb_frames_to_valid_mp4() {
        let frames: Vec<RgbImage> = (0..4)
            .map(|i| {
                RgbImage::from_fn(128, 128, |x, y| {
                    image::Rgb([
                        ((x + i * 24) % 255) as u8,
                        ((y + i * 16) % 255) as u8,
                        (120 + i * 20) as u8,
                    ])
                })
            })
            .collect();
        let out_path = std::env::temp_dir().join(format!(
            "openloka_mf_test_{}.mp4",
            uuid::Uuid::new_v4().simple()
        ));
        encode_frames_to_mp4(&frames, 16, &out_path).expect("Media Foundation H.264 encode failed");
        let bytes = std::fs::read(&out_path).expect("expected output mp4");
        let _ = std::fs::remove_file(&out_path);
        assert!(bytes.len() > 500, "MP4 too small: {} bytes", bytes.len());
        assert_eq!(&bytes[4..8], b"ftyp", "missing MP4 ftyp header");
    }
}
