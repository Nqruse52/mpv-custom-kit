use std::fs;
use std::path::Path;

pub fn encode_and_save_webp(
    rgba: &[u8],
    width: u32,
    height: u32,
    quality: u8,
    compression: u8,
    output_path: &Path,
) -> Result<usize, String> {
    let mut config = webp::WebPConfig::new().map_err(|_| "WebPConfig init failed".to_string())?;
    config.lossless = 0;
    config.quality = (quality.clamp(1, 100)) as f32;
    config.method = (compression.min(6)) as i32;
    config.thread_level = 1;

    let encoder = webp::Encoder::from_rgba(rgba, width, height);
    let webp_mem = encoder
        .encode_advanced(&config)
        .map_err(|e| format!("WebP encode failed: {:?}", e))?;

    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output dir: {}", e))?;
        }
    }

    let bytes = webp_mem.as_ref();
    let tmp_path = output_path.with_extension("webp.tmp");
    fs::write(&tmp_path, bytes).map_err(|e| format!("Failed to write temp WebP: {}", e))?;
    if let Err(e) = fs::rename(&tmp_path, output_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to finalize WebP file: {}", e));
    }

    Ok(bytes.len())
}
