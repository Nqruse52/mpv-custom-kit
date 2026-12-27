use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use ureq::Agent;

use crate::innertube::{self, ResolvedMedia, StreamFormatFilter, StreamPart};

const FIRST_BLOCK: u64 = 64 * 1024;
const BLOCK_SIZE: u64 = 256 * 1024;
const WORKERS: usize = 4;
const PREFETCH_BLOCKS: usize = 2;
const WINDOW_AHEAD: usize = 48;
const WINDOW_BEHIND: usize = 8;
const MAX_RETRIES: u32 = 4;
const MAX_REFRESHES: u32 = 2;
const MAX_CACHED_BUFFERS: usize = 6;
const WORKER_IDLE_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum PartKind {
    Video,
    Audio,
    Single,
}

impl PartKind {
    fn from_str(s: &str) -> Option<Self> {
        match s {
            "video" => Some(Self::Video),
            "audio" => Some(Self::Audio),
            "single" => Some(Self::Single),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Single => "single",
        }
    }
}

fn block_start(idx: usize) -> u64 {
    if idx == 0 {
        0
    } else {
        FIRST_BLOCK + (idx as u64 - 1) * BLOCK_SIZE
    }
}

fn block_of(pos: u64) -> usize {
    if pos < FIRST_BLOCK {
        0
    } else {
        1 + ((pos - FIRST_BLOCK) / BLOCK_SIZE) as usize
    }
}

fn block_count(total: u64) -> usize {
    if total == 0 {
        0
    } else {
        block_of(total - 1) + 1
    }
}

struct BufferState {
    total: u64,
    blocks: Vec<Option<Vec<u8>>>,
    in_flight: Vec<bool>,
    want: usize,
    limit: usize,
    readers: usize,
    workers_running: bool,
    cancelled: bool,
    error: Option<String>,
    url: String,
    user_agent: String,
    refreshes: u32,
    last_active: Instant,
}

struct StreamBuffer {
    video_id: String,
    kind: PartKind,
    filter: StreamFormatFilter,
    mime_type: String,
    inner: Mutex<BufferState>,
    cv: Condvar,
}

impl StreamBuffer {
    fn new(
        video_id: &str,
        kind: PartKind,
        filter: StreamFormatFilter,
        part: &StreamPart,
        total: u64,
        initial_limit: usize,
    ) -> Arc<Self> {
        let count = block_count(total);
        Arc::new(Self {
            video_id: video_id.to_string(),
            kind,
            filter,
            mime_type: if part.mime_type.is_empty() {
                "application/octet-stream".to_string()
            } else {
                part.mime_type
                    .split(';')
                    .next()
                    .unwrap_or("application/octet-stream")
                    .trim()
                    .to_string()
            },
            inner: Mutex::new(BufferState {
                total,
                blocks: vec![None; count],
                in_flight: vec![false; count],
                want: 0,
                limit: initial_limit.min(count),
                readers: 0,
                workers_running: false,
                cancelled: false,
                error: None,
                url: part.url.clone(),
                user_agent: part.user_agent.clone(),
                refreshes: 0,
                last_active: Instant::now(),
            }),
            cv: Condvar::new(),
        })
    }

    fn total_len(&self) -> u64 {
        self.inner.lock().map(|s| s.total).unwrap_or(0)
    }

    fn ensure_workers(self: &Arc<Self>, full_stream: bool) {
        let should_spawn = {
            let mut st = match self.inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if st.cancelled {
                return;
            }
            if full_stream {
                st.limit = st.blocks.len();
            }
            st.last_active = Instant::now();
            if st.workers_running {
                self.cv.notify_all();
                false
            } else {
                st.workers_running = true;
                true
            }
        };

        if !should_spawn {
            return;
        }

        for _ in 0..WORKERS {
            let buf = Arc::clone(self);
            thread::spawn(move || worker_loop(buf));
        }
    }

