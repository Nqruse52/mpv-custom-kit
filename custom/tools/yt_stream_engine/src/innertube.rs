use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use ureq::Agent;

const PLAYER_ENDPOINT: &str =
    "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false";
const URL_CACHE_TTL: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Debug)]
pub struct StreamPart {
    pub url: String,
    pub content_length: Option<u64>,
    pub user_agent: String,
    pub mime_type: String,
    pub height: u64,
    pub fps: u64,
}

#[derive(Clone, Debug)]
pub enum ResolvedMedia {
    Split {
        video: StreamPart,
        audio: StreamPart,
    },
    Single {
        media: StreamPart,
    },
}

/// Format selection constraints passed from callers (e.g. mpv `ytdl-format` / `--no-video`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct StreamFormatFilter {
    /// Maximum desired video height in pixels (`None` = best available).
    pub max_height: Option<u64>,
    /// When true, resolve only the best audio track.
    pub audio_only: bool,
    /// When true, prefer muxed single-stream formats (`streamingData.formats`).
    pub single_stream: bool,
}

impl StreamFormatFilter {
    /// Cache key suffix so different quality/audio modes never collide.
    pub fn cache_key(self) -> String {
        format!(
            "h={};a={};s={}",
            self.max_height.map_or(0, |h| h),
            u8::from(self.audio_only),
            u8::from(self.single_stream)
        )
    }
}

struct ClientProfile {
    name: &'static str,
    id: &'static str,
    version: &'static str,
    ua: &'static str,
    device_make: &'static str,
    device_model: &'static str,
    os_name: &'static str,
    os_version: &'static str,
    android_sdk: Option<u32>,
}

const ANDROID_VR: ClientProfile = ClientProfile {
    name: "ANDROID_VR",
    id: "28",
    version: "1.73.21",
    ua: "com.google.android.apps.youtube.vr.pico/1.73.21 (Linux; U; Android 10; A8110 Build/QKQ1) gzip",
    device_make: "Pico",
    device_model: "A8110",
    os_name: "Android",
    os_version: "10",
    android_sdk: Some(29),
};

const VISIONOS: ClientProfile = ClientProfile {
    name: "VISIONOS",
    id: "101",
    version: "1.02",
    ua: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)",
    device_make: "Apple",
    device_model: "RealityDevice17,1",
    os_name: "visionOS",
    os_version: "26.5.23O471",
    android_sdk: None,
};

const IOS_PRODUCER: ClientProfile = ClientProfile {
    name: "IOS_PRODUCER",
    id: "92",
    version: "0.147.945",
    ua: "com.google.android.youtube/0.147.945 (iPhone16,2; U; CPU OS 18_3_2 like Mac OS X)",
    device_make: "Apple",
    device_model: "iPhone16,2",
    os_name: "iPhone",
    os_version: "18.3.2.22D82",
    android_sdk: None,
};

fn cache() -> &'static Mutex<HashMap<(String, StreamFormatFilter), (ResolvedMedia, Instant)>> {
    static CACHE: OnceLock<Mutex<HashMap<(String, StreamFormatFilter), (ResolvedMedia, Instant)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn make_innertube_agent() -> Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(8))
        .timeout_write(Duration::from_secs(5))
        .build()
}

