pub mod avif_encoder;
pub mod gpu_engine;
pub mod shader_parser;
pub mod webp_encoder;

use std::collections::VecDeque;
use std::ffi::{c_char, CStr};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use avif_encoder::encode_and_save_avif;
use gpu_engine::{GpuEngine, GpuOutputFrame, InputPixelFormat, OutputFormat};
use webp_encoder::encode_and_save_webp;

/// Bounded capacity between GPU stage and CPU encode stage.
/// Caps in-flight uncompressed 4K frames (~25-33 MB each) to at most 2 (~50-66 MB).
const PIPELINE_QUEUE_CAP: usize = 2;

struct ShotJob {
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    stride: u32,
    pixel_fmt: InputPixelFormat,
    shader_list: String,
    target_w: u32,
    target_h: u32,
    output_fmt: OutputFormat,
    param1: u8, // AVIF: crf (1..63), WebP: quality (1..100)
    param2: u8, // AVIF: preset (0..13), WebP: compression (0..6)
    output_path: PathBuf,
    display_name: String,
}

struct EncodeJob {
    frame: GpuOutputFrame,
    param1: u8,
    param2: u8,
    output_path: PathBuf,
    display_name: String,
    gpu_secs: f64,
}

enum WorkerCommand {
    Prewarm(String),
    Run(ShotJob),
    ReleaseGpu,
    Shutdown,
}

struct PollNotification {
    is_error: bool,
    message: String,
}

struct WorkerState {
    tx: Sender<WorkerCommand>,
    gpu_handle: Option<JoinHandle<()>>,
    enc_handle: Option<JoinHandle<()>>,
}

static WORKER: OnceLock<Mutex<Option<WorkerState>>> = OnceLock::new();
static NOTIFICATIONS: OnceLock<Mutex<VecDeque<PollNotification>>> = OnceLock::new();
static BACKEND_INFO: OnceLock<Mutex<String>> = OnceLock::new();

fn notifications() -> &'static Mutex<VecDeque<PollNotification>> {
    NOTIFICATIONS.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn push_notification(is_error: bool, message: String) {
    if let Ok(mut q) = notifications().lock() {
        q.push_back(PollNotification { is_error, message });
    }
}