    fn read_block_at(self: &Arc<Self>, idx: usize) -> Result<Vec<u8>, String> {
        let mut st = self.inner.lock().map_err(|_| "lock poisoned".to_string())?;
        st.want = idx;
        st.limit = st.blocks.len();
        st.last_active = Instant::now();
        self.cv.notify_all();

        loop {
            if st.cancelled {
                return Err("stream cancelled".to_string());
            }
            if let Some(data) = st.blocks.get(idx).and_then(|b| b.as_ref()) {
                let data = data.clone();
                // Prune blocks far behind the current read head to bound memory on 4K/long videos.
                if idx > WINDOW_BEHIND {
                    let cutoff = idx - WINDOW_BEHIND;
                    for slot in st.blocks.iter_mut().take(cutoff) {
                        *slot = None;
                    }
                }
                return Ok(data);
            }
            if let Some(err) = st.error.as_ref() {
                return Err(err.clone());
            }
            if !st.workers_running {
                st.workers_running = true;
                for _ in 0..WORKERS {
                    let buf = Arc::clone(self);
                    thread::spawn(move || worker_loop(buf));
                }
            }
            let (guard, _) = self
                .cv
                .wait_timeout(st, Duration::from_secs(2))
                .map_err(|_| "condvar error".to_string())?;
            st = guard;
        }
    }

    fn cancel(&self) {
        if let Ok(mut st) = self.inner.lock() {
            st.cancelled = true;
            st.blocks.clear();
            self.cv.notify_all();
        }
    }
}

struct ReaderGuard {
    buf: Arc<StreamBuffer>,
}

impl ReaderGuard {
    fn acquire(buf: Arc<StreamBuffer>) -> Self {
        if let Ok(mut st) = buf.inner.lock() {
            st.readers += 1;
            st.last_active = Instant::now();
        }
        buf.ensure_workers(true);
        Self { buf }
    }
}

impl Drop for ReaderGuard {
    fn drop(&mut self) {
        if let Ok(mut st) = self.buf.inner.lock() {
            st.readers = st.readers.saturating_sub(1);
            st.last_active = Instant::now();
            self.buf.cv.notify_all();
        }
    }
}

fn worker_loop(buf: Arc<StreamBuffer>) {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(12))
        .build();

    loop {
        let task = {
            let mut st = match buf.inner.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            loop {
                if st.cancelled || st.error.is_some() {
                    st.workers_running = false;
                    return;
                }
                let total_blocks = st.blocks.len();
                let window_end = (st.want + WINDOW_AHEAD).min(st.limit).min(total_blocks);
                let mut claimed = None;
                for idx in st.want..window_end {
                    if st.blocks[idx].is_none() && !st.in_flight[idx] {
                        st.in_flight[idx] = true;
                        claimed = Some((
                            idx,
                            block_start(idx),
                            block_start(idx + 1).min(st.total) - 1,
                            st.url.clone(),
                            st.user_agent.clone(),
                            st.refreshes,
                        ));
                        break;
                    }
                }
                if let Some(t) = claimed {
                    break Some(t);
                }
                if st.readers == 0 && st.last_active.elapsed() > WORKER_IDLE_TIMEOUT {
                    st.workers_running = false;
                    return;
                }
                let (guard, _) = match buf.cv.wait_timeout(st, Duration::from_secs(2)) {
                    Ok(res) => res,
                    Err(_) => return,
                };
                st = guard;
            }
        };

        let Some((idx, start, end, mut url, mut ua, mut seen_refresh)) = task else {
            return;
        };

        let mut attempt = 0u32;
        let result = loop {
            match fetch_range(&agent, &url, &ua, start, end) {
                Ok(data) => break Ok(data),
                Err(FetchErr::Forbidden) => {
                    if let Some((new_url, new_ua, new_ref)) = refresh_buffer_url(&buf, seen_refresh)
                    {
                        url = new_url;
                        ua = new_ua;
                        seen_refresh = new_ref;
                        continue;
                    }
                    break Err("HTTP 403 Forbidden".to_string());
                }
                Err(FetchErr::Unresponsive(msg)) => {
                    if let Some(alt) = fallback_second_host(&buf, &url) {
                        url = alt;
                        continue;
                    }
                    if attempt < MAX_RETRIES {
                        attempt += 1;
                        thread::sleep(Duration::from_millis(300 * u64::from(attempt * attempt)));
                        continue;
                    }
                    break Err(msg);
                }
                Err(FetchErr::Other(msg)) => {
                    if attempt < MAX_RETRIES {
                        attempt += 1;
                        thread::sleep(Duration::from_millis(300 * u64::from(attempt * attempt)));
                        continue;
                    }
                    break Err(msg);
                }
            }
        };

        if let Ok(mut st) = buf.inner.lock() {
            if idx < st.in_flight.len() {
                st.in_flight[idx] = false;
            }
            match result {
                Ok(data) => {
                    if idx < st.blocks.len() {
                        st.blocks[idx] = Some(data);
                    }
                    st.last_active = Instant::now();
                }
                Err(e) => {
                    st.error = Some(e);
                }
            }
            buf.cv.notify_all();
        }
    }
}

