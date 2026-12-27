use std::ffi::CStr;
use std::os::raw::c_char;
use yt_stream_engine::innertube::{self, StreamFormatFilter};
use yt_stream_engine::{stream_proxy, subtitles};

/// Returns 1 if `url` is a supported YouTube URL, 0 otherwise.
#[no_mangle]
pub extern "C" fn yt_fast_is_youtube(url: *const c_char) -> i32 {
    if url.is_null() {
        return 0;
    }
    let Ok(s) = unsafe { CStr::from_ptr(url) }.to_str() else {
        return 0;
    };
    i32::from(innertube::extract_youtube_video_id(s).is_some())
}

/// Resolves a YouTube URL via InnerTube with optional format constraints and starts the local HTTP proxy.
/// Writes a null-terminated UTF-8 URL (`edl://...` or `http://127.0.0.1:...`) into `out_buf`.
///
/// Return codes:
///   1 = resolved and written to `out_buf`
///   0 = not a YouTube URL (skip)
///  -1 = failed to resolve (caller should fall back to yt-dlp)
#[no_mangle]
pub extern "C" fn yt_fast_resolve_opts(
    url: *const c_char,
    max_height: u64,
    audio_only: i32,
    single_stream: i32,
    out_buf: *mut c_char,
    out_cap: usize,
) -> i32 {
    if url.is_null() || out_buf.is_null() || out_cap == 0 {
        return -1;
    }
    let Ok(s) = unsafe { CStr::from_ptr(url) }.to_str() else {
        return -1;
    };
    let Some(video_id) = innertube::extract_youtube_video_id(s) else {
        return 0;
    };
    let filter = StreamFormatFilter {
        max_height: (max_height > 0).then_some(max_height),
        audio_only: audio_only != 0,
        single_stream: single_stream != 0,
    };
    let proxy_url = match stream_proxy::proxy_url_for_youtube_with_filter(&video_id, filter) {
        Ok(u) => u,
        Err(e) => {
            eprintln!("[yt_fast] resolve failed for {video_id}: {e}");
            return -1;
        }
    };
    let bytes = proxy_url.as_bytes();
    if bytes.len() + 1 > out_cap {
        return -1;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf as *mut u8, bytes.len());
        *out_buf.add(bytes.len()) = 0;
    }
    1
}

/// Resolves a YouTube URL via InnerTube using default (highest-quality) settings.
#[no_mangle]
pub extern "C" fn yt_fast_resolve(url: *const c_char, out_buf: *mut c_char, out_cap: usize) -> i32 {
    yt_fast_resolve_opts(url, 0, 0, 0, out_buf, out_cap)
}

/// Starts a background worker to fetch title and (optionally) subtitles via yt-dlp.
/// Returns a positive job ID, or 0 on invalid arguments.
#[no_mangle]
pub extern "C" fn yt_fast_meta_start_opts(
    url: *const c_char,
    ytdlp_path: *const c_char,
    fetch_sub: i32,
) -> u64 {
    if url.is_null() {
        return 0;
    }
    let Ok(url_str) = unsafe { CStr::from_ptr(url) }.to_str() else {
        return 0;
    };
    let ytdlp_str = if ytdlp_path.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(ytdlp_path) }
            .to_str()
            .unwrap_or("")
            .to_string()
    };
    subtitles::start_meta_job_opts(url_str.to_string(), ytdlp_str, fetch_sub != 0)
}

/// Starts a background worker to fetch title and normalized/translated local VTT subtitles via yt-dlp.
/// Returns a positive job ID, or 0 on invalid arguments.
#[no_mangle]
pub extern "C" fn yt_fast_meta_start(url: *const c_char, ytdlp_path: *const c_char) -> u64 {
    yt_fast_meta_start_opts(url, ytdlp_path, 1)
}

/// Polls one JSON event from the background subtitle/metadata worker.
///
/// Return codes:
///   1 = event written to `out_buf`
///   0 = still running, no pending event
///  -1 = finished or cancelled
#[no_mangle]
pub extern "C" fn yt_fast_meta_poll(job_id: u64, out_buf: *mut c_char, out_cap: usize) -> i32 {
    if out_buf.is_null() || out_cap == 0 {
        return -1;
    }
    match subtitles::poll_meta_event(job_id) {
        Ok(Some(ev)) => {
            let bytes = ev.as_bytes();
            if bytes.len() + 1 > out_cap {
                return 0;
            }
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf as *mut u8, bytes.len());
                *out_buf.add(bytes.len()) = 0;
            }
            1
        }
        Ok(None) => 0,
        Err(()) => -1,
    }
}

/// Cancels an active metadata/subtitle job (pass 0 to cancel any active job).
#[no_mangle]
pub extern "C" fn yt_fast_meta_cancel(job_id: u64) {
    subtitles::cancel_meta_job(job_id);
}

/// Removes all temporary subtitle files created by this DLL.
#[no_mangle]
pub extern "C" fn yt_fast_meta_cleanup() {
    subtitles::cleanup_all_temp_files();
}