fn ensure_worker_tx() -> Result<Sender<WorkerCommand>, String> {
    let cell = WORKER.get_or_init(|| Mutex::new(None));
    let mut guard = cell
        .lock()
        .map_err(|_| "Worker mutex poisoned".to_string())?;

    if let Some(ref st) = *guard {
        return Ok(st.tx.clone());
    }

    let (tx, rx) = mpsc::channel::<WorkerCommand>();
    let (enc_tx, enc_rx) = mpsc::sync_channel::<EncodeJob>(PIPELINE_QUEUE_CAP);

    // Stage 2: CPU encode & save thread (SVT-AV1 or libwebp)
    // Drains every queued frame before exiting when enc_tx is dropped.
    let enc_handle = thread::Builder::new()
        .name("anime4k_shot_enc".to_string())
        .spawn(move || {
            while let Ok(job) = enc_rx.recv() {
                let t_enc = Instant::now();
                let (w, h, res) = match &job.frame {
                    GpuOutputFrame::Yuv420p10(yuv) => (
                        yuv.width,
                        yuv.height,
                        encode_and_save_avif(yuv, job.param1, job.param2, &job.output_path),
                    ),
                    GpuOutputFrame::Rgba8 {
                        width,
                        height,
                        data,
                    } => (
                        *width,
                        *height,
                        encode_and_save_webp(
                            data,
                            *width,
                            *height,
                            job.param1,
                            job.param2,
                            &job.output_path,
                        ),
                    ),
                };

                match res {
                    Ok(bytes) => {
                        let enc_secs = t_enc.elapsed().as_secs_f64();
                        let total_secs = job.gpu_secs + enc_secs;
                        let kb = (bytes as f64) / 1024.0;
                        push_notification(
                            false,
                            format!(
                                "{} ({}x{}, {:.0}KB, {:.2}s)",
                                job.display_name, w, h, kb, total_secs
                            ),
                        );
                    }
                    Err(e) => {
                        push_notification(true, format!("{}: {}", job.display_name, e));
                    }
                }
            }
        })
        .map_err(|e| format!("Failed to spawn encode thread: {}", e))?;

    // Stage 1: GPU Anime4K 4K + format conversion thread
    // Processes all queued Run jobs before handling Shutdown so no shots are lost.
    let gpu_handle = thread::Builder::new()
        .name("anime4k_shot_gpu".to_string())
        .spawn(move || {
            let mut engine: Option<GpuEngine> = None;
            while let Ok(cmd) = rx.recv() {
                match cmd {
                    WorkerCommand::Shutdown => break,
                    WorkerCommand::ReleaseGpu => {
                        engine = None;
                    }
                    WorkerCommand::Prewarm(shader_list) => {
                        if engine.is_none() {
                            if let Ok(eng) = GpuEngine::new() {
                                if let Ok(mut bi) = BACKEND_INFO
                                    .get_or_init(|| Mutex::new(String::new()))
                                    .lock()
                                {
                                    *bi = eng.backend_info().to_string();
                                }
                                engine = Some(eng);
                            }
                        }
                        if let Some(ref mut eng) = engine {
                            let _ = eng.prewarm_chain(&shader_list);
                        }
                    }
                    WorkerCommand::Run(job) => {
                        let t_gpu = Instant::now();
                        if engine.is_none() {
                            match GpuEngine::new() {
                                Ok(eng) => {
                                    if let Ok(mut bi) = BACKEND_INFO
                                        .get_or_init(|| Mutex::new(String::new()))
                                        .lock()
                                    {
                                        *bi = eng.backend_info().to_string();
                                    }
                                    engine = Some(eng);
                                }
                                Err(e) => {
                                    push_notification(true, format!("GPU 初期化失敗: {}", e));
                                    continue;
                                }
                            }
                        }

                        let eng = engine.as_mut().unwrap();
                        match eng.process_frame(
                            &job.pixels,
                            job.width,
                            job.height,
                            job.stride,
                            job.pixel_fmt,
                            &job.shader_list,
                            job.target_w,
                            job.target_h,
                            job.output_fmt,
                        ) {
                            Ok(frame) => {
                                let gpu_secs = t_gpu.elapsed().as_secs_f64();
                                let enc_job = EncodeJob {
                                    frame,
                                    param1: job.param1,
                                    param2: job.param2,
                                    output_path: job.output_path,
                                    display_name: job.display_name,
                                    gpu_secs,
                                };
                                if enc_tx.send(enc_job).is_err() {
                                    break;
                                }
                            }
                            Err(e) => {
                                push_notification(true, format!("{}: {}", job.display_name, e));
                            }
                        }
                    }
                }
            }
            drop(enc_tx);
        })
        .map_err(|e| format!("Failed to spawn GPU thread: {}", e))?;

    let ret = tx.clone();
    *guard = Some(WorkerState {
        tx,
        gpu_handle: Some(gpu_handle),
        enc_handle: Some(enc_handle),
    });
    Ok(ret)
}

unsafe fn cstr_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}

unsafe fn write_cstr(buf: *mut c_char, cap: usize, s: &str) {
    if buf.is_null() || cap == 0 {
        return;
    }
    let bytes = s.as_bytes();
    let n = bytes.len().min(cap - 1);
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, n);
    *buf.add(n) = 0;
}