enum FetchErr {
    Forbidden,
    Unresponsive(String),
    Other(String),
}

fn build_googlevideo_range_url(url: &str, start: u64, end: u64) -> String {
    let range_val = format!("{}-{}", start, end);
    if let Some((base, query)) = url.split_once('?') {
        let mut parts: Vec<String> = query
            .split('&')
            .filter(|p| !p.starts_with("range=") && !p.is_empty())
            .map(|p| p.to_string())
            .collect();
        parts.push(format!("range={}", range_val));
        format!("{}?{}", base, parts.join("&"))
    } else {
        format!("{}?range={}", url, range_val)
    }
}

fn is_googlevideo_url(url: &str) -> bool {
    url.split_once("://")
        .map(|(_, rest)| rest.split(['/', ':', '?']).next().unwrap_or(""))
        .is_some_and(|host| host.ends_with(".googlevideo.com"))
}

fn fetch_range(
    agent: &Agent,
    url: &str,
    ua: &str,
    start: u64,
    end: u64,
) -> Result<Vec<u8>, FetchErr> {
    let is_gv = is_googlevideo_url(url);
    let req = if is_gv {
        let ranged = build_googlevideo_range_url(url, start, end);
        agent.get(&ranged).set("User-Agent", ua)
    } else {
        agent
            .get(url)
            .set("User-Agent", ua)
            .set("Range", &format!("bytes={}-{}", start, end))
    };

    match req.call() {
        Ok(resp) => {
            let expected = (end - start + 1) as usize;
            let mut out = Vec::with_capacity(expected);
            resp.into_reader()
                .read_to_end(&mut out)
                .map_err(|e| FetchErr::Unresponsive(format!("read error: {}", e)))?;
            Ok(out)
        }
        Err(ureq::Error::Status(403, _)) => Err(FetchErr::Forbidden),
        Err(ureq::Error::Status(code, _)) => Err(FetchErr::Other(format!("HTTP {}", code))),
        Err(ureq::Error::Transport(t)) => Err(FetchErr::Unresponsive(format!("transport: {}", t))),
    }
}

fn host_of(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    rest.split(['/', ':', '?']).next()
}

/// Switch a stalled googlevideo.com URL to its secondary cluster (`mn[1]` + `fvip`).
pub(crate) fn second_host(url: &str) -> Option<String> {
    let host = host_of(url)?;
    if !host.ends_with(".googlevideo.com") {
        return None;
    }
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let param = |name: &str| -> Option<&str> {
        query
            .split('&')
            .find_map(|p| p.strip_prefix(name)?.strip_prefix('='))
            .or_else(|| {
                let mut parts = path.split('/');
                parts.find(|p| *p == name)?;
                parts.next()
            })
    };
    let mn = param("mn")?.replace("%2C", ",").replace("%2c", ",");
    let cluster = mn.split(',').nth(1)?;
    let server = param("fvip")?;
    let valid_cluster = !cluster.is_empty()
        && cluster.starts_with("sn-")
        && cluster
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
    let valid_server = !server.is_empty() && server.chars().all(|c| c.is_ascii_digit());
    if !valid_cluster || !valid_server {
        return None;
    }
    let next_host = format!("rr{}---{}.googlevideo.com", server, cluster);
    (next_host != host)
        .then(|| url.replacen(&format!("//{}", host), &format!("//{}", next_host), 1))
}

fn fallback_second_host(buf: &Arc<StreamBuffer>, tried_url: &str) -> Option<String> {
    let mut st = buf.inner.lock().ok()?;
    let tried_host = host_of(tried_url)?;
    if host_of(&st.url) != Some(tried_host) {
        return Some(st.url.clone());
    }
    let next = second_host(&st.url)?;
    st.url = next.clone();
    Some(next)
}

