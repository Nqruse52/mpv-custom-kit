use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anime4k_shot::avif_encoder::encode_and_save_avif;
use anime4k_shot::gpu_engine::{GpuEngine, InputPixelFormat};

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        println!(
            "Usage: anime4k_4k --shaders <a.glsl;b.glsl;...> [--out <dir_or_file>] [--crf 20] [--preset 8] [--width 0] [--height 0] <input_image_or_dir>..."
        );
        return Ok(());
    }

    let mut shaders = String::new();
    let mut out_arg: Option<PathBuf> = None;
    let mut crf: u8 = 20;
    let mut preset: u8 = 8;
    let mut target_w: u32 = 0;
    let mut target_h: u32 = 0;
    let mut inputs: Vec<PathBuf> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--shaders" => {
                i += 1;
                shaders = args.get(i).cloned().ok_or("--shaders requires value")?;
            }
            "--out" => {
                i += 1;
                out_arg = Some(PathBuf::from(
                    args.get(i).ok_or("--out requires value")?,
                ));
            }
            "--crf" => {
                i += 1;
                crf = args
                    .get(i)
                    .ok_or("--crf requires value")?
                    .parse()
                    .map_err(|_| "invalid --crf")?;
            }
            "--preset" => {
                i += 1;
                preset = args
                    .get(i)
                    .ok_or("--preset requires value")?
                    .parse()
                    .map_err(|_| "invalid --preset")?;
            }
            "--width" => {
                i += 1;
                target_w = args
                    .get(i)
                    .ok_or("--width requires value")?
                    .parse()
                    .map_err(|_| "invalid --width")?;
            }
            "--height" => {
                i += 1;
                target_h = args
                    .get(i)
                    .ok_or("--height requires value")?
                    .parse()
                    .map_err(|_| "invalid --height")?;
            }
            other => inputs.push(PathBuf::from(other)),
        }
        i += 1;
    }

    if shaders.is_empty() {
        return Err("--shaders is required".to_string());
    }
    if inputs.is_empty() {
        return Err("At least one input image or directory is required".to_string());
    }

    let mut files: Vec<PathBuf> = Vec::new();
    for inp in inputs {
        if inp.is_dir() {
            for entry in fs::read_dir(&inp).map_err(|e| e.to_string())? {
                let p = entry.map_err(|e| e.to_string())?.path();
                if is_supported_image(&p) {
                    files.push(p);
                }
            }
        } else {
            files.push(inp);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err("No supported images found".to_string());
    }

    let t_init = Instant::now();
    let mut engine = GpuEngine::new()?;
    println!(
        "GPU initialized: {} ({:.3}s)",
        engine.backend_info(),
        t_init.elapsed().as_secs_f64()
    );

    let single_file_out = files.len() == 1
        && out_arg
            .as_ref()
            .is_some_and(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("avif")));

    for file in &files {
        let t_all = Instant::now();
        let img = image::open(file)
            .map_err(|e| format!("Failed to open '{}': {}", file.display(), e))?
            .to_rgba8();
        let (w, h) = img.dimensions();
        let t_gpu = Instant::now();
        let yuv = engine.process_to_yuv420p10(
            img.as_raw(),
            w,
            h,
            w * 4,
            InputPixelFormat::Rgba,
            &shaders,
            target_w,
            target_h,
        )?;
        let gpu_ms = t_gpu.elapsed().as_secs_f64() * 1000.0;

        let out_path = if single_file_out {
            out_arg.clone().unwrap()
        } else {
            let stem = file
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("output");
            let dir = match out_arg {
                Some(ref d) => d.clone(),
                None => file.parent().unwrap_or_else(|| Path::new(".")).to_path_buf(),
            };
            dir.join(format!("{}_4k.avif", stem))
        };

        let t_enc = Instant::now();
        let bytes = encode_and_save_avif(&yuv, crf, preset, &out_path)?;
        let enc_ms = t_enc.elapsed().as_secs_f64() * 1000.0;
        let total_ms = t_all.elapsed().as_secs_f64() * 1000.0;

        println!(
            "{} -> {} ({}x{} -> {}x{}, {:.1} KB) | gpu={:.1}ms enc={:.1}ms total={:.1}ms",
            file.display(),
            out_path.display(),
            w,
            h,
            yuv.width,
            yuv.height,
            (bytes as f64) / 1024.0,
            gpu_ms,
            enc_ms,
            total_ms
        );
    }

    Ok(())
}

fn is_supported_image(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp"
    )
}