fn is_valid_video_id(s: &str) -> bool {
    s.len() == 11
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Extract an 11-character YouTube video ID from common YouTube URL formats.
pub fn extract_youtube_video_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if is_valid_video_id(trimmed) {
        return Some(trimmed.to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return None;
    }

    let without_scheme = trimmed.split_once("://")?.1;
    let (host_port, rest) = match without_scheme.find('/') {
        Some(idx) => (&without_scheme[..idx], &without_scheme[idx + 1..]),
        None => (without_scheme, ""),
    };
    let host = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_yt = host == "youtu.be"
        || host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com");
    if !is_yt {
        return None;
    }

    let (path, query) = match rest.split_once('?') {
        Some((p, q)) => (p, q.split('#').next().unwrap_or("")),
        None => (rest.split('#').next().unwrap_or(""), ""),
    };

    if host == "youtu.be" {
        let seg = path.split('/').next().unwrap_or("");
        return is_valid_video_id(seg).then(|| seg.to_string());
    }

    for pair in query.split('&') {
        if let Some(val) = pair.strip_prefix("v=") {
            let candidate = val.split('&').next().unwrap_or("");
            if is_valid_video_id(candidate) {
                return Some(candidate.to_string());
            }
        }
    }

    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() >= 2 && matches!(segs[0], "shorts" | "live" | "embed" | "v") {
        if is_valid_video_id(segs[1]) {
            return Some(segs[1].to_string());
        }
    }

    None
}

fn fetch_player(agent: &Agent, video_id: &str, client: &ClientProfile) -> Result<Value, String> {
    let mut client_obj = json!({
        "clientName": client.name,
        "clientVersion": client.version,
        "deviceMake": client.device_make,
        "deviceModel": client.device_model,
        "userAgent": client.ua,
        "osName": client.os_name,
        "osVersion": client.os_version,
        "hl": "ja",
        "gl": "JP",
    });
    if let Some(sdk) = client.android_sdk {
        client_obj["androidSdkVersion"] = json!(sdk);
    }

    let body = json!({
        "context": {
            "client": client_obj
        },
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
    });

    let payload = body.to_string();
    let resp = agent
        .post(PLAYER_ENDPOINT)
        .set("User-Agent", client.ua)
        .set("X-YouTube-Client-Name", client.id)
        .set("X-YouTube-Client-Version", client.version)
        .set("Content-Type", "application/json")
        .send_string(&payload)
        .map_err(|e| format!("InnerTube {} HTTP error: {}", client.name, e))?;

    let val: Value = serde_json::from_reader(resp.into_reader())
        .map_err(|e| format!("InnerTube {} JSON error: {}", client.name, e))?;

    let status = val["playabilityStatus"]["status"].as_str().unwrap_or("");
    if status != "OK" {
        let reason = val["playabilityStatus"]["reason"]
            .as_str()
            .unwrap_or("unplayable");
        return Err(format!(
            "InnerTube {} status={}: {}",
            client.name, status, reason
        ));
    }

    Ok(val)
}

fn parse_stream_part(fmt: &Value, ua: &str) -> Option<StreamPart> {
    let url = fmt["url"].as_str()?.trim();
    if url.is_empty() {
        return None;
    }
    let content_length = fmt["contentLength"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| fmt["contentLength"].as_u64());
    let mime_type = fmt["mimeType"].as_str().unwrap_or("").to_string();
    let height = fmt["height"].as_u64().unwrap_or(0);
    let fps = fmt["fps"].as_u64().unwrap_or(0);
    Some(StreamPart {
        url: url.to_string(),
        content_length,
        user_agent: ua.to_string(),
        mime_type,
        height,
        fps,
    })
}

fn format_bitrate(fmt: &Value) -> u64 {
    fmt["averageBitrate"]
        .as_u64()
        .or_else(|| fmt["bitrate"].as_u64())
        .unwrap_or(0)
}

fn codec_rank(mime: &str) -> u8 {
    if mime.contains("av01") {
        3
    } else if mime.contains("vp9") || mime.contains("vp09") {
        2
    } else if mime.contains("avc1") {
        1
    } else {
        0
    }
}

fn pick_best_audio(adaptive: &[Value], ua: &str) -> Option<StreamPart> {
    adaptive
        .iter()
        .filter(|f| {
            f["url"].as_str().is_some()
                && f["mimeType"]
                    .as_str()
                    .is_some_and(|m| m.starts_with("audio/"))
        })
        .max_by_key(|f| {
            let is_default = u8::from(f["audioTrack"]["audioIsDefault"].as_bool().unwrap_or(false));
            let is_opus = u8::from(f["mimeType"].as_str().is_some_and(|m| m.contains("opus")));
            let br = format_bitrate(f);
            (is_default, is_opus, br)
        })
        .and_then(|f| parse_stream_part(f, ua))
}

fn pick_best_video(adaptive: &[Value], ua: &str, max_height: Option<u64>) -> Option<StreamPart> {
    let videos: Vec<&Value> = adaptive
        .iter()
        .filter(|f| {
            f["url"].as_str().is_some()
                && f["mimeType"]
                    .as_str()
                    .is_some_and(|m| m.starts_with("video/"))
        })
        .collect();
    if videos.is_empty() {
        return None;
    }

    let capped: Vec<&Value> = match max_height {
        Some(limit) if limit > 0 => {
            let under: Vec<&Value> = videos
                .iter()
                .copied()
                .filter(|f| {
                    let h = f["height"].as_u64().unwrap_or(0);
                    h > 0 && h <= limit
                })
                .collect();
            if under.is_empty() {
                videos
            } else {
                under
            }
        }
        _ => videos,
    };

    capped
        .into_iter()
        .max_by_key(|f| {
            let h = f["height"].as_u64().unwrap_or(0);
            let fps = f["fps"].as_u64().unwrap_or(0);
            let br = format_bitrate(f);
            let codec = codec_rank(f["mimeType"].as_str().unwrap_or(""));
            (h, fps, codec, br)
        })
        .and_then(|f| parse_stream_part(f, ua))
}

fn pick_best_combined(combined: &[Value], ua: &str, max_height: Option<u64>) -> Option<StreamPart> {
    let all: Vec<&Value> = combined
        .iter()
        .filter(|f| f["url"].as_str().is_some())
        .collect();
    if all.is_empty() {
        return None;
    }
    let capped: Vec<&Value> = match max_height {
        Some(limit) if limit > 0 => {
            let under: Vec<&Value> = all
                .iter()
                .copied()
                .filter(|f| {
                    let h = f["height"].as_u64().unwrap_or(0);
                    h > 0 && h <= limit
                })
                .collect();
            if under.is_empty() {
                all
            } else {
                under
            }
        }
        _ => all,
    };

    capped
        .into_iter()
        .max_by_key(|f| {
            (
                f["height"].as_u64().unwrap_or(0),
                f["fps"].as_u64().unwrap_or(0),
                format_bitrate(f),
            )
        })
        .and_then(|f| parse_stream_part(f, ua))
}

fn pick_best_formats(
    resp: &Value,
    ua: &str,
    filter: StreamFormatFilter,
) -> Option<ResolvedMedia> {
    let adaptive = resp["streamingData"]["adaptiveFormats"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let combined = resp["streamingData"]["formats"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();

    if filter.audio_only {
        if let Some(audio) = pick_best_audio(adaptive, ua) {
            return Some(ResolvedMedia::Single { media: audio });
        }
        if let Some(single) = pick_best_combined(combined, ua, None) {
            return Some(ResolvedMedia::Single { media: single });
        }
        return None;
    }

    if filter.single_stream {
        if let Some(single) = pick_best_combined(combined, ua, filter.max_height) {
            return Some(ResolvedMedia::Single { media: single });
        }
    }

    let best_video = pick_best_video(adaptive, ua, filter.max_height);
    let best_audio = pick_best_audio(adaptive, ua);
    if let (Some(video), Some(audio)) = (best_video, best_audio) {
        return Some(ResolvedMedia::Split { video, audio });
    }

    if let Some(best_single) = pick_best_combined(combined, ua, filter.max_height) {
        return Some(ResolvedMedia::Single { media: best_single });
    }

    None
}

/// Resolve direct YouTube media URLs via InnerTube API with optional quality/audio constraints.
/// Returns `Ok(ResolvedMedia)` on success, or `Err` so the caller can fall back to yt-dlp.
pub fn resolve_youtube_media_with_filter(
    video_id: &str,
    force_refresh: bool,
    filter: StreamFormatFilter,
) -> Result<ResolvedMedia, String> {
    if !is_valid_video_id(video_id) {
        return Err("Invalid YouTube video ID".to_string());
    }

    let key = (video_id.to_string(), filter);
    if !force_refresh {
        if let Ok(guard) = cache().lock() {
            if let Some((media, at)) = guard.get(&key) {
                if at.elapsed() < URL_CACHE_TTL {
                    return Ok(media.clone());
                }
            }
        }
    }

    let agent = make_innertube_agent();
    let profiles = [&ANDROID_VR, &VISIONOS, &IOS_PRODUCER];
    let mut last_err = String::from("No InnerTube client succeeded");

    for profile in profiles {
        match fetch_player(&agent, video_id, profile) {
            Ok(resp) => {
                if let Some(media) = pick_best_formats(&resp, profile.ua, filter) {
                    if let Ok(mut guard) = cache().lock() {
                        guard.insert(key, (media.clone(), Instant::now()));
                    }
                    return Ok(media);
                }
                last_err = format!("InnerTube {} returned no direct stream URLs", profile.name);
            }
            Err(e) => {
                last_err = e;
            }
        }
    }

    Err(last_err)
}

/// Resolve direct highest-quality YouTube media URLs via InnerTube API.
pub fn resolve_youtube_media(video_id: &str, force_refresh: bool) -> Result<ResolvedMedia, String> {
    resolve_youtube_media_with_filter(video_id, force_refresh, StreamFormatFilter::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_resp() -> Value {
        json!({
            "streamingData": {
                "formats": [
                    {
                        "itag": 18,
                        "url": "https://rr1---sn-test.googlevideo.com/c360",
                        "mimeType": "video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"",
                        "height": 360,
                        "fps": 30,
                        "bitrate": 500000
                    },
                    {
                        "itag": 22,
                        "url": "https://rr1---sn-test.googlevideo.com/c720",
                        "mimeType": "video/mp4; codecs=\"avc1.64001F, mp4a.40.2\"",
                        "height": 720,
                        "fps": 30,
                        "bitrate": 1500000
                    }
                ],
                "adaptiveFormats": [
                    {
                        "itag": 137,
                        "url": "https://rr1---sn-test.googlevideo.com/v1080",
                        "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                        "height": 1080,
                        "fps": 30,
                        "bitrate": 3000000,
                        "contentLength": "100000"
                    },
                    {
                        "itag": 315,
                        "url": "https://rr1---sn-test.googlevideo.com/v2160",
                        "mimeType": "video/webm; codecs=\"vp9\"",
                        "height": 2160,
                        "fps": 60,
                        "bitrate": 18000000,
                        "contentLength": "500000"
                    },
                    {
                        "itag": 140,
                        "url": "https://rr1---sn-test.googlevideo.com/a140",
                        "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                        "bitrate": 128000,
                        "contentLength": "20000"
                    },
                    {
                        "itag": 251,
                        "url": "https://rr1---sn-test.googlevideo.com/a251",
                        "mimeType": "audio/webm; codecs=\"opus\"",
                        "bitrate": 160000,
                        "contentLength": "25000",
                        "audioTrack": { "audioIsDefault": true }
                    }
                ]
            }
        })
    }

    #[test]
    fn extract_video_id_handles_common_urls() {
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://youtu.be/dQw4w9WgXcQ?t=12"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/shorts/dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/live/dQw4w9WgXcQ?feature=share"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://example.com/watch?v=dQw4w9WgXcQ"),
            None
        );
    }

    #[test]
    fn pick_best_formats_prefers_highest_resolution_and_fps() {
        let media = pick_best_formats(&sample_resp(), "test-ua", StreamFormatFilter::default())
            .expect("media");
        match media {
            ResolvedMedia::Split { video, audio } => {
                assert_eq!(video.height, 2160);
                assert_eq!(video.fps, 60);
                assert_eq!(audio.url, "https://rr1---sn-test.googlevideo.com/a251");
            }
            ResolvedMedia::Single { .. } => panic!("expected split"),
        }
    }

    #[test]
    fn pick_best_formats_respects_max_height_audio_and_single() {
        let resp = sample_resp();
        let capped = pick_best_formats(
            &resp,
            "test-ua",
            StreamFormatFilter {
                max_height: Some(1080),
                ..Default::default()
            },
        )
        .expect("capped");
        match capped {
            ResolvedMedia::Split { video, .. } => assert_eq!(video.height, 1080),
            ResolvedMedia::Single { .. } => panic!("expected split"),
        }

        let audio = pick_best_formats(
            &resp,
            "test-ua",
            StreamFormatFilter {
                audio_only: true,
                ..Default::default()
            },
        )
        .expect("audio");
        match audio {
            ResolvedMedia::Single { media } => {
                assert_eq!(media.url, "https://rr1---sn-test.googlevideo.com/a251");
            }
            ResolvedMedia::Split { .. } => panic!("expected single audio"),
        }

        let single = pick_best_formats(
            &resp,
            "test-ua",
            StreamFormatFilter {
                single_stream: true,
                max_height: Some(720),
                ..Default::default()
            },
        )
        .expect("single");
        match single {
            ResolvedMedia::Single { media } => {
                assert_eq!(media.url, "https://rr1---sn-test.googlevideo.com/c720");
            }
            ResolvedMedia::Split { .. } => panic!("expected combined single stream"),
        }
    }
}
