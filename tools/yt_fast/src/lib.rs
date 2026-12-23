mod innertube;
mod stream_proxy;

use std::ffi::CStr;
use std::os::raw::c_char;

/// Returns 1 if `url` is a supported YouTube URL, 0 otherwise.
#[no_mangle]
pub extern "C" fn yt_fast_is_youtube(url: *const c_char) -> i32 {
    if url.is_null() {
        return 0;
    }
    let Ok(s) = unsafe { CStr::from_ptr(url) }.to_str() else {
        return 0;
    };
    if innertube::extract_youtube_video_id(s).is_some() {
        1
    } else {
        0
    }
}

/// Resolves a YouTube URL via InnerTube and starts the local HTTP prefetch proxy.
/// Writes a null-terminated UTF-8 URL (`edl://...` or `http://127.0.0.1:...`) into `out_buf`.
///
/// Return codes:
///   1 = resolved and written to `out_buf`
///   0 = not a YouTube URL (skip)
///  -1 = failed to resolve (caller should fall back to yt-dlp)
#[no_mangle]
pub extern "C" fn yt_fast_resolve(url: *const c_char, out_buf: *mut c_char, out_cap: usize) -> i32 {
    if url.is_null() || out_buf.is_null() || out_cap == 0 {
        return -1;
    }
    let Ok(s) = unsafe { CStr::from_ptr(url) }.to_str() else {
        return -1;
    };
    let Some(video_id) = innertube::extract_youtube_video_id(s) else {
        return 0;
    };
    let proxy_url = match stream_proxy::proxy_url_for_youtube(&video_id) {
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
