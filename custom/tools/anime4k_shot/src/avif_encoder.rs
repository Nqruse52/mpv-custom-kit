use std::fs;
use std::path::Path;
use std::sync::Once;

use avif_serialize::{constants as avif_const, Aviffy};
use shiguredo_svt_av1::{
    ColorFormat, ColorPrimaries, ColorRange, EncodeOptions, Encoder, EncoderConfig, FrameData,
    MatrixCoefficients, RcMode, TransferCharacteristics, Tune,
};

use crate::gpu_engine::Yuv420p10Frame;

static SVT_LOG_INIT: Once = Once::new();

#[cfg(windows)]
extern "C" {
    fn _putenv_s(name: *const std::ffi::c_char, value: *const std::ffi::c_char) -> i32;
}

fn ensure_quiet_svt_log() {
    SVT_LOG_INIT.call_once(|| {
        if std::env::var_os("SVT_LOG").is_none() {
            std::env::set_var("SVT_LOG", "1");
            #[cfg(windows)]
            unsafe {
                let _ = _putenv_s(c"SVT_LOG".as_ptr(), c"1".as_ptr());
            }
        }
    });
}

pub fn encode_and_save_avif(
    frame: &Yuv420p10Frame,
    crf: u8,
    preset: u8,
    output_path: &Path,
) -> Result<usize, String> {
    let avif_bytes = encode_yuv420p10_to_avif(frame, crf, preset)?;

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output dir: {}", e))?;
        }
    }

    let tmp_path = output_path.with_extension("avif.tmp");
    fs::write(&tmp_path, &avif_bytes)
        .map_err(|e| format!("Failed to write temp AVIF: {}", e))?;
    if let Err(e) = fs::rename(&tmp_path, output_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to finalize AVIF file: {}", e));
    }

    Ok(avif_bytes.len())
}

pub fn encode_yuv420p10_to_avif(
    frame: &Yuv420p10Frame,
    crf: u8,
    preset: u8,
) -> Result<Vec<u8>, String> {
    ensure_quiet_svt_log();
    let w = frame.width as usize;
    let h = frame.height as usize;

    let mut config = EncoderConfig::new(w, h, ColorFormat::I42010);
    config.rate_control_mode = RcMode::CqpOrCrf;
    config.target_bit_rate = 0;
    config.qp = Some(crf.clamp(1, 63));
    config.enc_mode = preset.min(13);
    config.avif = Some(true);
    config.tune = Some(Tune::Iq);
    config.color_primaries = Some(ColorPrimaries::Bt709);
    config.transfer_characteristics = Some(TransferCharacteristics::Bt709);
    config.matrix_coefficients = Some(MatrixCoefficients::Bt709);
    config.color_range = Some(ColorRange::Studio);

    let mut encoder = match Encoder::new(config.clone()) {
        Ok(enc) => enc,
        Err(_) => {
            config.tune = Some(Tune::Vq);
            Encoder::new(config).map_err(|e| format!("SVT-AV1 init failed: {}", e))?
        }
    };

    let input = FrameData::I42010 {
        y: &frame.y,
        u: &frame.u,
        v: &frame.v,
    };

    encoder
        .encode(&input, &EncodeOptions { force_keyframe: true })
        .map_err(|e| format!("SVT-AV1 encode failed: {}", e))?;
    encoder
        .finish()
        .map_err(|e| format!("SVT-AV1 finish failed: {}", e))?;

    let mut av1_payload = Vec::new();
    while let Some(pkt) = encoder
        .next_frame()
        .map_err(|e| format!("SVT-AV1 next_frame failed: {}", e))?
    {
        if !pkt.data().is_empty() {
            av1_payload.extend_from_slice(pkt.data());
        }
    }

    if av1_payload.is_empty() {
        return Err("SVT-AV1 produced empty bitstream".to_string());
    }

    let mut aviffy = Aviffy::new();
    aviffy
        .set_seq_profile(0)
        .set_chroma_subsampling((true, true))
        .set_color_primaries(avif_const::ColorPrimaries::Bt709)
        .set_transfer_characteristics(avif_const::TransferCharacteristics::Bt709)
        .set_matrix_coefficients(avif_const::MatrixCoefficients::Bt709)
        .set_full_color_range(false);

    let mut out = Vec::with_capacity(av1_payload.len() + 512);
    aviffy
        .write(&mut out, &av1_payload, None, frame.width, frame.height, 10)
        .map_err(|e| format!("AVIF mux failed: {}", e))?;

    Ok(out)
}