/// Submit a raw frame (from mpv `screenshot-raw video`) to the 2-stage GPU -> encoder pipeline.
/// pixel_format: 0 = BGR0/BGRA (mpv default), 1 = RGBA.
/// output_format: 0 = AVIF (SVT-AV1 10-bit), 1 = WebP (libwebp 8-bit).
/// param1 / param2:
///   AVIF: crf (1..63), preset (0..13)
///   WebP: quality (1..100), compression (0..6)
/// target_w / target_h: 0, 0 = auto fit to 4K (3840x2160) preserving aspect ratio.
/// Returns 1 on success, 0 on failure.
#[no_mangle]
pub unsafe extern "C" fn anime4k_shot_submit(
    pixels: *const u8,
    pixel_len: usize,
    width: u32,
    height: u32,
    stride: u32,
    pixel_format: u32,
    shader_list: *const c_char,
    target_w: u32,
    target_h: u32,
    output_format: u32,
    param1: u8,
    param2: u8,
    output_path: *const c_char,
    display_name: *const c_char,
) -> i32 {
    if pixels.is_null() || width == 0 || height == 0 || stride < width * 4 {
        return 0;
    }
    let needed = (stride as usize).saturating_mul(height as usize);
    if pixel_len < needed {
        return 0;
    }

    let shader_str = cstr_to_string(shader_list);
    let out_str = cstr_to_string(output_path);
    if shader_str.is_empty() || out_str.is_empty() {
        return 0;
    }
    let disp_str = cstr_to_string(display_name);

    let data_copy = std::slice::from_raw_parts(pixels, needed).to_vec();
    let pixel_fmt = if pixel_format == 1 {
        InputPixelFormat::Rgba
    } else {
        InputPixelFormat::Bgr0
    };
    let output_fmt = if output_format == 1 {
        OutputFormat::Webp
    } else {
        OutputFormat::Avif
    };

    let job = ShotJob {
        pixels: data_copy,
        width,
        height,
        stride,
        pixel_fmt,
        shader_list: shader_str,
        target_w,
        target_h,
        output_fmt,
        param1,
        param2,
        output_path: PathBuf::from(out_str),
        display_name: disp_str,
    };

    match ensure_worker_tx() {
        Ok(tx) => {
            if tx.send(WorkerCommand::Run(job)).is_ok() {
                1
            } else {
                0
            }
        }
        Err(e) => {
            push_notification(true, e);
            0
        }
    }
}

/// Poll completion notifications.
/// Returns: 0 = none, 1 = success message, -1 = error message.
#[no_mangle]
pub unsafe extern "C" fn anime4k_shot_poll(out_buf: *mut c_char, out_cap: usize) -> i32 {
    if let Ok(mut q) = notifications().lock() {
        if let Some(note) = q.pop_front() {
            write_cstr(out_buf, out_cap, &note.message);
            return if note.is_error { -1 } else { 1 };
        }
    }
    0
}

/// Get active GPU backend name (after first job or prewarm initializes the GPU).
#[no_mangle]
pub unsafe extern "C" fn anime4k_shot_backend_name(out_buf: *mut c_char, out_cap: usize) -> i32 {
    if let Some(lock) = BACKEND_INFO.get() {
        if let Ok(s) = lock.lock() {
            if !s.is_empty() {
                write_cstr(out_buf, out_cap, &s);
                return 1;
            }
        }
    }
    0
}

/// Pre-initialize GPU context and compile the active shader chain in the background.
/// Returns 1 on success, 0 on failure.
#[no_mangle]
pub unsafe extern "C" fn anime4k_shot_prewarm(shader_list: *const c_char) -> i32 {
    let shader_str = cstr_to_string(shader_list);
    if shader_str.is_empty() {
        return 0;
    }
    match ensure_worker_tx() {
        Ok(tx) => {
            if tx.send(WorkerCommand::Prewarm(shader_str)).is_ok() {
                1
            } else {
                0
            }
        }
        Err(_) => 0,
    }
}

/// Release GPU resources while keeping the worker threads ready (e.g. when shaders are turned off).
#[no_mangle]
pub extern "C" fn anime4k_shot_release() {
    if let Some(cell) = WORKER.get() {
        if let Ok(guard) = cell.lock() {
            if let Some(ref st) = *guard {
                let _ = st.tx.send(WorkerCommand::ReleaseGpu);
            }
        }
    }
}

/// Gracefully drain all pending screenshots, shut down both pipeline threads, and release GPU resources.
#[no_mangle]
pub extern "C" fn anime4k_shot_shutdown() {
    if let Some(cell) = WORKER.get() {
        if let Ok(mut guard) = cell.lock() {
            if let Some(mut st) = guard.take() {
                let _ = st.tx.send(WorkerCommand::Shutdown);
                drop(st.tx);
                if let Some(h) = st.gpu_handle.take() {
                    let _ = h.join();
                }
                if let Some(h) = st.enc_handle.take() {
                    let _ = h.join();
                }
            }
        }
    }
}