fn refresh_buffer_url(buf: &Arc<StreamBuffer>, seen: u32) -> Option<(String, String, u32)> {
    {
        let st = buf.inner.lock().ok()?;
        if st.refreshes != seen {
            return Some((st.url.clone(), st.user_agent.clone(), st.refreshes));
        }
        if st.refreshes >= MAX_REFRESHES {
            return None;
        }
    }

    let resolved = innertube::resolve_youtube_media_with_filter(&buf.video_id, true, buf.filter).ok()?;
    let part = match (&resolved, buf.kind) {
        (ResolvedMedia::Split { video, .. }, PartKind::Video) => video,
        (ResolvedMedia::Split { audio, .. }, PartKind::Audio) => audio,
        (ResolvedMedia::Single { media }, PartKind::Single) => media,
        _ => return None,
    };

    let mut st = buf.inner.lock().ok()?;
    if st.refreshes == seen {
        st.url = part.url.clone();
        st.user_agent = part.user_agent.clone();
        st.refreshes += 1;
    }
    Some((st.url.clone(), st.user_agent.clone(), st.refreshes))
}

struct ProxyRegistry {
    port: u16,
    buffers: Mutex<HashMap<(String, PartKind, StreamFormatFilter), (Arc<StreamBuffer>, Instant)>>,
}

static PROXY: OnceLock<Result<Arc<ProxyRegistry>, String>> = OnceLock::new();

fn get_or_start_proxy() -> Result<Arc<ProxyRegistry>, String> {
    PROXY
        .get_or_init(|| {
            let listener = TcpListener::bind("127.0.0.1:0")
                .map_err(|e| format!("Failed to bind stream proxy: {}", e))?;
            let port = listener
                .local_addr()
                .map_err(|e| format!("Failed to read proxy port: {}", e))?
                .port();
            let reg = Arc::new(ProxyRegistry {
                port,
                buffers: Mutex::new(HashMap::new()),
            });
            let reg_clone = Arc::clone(&reg);
            thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(sock) = stream else {
                        continue;
                    };
                    let reg = Arc::clone(&reg_clone);
                    thread::spawn(move || handle_client(sock, reg));
                }
            });
            Ok(reg)
        })
        .clone()
}

fn probe_total_size(part: &StreamPart) -> Result<u64, String> {
    if let Some(len) = part.content_length {
        return Ok(len);
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(8))
        .build();
    let resp = agent
        .head(&part.url)
        .set("User-Agent", &part.user_agent)
        .call()
        .map_err(|e| format!("HEAD size probe failed: {}", e))?;
    resp.header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or_else(|| "Missing Content-Length for stream".to_string())
}

fn register_part(
    reg: &ProxyRegistry,
    video_id: &str,
    kind: PartKind,
    filter: StreamFormatFilter,
    part: &StreamPart,
    initial_limit: usize,
) -> Result<Arc<StreamBuffer>, String> {
    let key = (video_id.to_string(), kind, filter);
    {
        let mut map = reg
            .buffers
            .lock()
            .map_err(|_| "lock poisoned".to_string())?;
        if let Some((buf, touched)) = map.get_mut(&key) {
            *touched = Instant::now();
            return Ok(Arc::clone(buf));
        }

        if map.len() >= MAX_CACHED_BUFFERS {
            let mut entries: Vec<((String, PartKind, StreamFormatFilter), Instant)> =
                map.iter().map(|(k, (_, t))| (k.clone(), *t)).collect();
            entries.sort_by_key(|(_, t)| *t);
            for (old_k, _) in entries.into_iter().take(map.len() - MAX_CACHED_BUFFERS + 1) {
                if let Some((old_buf, _)) = map.remove(&old_k) {
                    old_buf.cancel();
                }
            }
        }
    }

    let total = probe_total_size(part)?;
    let buf = StreamBuffer::new(video_id, kind, filter, part, total, initial_limit);
    let mut map = reg
        .buffers
        .lock()
        .map_err(|_| "lock poisoned".to_string())?;
    if let Some((existing, touched)) = map.get_mut(&key) {
        *touched = Instant::now();
        return Ok(Arc::clone(existing));
    }
    map.insert(key, (Arc::clone(&buf), Instant::now()));
    Ok(buf)
}

fn register_resolved_media(
    reg: &ProxyRegistry,
    video_id: &str,
    filter: StreamFormatFilter,
    media: &ResolvedMedia,
    initial_limit: usize,
) -> Result<Vec<Arc<StreamBuffer>>, String> {
    match media {
        ResolvedMedia::Split { video, audio } => {
            let v = register_part(reg, video_id, PartKind::Video, filter, video, initial_limit)?;
            let a = register_part(reg, video_id, PartKind::Audio, filter, audio, initial_limit)?;
            Ok(vec![v, a])
        }
        ResolvedMedia::Single { media } => {
            let s = register_part(reg, video_id, PartKind::Single, filter, media, initial_limit)?;
            Ok(vec![s])
        }
    }
}

fn format_filter_query(filter: StreamFormatFilter) -> String {
    if filter == StreamFormatFilter::default() {
        String::new()
    } else {
        format!(
            "?h={}&a={}&s={}",
            filter.max_height.unwrap_or(0),
            u8::from(filter.audio_only),
            u8::from(filter.single_stream)
        )
    }
}

fn parse_filter_query(query: Option<&str>) -> StreamFormatFilter {
    let mut filter = StreamFormatFilter::default();
    let Some(q) = query else {
        return filter;
    };
    for pair in q.split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        match k {
            "h" => {
                if let Ok(h) = v.parse::<u64>() {
                    if h > 0 {
                        filter.max_height = Some(h);
                    }
                }
            }
            "a" => filter.audio_only = v == "1" || v.eq_ignore_ascii_case("true"),
            "s" => filter.single_stream = v == "1" || v.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    filter
}

fn build_youtube_edl_body(
    port: u16,
    video_id: &str,
    filter: StreamFormatFilter,
    media: &ResolvedMedia,
) -> String {
    let q = format_filter_query(filter);
    match media {
        ResolvedMedia::Split { .. } => format!(
            "# mpv EDL v0\n!no_clip;http://127.0.0.1:{}/yt/{}/{}{}\n!new_stream\n!no_clip;http://127.0.0.1:{}/yt/{}/{}{}\n",
            port,
            video_id,
            PartKind::Video.as_str(),
            q,
            port,
            video_id,
            PartKind::Audio.as_str(),
            q
        ),
        ResolvedMedia::Single { .. } => format!(
            "# mpv EDL v0\n!no_clip;http://127.0.0.1:{}/yt/{}/{}{}\n",
            port,
            video_id,
            PartKind::Single.as_str(),
            q
        ),
    }
}

/// Return a lazy local proxy EDL URL without resolving InnerTube or prefetching any stream bytes.
/// InnerTube resolution is deferred until `mpv` actually requests `/yt/<video_id>/play.edl`.
pub fn lazy_proxy_url_for_youtube(video_id: &str) -> Result<String, String> {
    let reg = get_or_start_proxy()?;
    Ok(format!(
        "http://127.0.0.1:{}/yt/{}/play.edl",
        reg.port, video_id
    ))
}

/// Resolve a YouTube video ID via InnerTube with optional format constraints and return a local proxy URL.
pub fn proxy_url_for_youtube_with_filter(
    video_id: &str,
    filter: StreamFormatFilter,
) -> Result<String, String> {
    let media = innertube::resolve_youtube_media_with_filter(video_id, false, filter)?;
    let reg = get_or_start_proxy()?;
    let _ = register_resolved_media(&reg, video_id, filter, &media, 0)?;

    let port = reg.port;
    let q = format_filter_query(filter);
    match media {
        ResolvedMedia::Split { .. } => Ok(format!(
            "edl://!no_clip;http://127.0.0.1:{}/yt/{}/{}{};!new_stream;!no_clip;http://127.0.0.1:{}/yt/{}/{}{}",
            port,
            video_id,
            PartKind::Video.as_str(),
            q,
            port,
            video_id,
            PartKind::Audio.as_str(),
            q
        )),
        ResolvedMedia::Single { .. } => Ok(format!(
            "http://127.0.0.1:{}/yt/{}/{}{}",
            port,
            video_id,
            PartKind::Single.as_str(),
            q
        )),
    }
}

/// Resolve a YouTube video ID via InnerTube and return a local proxy URL (or `edl://` for split AV).
/// Workers start lazily when `mpv` actually requests the stream via `GET`.
#[allow(dead_code)]
pub fn proxy_url_for_youtube(video_id: &str) -> Result<String, String> {
    proxy_url_for_youtube_with_filter(video_id, StreamFormatFilter::default())
}

fn prefetch_inflight() -> &'static Mutex<HashSet<String>> {
    static SET: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SET.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Asynchronously resolve InnerTube URLs and prefetch the first 2 blocks (320 KiB) per track.
pub fn prefetch_youtube(video_id: &str) {
    let vid = video_id.trim().to_string();
    if vid.is_empty() {
        return;
    }
    {
        let Ok(mut set) = prefetch_inflight().lock() else {
            return;
        };
        if !set.insert(vid.clone()) {
            return;
        }
    }

    thread::spawn(move || {
        let filter = StreamFormatFilter::default();
        if let Ok(media) = innertube::resolve_youtube_media_with_filter(&vid, false, filter) {
            if let Ok(reg) = get_or_start_proxy() {
                if let Ok(bufs) = register_resolved_media(&reg, &vid, filter, &media, PREFETCH_BLOCKS)
                {
                    for buf in bufs {
                        buf.ensure_workers(false);
                    }
                }
            }
        }
        if let Ok(mut set) = prefetch_inflight().lock() {
            set.remove(&vid);
        }
    });
}

fn parse_range_header(val: &str, total: u64) -> Option<(u64, u64)> {
    let spec = val.trim().strip_prefix("bytes=")?;
    let (start_s, end_s) = spec.split_once('-')?;
    if total == 0 {
        return None;
    }
    if start_s.is_empty() {
        let suffix: u64 = end_s.trim().parse().ok()?;
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start: u64 = start_s.trim().parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end_s.trim().is_empty() {
        total - 1
    } else {
        end_s.trim().parse::<u64>().ok()?.min(total - 1)
    };
    (start <= end).then_some((start, end))
}

fn handle_client(mut sock: TcpStream, reg: Arc<ProxyRegistry>) {
    let _ = sock.set_nodelay(true);
    let _ = sock.set_read_timeout(Some(Duration::from_secs(10)));

    let mut reader = match sock.try_clone() {
        Ok(s) => BufReader::new(s),
        Err(_) => return,
    };

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut range_hdr = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.trim().eq_ignore_ascii_case("Range") {
                range_hdr = Some(v.trim().to_string());
            }
        }
    }

    if method != "GET" && method != "HEAD" {
        let _ = sock.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nConnection: close\r\n\r\n");
        return;
    }

    let (path_clean, query_opt) = match path.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path, None),
    };
    let filter = parse_filter_query(query_opt);
    let segs: Vec<&str> = path_clean.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() != 3 || segs[0] != "yt" {
        let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n");
        return;
    }
    let video_id = segs[1];
    if segs[2] == "play.edl" {
        let Ok(media) = innertube::resolve_youtube_media_with_filter(video_id, false, filter)
        else {
            let _ = sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n");
            return;
        };
        if register_resolved_media(&reg, video_id, filter, &media, 0).is_err() {
            let _ = sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n");
            return;
        }
        let body = build_youtube_edl_body(reg.port, video_id, filter, &media);
        let headers = format!(
            "HTTP/1.1 200 OK\r\n\
             Content-Type: text/plain; charset=utf-8\r\n\
             Content-Length: {}\r\n\
             Connection: close\r\n\r\n",
            body.len()
        );
        if sock.write_all(headers.as_bytes()).is_ok() && method != "HEAD" {
            let _ = sock.write_all(body.as_bytes());
        }
        return;
    }
    let Some(kind) = PartKind::from_str(segs[2]) else {
        let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n");
        return;
    };

    let buf = {
        let mut map = match reg.buffers.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if let Some((b, touched)) = map.get_mut(&(video_id.to_string(), kind, filter)) {
            *touched = Instant::now();
            Some(Arc::clone(b))
        } else {
            None
        }
    };

    let buf = match buf {
        Some(b) => b,
        None => {
            let Ok(media) = innertube::resolve_youtube_media_with_filter(video_id, false, filter)
            else {
                let _ = sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n");
                return;
            };
            if register_resolved_media(&reg, video_id, filter, &media, usize::MAX).is_err() {
                let _ = sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n");
                return;
            }
            let Ok(map) = reg.buffers.lock() else {
                return;
            };
            let Some((b, _)) = map.get(&(video_id.to_string(), kind, filter)) else {
                let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n");
                return;
            };
            Arc::clone(b)
        }
    };

    let total = buf.total_len();
    if total == 0 {
        let _ = sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\n\r\n");
        return;
    }

    let (status_line, start, end, extra_range_hdr) = if let Some(rh) = range_hdr.as_deref() {
        match parse_range_header(rh, total) {
            Some((s, e)) => (
                "HTTP/1.1 206 Partial Content",
                s,
                e,
                format!("Content-Range: bytes {}-{}/{}\r\n", s, e, total),
            ),
            None => {
                let msg = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nConnection: close\r\n\r\n",
                    total
                );
                let _ = sock.write_all(msg.as_bytes());
                return;
            }
        }
    } else {
        ("HTTP/1.1 200 OK", 0, total - 1, String::new())
    };

    let content_len = end - start + 1;
    let headers = format!(
        "{status_line}\r\n\
         Content-Type: {}\r\n\
         Accept-Ranges: bytes\r\n\
         Content-Length: {content_len}\r\n\
         {extra_range_hdr}\
         Connection: close\r\n\r\n",
        buf.mime_type
    );
    if sock.write_all(headers.as_bytes()).is_err() {
        return;
    }
    if method == "HEAD" {
        return;
    }

    let _reader_guard = ReaderGuard::acquire(Arc::clone(&buf));
    let mut pos = start;
    while pos <= end {
        let idx = block_of(pos);
        let blk_start = block_start(idx);
        let Ok(data) = buf.read_block_at(idx) else {
            return;
        };
        let off = (pos - blk_start) as usize;
        if off >= data.len() {
            return;
        }
        let avail = data.len() - off;
        let take = avail.min((end - pos + 1) as usize);
        if sock.write_all(&data[off..off + take]).is_err() {
            return;
        }
        pos += take as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_host_switches_cluster() {
        let u = "https://rr1---sn-ogueln7k.googlevideo.com/videoplayback?mn=sn-ogueln7k%2Csn-ogul7n7z&fvip=3&itag=251";
        assert_eq!(
            second_host(u),
            Some("https://rr3---sn-ogul7n7z.googlevideo.com/videoplayback?mn=sn-ogueln7k%2Csn-ogul7n7z&fvip=3&itag=251".to_string())
        );
    }

    #[test]
    fn parse_range_header_handles_open_and_closed_ranges() {
        assert_eq!(parse_range_header("bytes=0-", 1000), Some((0, 999)));
        assert_eq!(parse_range_header("bytes=100-199", 1000), Some((100, 199)));
        assert_eq!(parse_range_header("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range_header("bytes=1000-", 1000), None);
    }

    #[test]
    fn build_youtube_edl_body_formats_split_and_single() {
        let part = StreamPart {
            url: "https://example.com/stream".to_string(),
            content_length: None,
            user_agent: String::new(),
            mime_type: "video/mp4".to_string(),
            height: 1080,
            fps: 30,
        };
        let split = ResolvedMedia::Split {
            video: part.clone(),
            audio: part.clone(),
        };
        assert_eq!(
            build_youtube_edl_body(12345, "dQw4w9WgXcQ", StreamFormatFilter::default(), &split),
            "# mpv EDL v0\n!no_clip;http://127.0.0.1:12345/yt/dQw4w9WgXcQ/video\n!new_stream\n!no_clip;http://127.0.0.1:12345/yt/dQw4w9WgXcQ/audio\n"
        );
        let single = ResolvedMedia::Single { media: part };
        assert_eq!(
            build_youtube_edl_body(12345, "dQw4w9WgXcQ", StreamFormatFilter::default(), &single),
            "# mpv EDL v0\n!no_clip;http://127.0.0.1:12345/yt/dQw4w9WgXcQ/single\n"
        );
    }
}
