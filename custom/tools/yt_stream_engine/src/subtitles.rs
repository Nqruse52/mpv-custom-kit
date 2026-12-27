use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const MAX_MANUAL_SUBS: usize = 8;
const HEAD_TRANSLATE_CUES: usize = 25;

static ACTIVE_JOB_ID: AtomicU64 = AtomicU64::new(0);
static FILE_SEQ: AtomicU64 = AtomicU64::new(1);

struct MetaState {
    job_id: u64,
    events: VecDeque<String>,
    finished: bool,
}

fn meta_state() -> &'static Mutex<MetaState> {
    static STATE: OnceLock<Mutex<MetaState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(MetaState {
            job_id: 0,
            events: VecDeque::new(),
            finished: true,
        })
    })
}

fn temp_files() -> &'static Mutex<Vec<(u64, PathBuf)>> {
    static FILES: OnceLock<Mutex<Vec<(u64, PathBuf)>>> = OnceLock::new();
    FILES.get_or_init(|| Mutex::new(Vec::new()))
}

fn push_event(job_id: u64, event: Value) {
    if ACTIVE_JOB_ID.load(Ordering::SeqCst) != job_id {
        return;
    }
    if let Ok(mut guard) = meta_state().lock() {
        if guard.job_id == job_id {
            guard.events.push_back(event.to_string());
        }
    }
}

fn mark_finished(job_id: u64) {
    if let Ok(mut guard) = meta_state().lock() {
        if guard.job_id == job_id {
            guard.finished = true;
        }
    }
}

fn register_temp_file(job_id: u64, path: PathBuf) {
    if let Ok(mut guard) = temp_files().lock() {
        guard.push((job_id, path));
    }
}

fn cleanup_temp_files_older_than(min_keep_job_id: u64) {
    if let Ok(mut guard) = temp_files().lock() {
        guard.retain(|(jid, path)| {
            if *jid < min_keep_job_id {
                let _ = std::fs::remove_file(path);
                false
            } else {
                true
            }
        });
    }
}

pub fn cleanup_all_temp_files() {
    cleanup_temp_files_older_than(u64::MAX);
}

pub fn cancel_meta_job(job_id: u64) {
    let cur = ACTIVE_JOB_ID.load(Ordering::SeqCst);
    if job_id == 0 || cur == job_id {
        ACTIVE_JOB_ID.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = meta_state().lock() {
            guard.events.clear();
            guard.finished = true;
        }
    }
}

pub fn poll_meta_event(job_id: u64) -> Result<Option<String>, ()> {
    if job_id == 0 {
        return Err(());
    }
    let Ok(mut guard) = meta_state().lock() else {
        return Err(());
    };
    if guard.job_id != job_id {
        return Err(());
    }
    if let Some(ev) = guard.events.pop_front() {
        return Ok(Some(ev));
    }
    if guard.finished {
        Err(())
    } else {
        Ok(None)
    }
}

pub fn start_meta_job_opts(url: String, ytdlp_bin: String, fetch_sub: bool) -> u64 {
    let job_id = ACTIVE_JOB_ID.fetch_add(1, Ordering::SeqCst) + 1;
    cleanup_temp_files_older_than(job_id);
    if let Ok(mut guard) = meta_state().lock() {
        guard.job_id = job_id;
        guard.events.clear();
        guard.finished = false;
    }

    thread::spawn(move || {
        run_meta_worker(job_id, &url, &ytdlp_bin, fetch_sub);
        mark_finished(job_id);
    });

    job_id
}

pub fn start_meta_job(url: String, ytdlp_bin: String) -> u64 {
    start_meta_job_opts(url, ytdlp_bin, true)
}

#[derive(Debug, Clone)]
struct VttCue {
    start_ms: u64,
    end_ms: u64,
    text: String,
}

fn decode_basic_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn strip_vtt_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_basic_html_entities(&out)
}

fn parse_vtt_timestamp_ms(raw: &str) -> Option<u64> {
    let s = raw.trim().replace(',', ".");
    let comps: Vec<&str> = s.split(':').collect();
    let (h, m, sec_part) = match comps.len() {
        3 => (
            comps[0].parse::<u64>().ok()?,
            comps[1].parse::<u64>().ok()?,
            comps[2],
        ),
        2 => (0, comps[0].parse::<u64>().ok()?, comps[1]),
        _ => return None,
    };
    let mut sec_split = sec_part.splitn(2, '.');
    let sec = sec_split.next()?.parse::<u64>().ok()?;
    let ms = match sec_split.next() {
        Some(frac) => {
            let digits: String = frac.chars().take(3).collect();
            let padded = format!("{:0<3}", digits);
            padded.parse::<u64>().ok()?
        }
        None => 0,
    };
    Some(((h * 3600 + m * 60 + sec) * 1000) + ms)
}

fn format_vtt_timestamp_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let rem_ms = ms % 1000;
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    format!("{:02}:{:02}:{:02}.{:03}", h, m, s, rem_ms)
}

fn parse_normalized_vtt_cues(raw: &str) -> Vec<VttCue> {
    let normalized = raw.replace("\r\n", "\n");
    let mut cues: Vec<VttCue> = Vec::new();
    let mut last_line: Option<String> = None;

    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        let Some(arrow_idx) = lines.iter().position(|l| l.contains("-->")) else {
            continue;
        };
        let Some((left, right)) = lines[arrow_idx].split_once("-->") else {
            continue;
        };
        let Some(start_ms) = parse_vtt_timestamp_ms(left) else {
            continue;
        };
        let end_token = right.trim().split_whitespace().next().unwrap_or("");
        let Some(end_ms) = parse_vtt_timestamp_ms(end_token) else {
            continue;
        };
        if end_ms <= start_ms {
            continue;
        }

        let mut body: Vec<String> = lines[arrow_idx + 1..]
            .iter()
            .map(|l| strip_vtt_tags(l).trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();

        if body.is_empty() {
            last_line = None;
            continue;
        }

        if (end_ms - start_ms) <= 50
            && body.len() == 1
            && last_line.as_deref() == Some(body[0].as_str())
        {
            continue;
        }

        if body.len() >= 2 && last_line.as_deref() == Some(body[0].as_str()) {
            body.remove(0);
        }

        if let Some(last) = body.last() {
            last_line = Some(last.clone());
        }

        cues.push(VttCue {
            start_ms,
            end_ms,
            text: body.join("\n"),
        });
    }

    for i in 0..cues.len().saturating_sub(1) {
        if cues[i].end_ms > cues[i + 1].start_ms {
            cues[i].end_ms = cues[i + 1].start_ms;
        }
    }
    cues.retain(|c| c.end_ms > c.start_ms && !c.text.is_empty());
    cues
}

fn render_vtt_cues(cues: &[VttCue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for cue in cues {
        out.push_str(&format!(
            "{} --> {}\n{}\n\n",
            format_vtt_timestamp_ms(cue.start_ms),
            format_vtt_timestamp_ms(cue.end_ms),
            cue.text
        ));
    }
    out
}

fn normalize_youtube_vtt(raw: &str) -> String {
    let cues = parse_normalized_vtt_cues(raw);
    if cues.is_empty() {
        return raw.to_string();
    }
    render_vtt_cues(&cues)
}

fn google_translate_chunk(agent: &ureq::Agent, text: &str) -> Result<String, String> {
    let resp = agent
        .get("https://translate.googleapis.com/translate_a/single")
        .query("client", "gtx")
        .query("sl", "auto")
        .query("tl", "ja")
        .query("dt", "t")
        .query("q", text)
        .set("User-Agent", "Mozilla/5.0")
        .call()
        .map_err(|e| format!("Translate error: {}", e))?;

    let body = resp
        .into_string()
        .map_err(|e| format!("Translate read error: {}", e))?;
    let val: Value =
        serde_json::from_str(&body).map_err(|e| format!("Translate JSON error: {}", e))?;
    let mut out = String::new();
    if let Some(segs) = val[0].as_array() {
        for seg in segs {
            if let Some(s) = seg[0].as_str() {
                out.push_str(s);
            }
        }
    }
    if out.trim().is_empty() {
        return Err("Empty translation".to_string());
    }
    Ok(out)
}

fn translate_chunk_recursive(agent: &ureq::Agent, lines: &[String], out: &mut [String]) {
    let mut pending: VecDeque<(usize, usize)> = VecDeque::new();
    pending.push_back((0, lines.len()));

    while let Some((start, end)) = pending.pop_front() {
        let count = end - start;
        if count == 0 {
            continue;
        }
        let joined = lines[start..end].join("\n");
        match google_translate_chunk(agent, &joined) {
            Ok(translated) => {
                let out_lines: Vec<String> = translated
                    .replace("\r\n", "\n")
                    .split('\n')
                    .map(|s| s.trim().to_string())
                    .collect();
                if out_lines.len() == count {
                    for (offset, line) in out_lines.into_iter().enumerate() {
                        if !line.is_empty() {
                            out[start + offset] = line;
                        }
                    }
                } else if count > 1 {
                    let mid = start + count / 2;
                    pending.push_front((mid, end));
                    pending.push_front((start, mid));
                } else {
                    let merged = out_lines.join(" ").trim().to_string();
                    if !merged.is_empty() {
                        out[start] = merged;
                    }
                }
            }
            Err(_) if count > 1 => {
                let mid = start + count / 2;
                pending.push_front((mid, end));
                pending.push_front((start, mid));
            }
            Err(_) => {}
        }
    }
}

fn translate_vtt_cues_to_ja(cues: &mut [VttCue], job_id: u64) {
    if cues.is_empty() {
        return;
    }

    let mut chunks: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < cues.len() {
        let start = i;
        let mut chars = 0usize;
        while i < cues.len() && (i - start) < 25 {
            let len = cues[i].text.len() + 1;
            if i > start && chars + len > 1600 {
                break;
            }
            chars += len;
            i += 1;
        }
        chunks.push((start, i));
    }

    let source_lines: Vec<String> = cues
        .iter()
        .map(|c| c.text.replace('\n', " ").trim().to_string())
        .collect();
    let mut translated_lines: Vec<String> = vec![String::new(); cues.len()];

    let worker_count = chunks.len().min(6).max(1);
    let next_idx = AtomicUsize::new(0);
    let results: Vec<Mutex<Vec<(usize, Vec<String>)>>> = (0..worker_count)
        .map(|_| Mutex::new(Vec::new()))
        .collect();

    thread::scope(|s| {
        for slot in &results {
            let next_ref = &next_idx;
            let chunks_ref = &chunks;
            let lines_ref = &source_lines;
            s.spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(12))
                    .build();
                loop {
                    if ACTIVE_JOB_ID.load(Ordering::SeqCst) != job_id {
                        break;
                    }
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= chunks_ref.len() {
                        break;
                    }
                    let (start, end) = chunks_ref[idx];
                    let mut buf = vec![String::new(); end - start];
                    translate_chunk_recursive(&agent, &lines_ref[start..end], &mut buf);
                    if let Ok(mut guard) = slot.lock() {
                        guard.push((start, buf));
                    }
                }
            });
        }
    });

    for slot in results {
        if let Ok(items) = slot.into_inner() {
            for (start, buf) in items {
                for (offset, text) in buf.into_iter().enumerate() {
                    if !text.is_empty() {
                        translated_lines[start + offset] = text;
                    }
                }
            }
        }
    }

    for (idx, line) in translated_lines.into_iter().enumerate() {
        if !line.is_empty() {
            cues[idx].text = line;
        }
    }
}

#[derive(Debug, Clone)]
struct SubTrackSpec {
    url: String,
    title: String,
    lang: String,
    is_auto: bool,
}

#[derive(Debug, Clone)]
struct TrackPlan {
    tracks: Vec<SubTrackSpec>,
    has_native_ja: bool,
    translation_source_url: Option<String>,
    tlang_ja_candidates: Vec<String>,
}

fn lang_priority(code: &str) -> u8 {
    if code == "ja" || code == "ja-JP" {
        return 1;
    }
    if code.starts_with("ja-") || code.starts_with("ja_") {
        return 2;
    }
    if code == "en" || code == "en-US" || code == "en-GB" {
        return 3;
    }
    if code.starts_with("en-") || code.starts_with("en_") {
        return 4;
    }
    10
}

fn pick_sub_url(entries: &Value, allow_tlang: bool) -> Option<(String, Option<String>)> {
    let arr = entries.as_array()?;
    let mut best_vtt_direct: Option<(String, Option<String>)> = None;
    let mut best_vtt_tlang: Option<(String, Option<String>)> = None;
    let mut best_srt: Option<(String, Option<String>)> = None;

    for e in arr {
        let Some(url) = e["url"].as_str().map(str::trim) else {
            continue;
        };
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            continue;
        }
        let proto = e["protocol"].as_str().unwrap_or("");
        if proto == "m3u8_native" || proto == "m3u8" {
            continue;
        }
        let is_tlang = url.contains("tlang=");
        if is_tlang && !allow_tlang {
            continue;
        }
        let ext = e["ext"].as_str().unwrap_or("");
        let name = e["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        if ext == "vtt" {
            if url.contains("timedtext") && !is_tlang {
                return Some((url.to_string(), name));
            }
            if !is_tlang && best_vtt_direct.is_none() {
                best_vtt_direct = Some((url.to_string(), name));
            } else if is_tlang && best_vtt_tlang.is_none() {
                best_vtt_tlang = Some((url.to_string(), name));
            }
        } else if ext == "srt" && best_srt.is_none() {
            best_srt = Some((url.to_string(), name));
        }
    }

    best_vtt_direct.or(best_vtt_tlang).or(best_srt)
}

fn find_tlang_ja_url(entries: &Value) -> Option<String> {
    let arr = entries.as_array()?;
    for e in arr {
        let Some(url) = e["url"].as_str().map(str::trim) else {
            continue;
        };
        let proto = e["protocol"].as_str().unwrap_or("");
        if proto == "m3u8_native" || proto == "m3u8" {
            continue;
        }
        if e["ext"].as_str() == Some("vtt") && url.contains("tlang=ja") {
            return Some(url.to_string());
        }
    }
    None
}

fn build_track_plan(video_lang: &str, manual_subs: &Value, auto_subs: &Value) -> TrackPlan {
    let mut tracks: Vec<SubTrackSpec> = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut has_native_ja = false;

    let mut push_track = |url: String, title: String, lang: String, is_auto: bool| {
        if url.is_empty() || !seen_urls.insert(url.clone()) {
            return;
        }
        tracks.push(SubTrackSpec {
            url,
            title,
            lang,
            is_auto,
        });
    };

    // 1. Manual subtitles (prioritize ja, then en, then alphabetical)
    if let Some(obj) = manual_subs.as_object() {
        let mut keys: Vec<&String> = obj
            .keys()
            .filter(|k| k.as_str() != "live_chat" && obj[*k].is_array())
            .collect();
        keys.sort_by(|a, b| {
            lang_priority(a)
                .cmp(&lang_priority(b))
                .then_with(|| a.cmp(b))
        });

        let mut added = 0usize;
        for code in keys {
            if added >= MAX_MANUAL_SUBS {
                break;
            }
            if let Some((url, name)) = pick_sub_url(&obj[code], false) {
                if code == "ja" || code.starts_with("ja-") || code.starts_with("ja_") {
                    has_native_ja = true;
                }
                let label = name.unwrap_or_else(|| code.clone());
                push_track(url, label, code.clone(), false);
                added += 1;
            }
        }
    }

    // 2. Automatic captions (preserve original ja / en / video-language tracks without tlang=)
    let mut auto_targets: Vec<(Vec<String>, String, String)> = vec![
        (
            vec!["ja-orig".into(), "ja".into()],
            "ja".into(),
            "日本語 (自動生成)".into(),
        ),
        (
            vec!["en-orig".into(), "en".into()],
            "en".into(),
            "英語 (自動生成)".into(),
        ),
    ];
    let vl_base = video_lang.split(['-', '_']).next().unwrap_or("");
    if !vl_base.is_empty() && vl_base != "ja" && vl_base != "en" {
        auto_targets.push((
            vec![
                format!("{}-orig", video_lang),
                format!("{}-orig", vl_base),
                video_lang.to_string(),
                vl_base.to_string(),
            ],
            vl_base.to_string(),
            format!("{} (自動生成)", vl_base),
        ));
    }

    if let Some(obj) = auto_subs.as_object() {
        for (keys, lang, label) in auto_targets {
            for key in keys {
                if let Some(entries) = obj.get(&key) {
                    if let Some((url, _)) = pick_sub_url(entries, false) {
                        if lang == "ja" {
                            has_native_ja = true;
                        }
                        push_track(url, label.clone(), lang.clone(), true);
                        break;
                    }
                }
            }
        }
    }

    // 3. For non-Japanese videos without native Japanese captions, prepare a separate Japanese translation track
    let mut translation_source_url: Option<String> = None;
    let mut tlang_ja_candidates: Vec<String> = Vec::new();
    if !has_native_ja {
        let mut src_candidates: Vec<String> = Vec::new();
        if !video_lang.is_empty() && !video_lang.starts_with("ja") {
            src_candidates.push(video_lang.to_string());
        }
        for code in ["en", "en-US", "en-GB", "en-orig"] {
            if !src_candidates.iter().any(|c| c == code) {
                src_candidates.push(code.to_string());
            }
        }

        'find_src: for section in [manual_subs, auto_subs] {
            let Some(obj) = section.as_object() else {
                continue;
            };
            for code in &src_candidates {
                if let Some(entries) = obj.get(code) {
                    if let Some((u, _)) = pick_sub_url(entries, false) {
                        translation_source_url = Some(u);
                        break 'find_src;
                    }
                }
            }
            for (k, entries) in obj {
                if k.ends_with("-orig") {
                    if let Some((u, _)) = pick_sub_url(entries, false) {
                        translation_source_url = Some(u);
                        break 'find_src;
                    }
                }
            }
            for (k, entries) in obj {
                if k != "live_chat" && !k.starts_with("ja") {
                    if let Some((u, _)) = pick_sub_url(entries, false) {
                        translation_source_url = Some(u);
                        break 'find_src;
                    }
                }
            }
        }

        for section in [manual_subs, auto_subs] {
            if let Some(obj) = section.as_object() {
                if let Some(entries) = obj.get("ja") {
                    if let Some(u) = find_tlang_ja_url(entries) {
                        tlang_ja_candidates.push(u);
                    }
                }
            }
        }
        if let Some(ref src) = translation_source_url {
            if !src.contains("tlang=") {
                let sep = if src.contains('?') { '&' } else { '?' };
                let synthesized = format!("{}{}tlang=ja", src, sep);
                if !tlang_ja_candidates.iter().any(|u| u == &synthesized) {
                    tlang_ja_candidates.push(synthesized);
                }
            }
        }
    }

    TrackPlan {
        tracks,
        has_native_ja,
        translation_source_url,
        tlang_ja_candidates,
    }
}

fn fetch_text_cached(
    agent: &ureq::Agent,
    url: &str,
    cache: &mut HashMap<String, String>,
) -> Result<String, String> {
    if let Some(cached) = cache.get(url) {
        return Ok(cached.clone());
    }
    let resp = agent
        .get(url)
        .set("User-Agent", "Mozilla/5.0")
        .call()
        .map_err(|e| format!("HTTP error: {}", e))?;
    let body = resp
        .into_string()
        .map_err(|e| format!("Body read error: {}", e))?;
    cache.insert(url.to_string(), body.clone());
    Ok(body)
}

fn write_temp_vtt(job_id: u64, content: &str) -> Result<PathBuf, String> {
    let seq = FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "ytfast_sub_{}_{}_{}.vtt",
        std::process::id(),
        job_id,
        seq
    ));
    std::fs::write(&path, content.as_bytes()).map_err(|e| format!("File write error: {}", e))?;
    register_temp_file(job_id, path.clone());
    Ok(path)
}

fn should_normalize_vtt(raw: &str, is_auto: bool) -> bool {
    is_auto || raw.contains("<c>") || raw.contains("<00:")
}

fn prepare_and_emit_track(
    agent: &ureq::Agent,
    job_id: u64,
    spec: &SubTrackSpec,
    select: bool,
    cache: &mut HashMap<String, String>,
) -> bool {
    if ACTIVE_JOB_ID.load(Ordering::SeqCst) != job_id {
        return false;
    }
    let Ok(raw) = fetch_text_cached(agent, &spec.url, cache) else {
        push_event(
            job_id,
            json!({
                "type": "log",
                "msg": format!("sub_fetch_failed lang={} title={}", spec.lang, spec.title)
            }),
        );
        return false;
    };
    if raw.trim().is_empty() || ACTIVE_JOB_ID.load(Ordering::SeqCst) != job_id {
        return false;
    }
    let final_vtt = if should_normalize_vtt(&raw, spec.is_auto) {
        normalize_youtube_vtt(&raw)
    } else {
        raw
    };
    let Ok(path) = write_temp_vtt(job_id, &final_vtt) else {
        return false;
    };
    let path_str = path.to_string_lossy().to_string();
    push_event(
        job_id,
        json!({
            "type": "sub",
            "path": path_str,
            "title": spec.title,
            "lang": spec.lang,
            "select": select,
            "normalized": spec.is_auto,
        }),
    );
    true
}

fn invoke_ytdlp(bin: &str, url: &str, extra_args: &[&str]) -> Result<std::process::Output, String> {
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.args([
        "--skip-download",
        "--ignore-no-formats-error",
        "--no-warnings",
        "--no-playlist",
        "--print",
        "YTF_TITLE:%(title)j",
        "--print",
        "YTF_LANG:%(language)j",
        "--print",
        "YTF_SUBS:%(subtitles)j",
        "--print",
        "YTF_AUTO:%(automatic_captions)j",
    ]);
    cmd.args(extra_args);
    cmd.arg(url);
    cmd.output()
        .map_err(|e| format!("yt-dlp spawn failed ({}): {}", bin, e))
}

fn run_meta_worker(job_id: u64, url: &str, ytdlp_bin: &str, fetch_sub: bool) {
    let stale = || ACTIVE_JOB_ID.load(Ordering::SeqCst) != job_id;
    let started = Instant::now();

    let bin = if ytdlp_bin.trim().is_empty() {
        "yt-dlp"
    } else {
        ytdlp_bin.trim()
    };

    let mut output = match invoke_ytdlp(bin, url, &[]) {
        Ok(out) => out,
        Err(msg) => {
            push_event(job_id, json!({ "type": "error", "msg": msg }));
            return;
        }
    };
    if stale() {
        return;
    }

    if !output.status.success() {
        push_event(
            job_id,
            json!({ "type": "log", "msg": "ytdlp_retry with fallback player_client" }),
        );
        if let Ok(retry_out) = invoke_ytdlp(
            bin,
            url,
            &["--extractor-args", "youtube:player_client=android_vr,visionos,web"],
        ) {
            output = retry_out;
        }
        if stale() {
            return;
        }
    }

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr)
            .replace(['\r', '\n'], " ")
            .chars()
            .take(240)
            .collect::<String>();
        push_event(
            job_id,
            json!({
                "type": "error",
                "msg": format!("yt-dlp exit={:?} stderr={}", output.status.code(), stderr)
            }),
        );
        return;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut title_val = Value::Null;
    let mut lang_val = Value::Null;
    let mut subs_val = Value::Null;
    let mut auto_val = Value::Null;

    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("YTF_TITLE:") {
            if let Ok(v) = serde_json::from_str::<Value>(rest) {
                title_val = v;
            }
        } else if let Some(rest) = line.strip_prefix("YTF_LANG:") {
            if let Ok(v) = serde_json::from_str::<Value>(rest) {
                lang_val = v;
            }
        } else if let Some(rest) = line.strip_prefix("YTF_SUBS:") {
            if let Ok(v) = serde_json::from_str::<Value>(rest) {
                subs_val = v;
            }
        } else if let Some(rest) = line.strip_prefix("YTF_AUTO:") {
            if let Ok(v) = serde_json::from_str::<Value>(rest) {
                auto_val = v;
            }
        }
    }

    if let Some(title) = title_val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        push_event(job_id, json!({ "type": "title", "title": title }));
    }

    if !fetch_sub {
        push_event(
            job_id,
            json!({
                "type": "done",
                "tracks": 0,
                "elapsed_ms": started.elapsed().as_millis() as u64
            }),
        );
        return;
    }

    let video_lang = lang_val.as_str().unwrap_or("");
    let plan = build_track_plan(video_lang, &subs_val, &auto_val);
    push_event(
        job_id,
        json!({
            "type": "log",
            "msg": format!(
                "ytdlp_ok ms={} video_lang={} tracks={} native_ja={} has_trans_src={}",
                started.elapsed().as_millis(),
                video_lang,
                plan.tracks.len(),
                plan.has_native_ja,
                plan.translation_source_url.is_some()
            )
        }),
    );

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(15))
        .build();
    let mut vtt_cache: HashMap<String, String> = HashMap::new();
    let mut attached_count = 0usize;
    let mut selected_any = false;

    // For non-Japanese videos, first add a new Japanese translated subtitle track (without replacing originals)
    let mut pending_tail_translate: Option<(PathBuf, Vec<VttCue>)> = None;
    if !plan.has_native_ja && !stale() {
        let mut tlang_done = false;
        for turl in &plan.tlang_ja_candidates {
            if stale() {
                return;
            }
            if let Ok(raw) = fetch_text_cached(&agent, turl, &mut vtt_cache) {
                let cues = parse_normalized_vtt_cues(&raw);
                if !cues.is_empty() {
                    let rendered = render_vtt_cues(&cues);
                    if let Ok(path) = write_temp_vtt(job_id, &rendered) {
                        push_event(
                            job_id,
                            json!({
                                "type": "sub",
                                "path": path.to_string_lossy().to_string(),
                                "title": "日本語 (自動翻訳)",
                                "lang": "ja",
                                "select": true,
                                "normalized": true,
                            }),
                        );
                        attached_count += 1;
                        selected_any = true;
                        tlang_done = true;
                        push_event(
                            job_id,
                            json!({ "type": "log", "msg": "trans_ja ok via tlang" }),
                        );
                        break;
                    }
                }
            }
        }

        if !tlang_done && !stale() {
            if let Some(ref src_url) = plan.translation_source_url {
                if let Ok(raw_src) = fetch_text_cached(&agent, src_url, &mut vtt_cache) {
                    let mut cues = parse_normalized_vtt_cues(&raw_src);
                    if !cues.is_empty() && !stale() {
                        if cues.len() > HEAD_TRANSLATE_CUES {
                            translate_vtt_cues_to_ja(&mut cues[..HEAD_TRANSLATE_CUES], job_id);
                            if stale() {
                                return;
                            }
                            let head_vtt = render_vtt_cues(&cues);
                            if let Ok(path) = write_temp_vtt(job_id, &head_vtt) {
                                push_event(
                                    job_id,
                                    json!({
                                        "type": "sub",
                                        "path": path.to_string_lossy().to_string(),
                                        "title": "日本語 (自動翻訳)",
                                        "lang": "ja",
                                        "select": true,
                                        "normalized": true,
                                    }),
                                );
                                attached_count += 1;
                                selected_any = true;
                                pending_tail_translate = Some((path, cues));
                                push_event(
                                    job_id,
                                    json!({ "type": "log", "msg": "trans_ja head ok via google" }),
                                );
                            }
                        } else {
                            translate_vtt_cues_to_ja(&mut cues, job_id);
                            if stale() {
                                return;
                            }
                            let full_vtt = render_vtt_cues(&cues);
                            if let Ok(path) = write_temp_vtt(job_id, &full_vtt) {
                                push_event(
                                    job_id,
                                    json!({
                                        "type": "sub",
                                        "path": path.to_string_lossy().to_string(),
                                        "title": "日本語 (自動翻訳)",
                                        "lang": "ja",
                                        "select": true,
                                        "normalized": true,
                                    }),
                                );
                                attached_count += 1;
                                selected_any = true;
                                push_event(
                                    job_id,
                                    json!({ "type": "log", "msg": "trans_ja full ok via google" }),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    // Attach all original / auto tracks (keep original English etc. intact)
    for spec in &plan.tracks {
        if stale() {
            return;
        }
        let select = !selected_any;
        if prepare_and_emit_track(&agent, job_id, spec, select, &mut vtt_cache) {
            attached_count += 1;
            if select {
                selected_any = true;
            }
        }
    }

    // Finish translating the remaining tail cues and trigger sub-reload
    if let Some((path, mut cues)) = pending_tail_translate {
        if !stale() && cues.len() > HEAD_TRANSLATE_CUES {
            translate_vtt_cues_to_ja(&mut cues[HEAD_TRANSLATE_CUES..], job_id);
            if !stale() {
                let full_vtt = render_vtt_cues(&cues);
                if std::fs::write(&path, full_vtt.as_bytes()).is_ok() {
                    push_event(
                        job_id,
                        json!({
                            "type": "sub_reload",
                            "path": path.to_string_lossy().to_string(),
                        }),
                    );
                    push_event(
                        job_id,
                        json!({ "type": "log", "msg": "trans_ja tail ok via google" }),
                    );
                }
            }
        }
    }

    push_event(
        job_id,
        json!({
            "type": "done",
            "tracks": attached_count,
            "elapsed_ms": started.elapsed().as_millis() as u64,
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_vtt_removes_rolling_duplicates_and_entities() {
        let sample = "WEBVTT\n\n00:00:00.100 --> 00:00:02.000 align:start position:0%\n \nHello &amp; welcome\n\n00:00:02.000 --> 00:00:02.010\nHello &amp; welcome\n \n\n00:00:02.010 --> 00:00:04.000\nHello &amp; welcome\n<00:00:02.500><c>World</c>\n";
        let out = normalize_youtube_vtt(sample);
        assert!(!out.contains("00:00:02.000 --> 00:00:02.010"));
        assert!(out.contains("00:00:00.100 --> 00:00:02.000\nHello & welcome\n"));
        assert!(out.contains("00:00:02.010 --> 00:00:04.000\nWorld\n"));
    }

    #[test]
    fn build_track_plan_keeps_english_and_plans_ja_translation_for_en_video() {
        let manual = json!({});
        let auto = json!({
            "en-orig": [{"ext": "vtt", "url": "https://www.youtube.com/api/timedtext?v=abc&kind=asr&lang=en&fmt=vtt"}],
            "ja": [{"ext": "vtt", "url": "https://www.youtube.com/api/timedtext?v=abc&kind=asr&lang=en&tlang=ja&fmt=vtt"}]
        });
        let plan = build_track_plan("en", &manual, &auto);
        assert!(!plan.has_native_ja);
        assert_eq!(plan.tracks.len(), 1);
        assert_eq!(plan.tracks[0].lang, "en");
        assert!(plan.translation_source_url.is_some());
        assert!(!plan.tlang_ja_candidates.is_empty());
    }

    #[test]
    fn build_track_plan_collects_three_tracks_for_ja_video() {
        let manual = json!({
            "ja": [{"ext": "vtt", "name": "Japanese", "url": "https://www.youtube.com/api/timedtext?v=abc&lang=ja&fmt=vtt"}]
        });
        let auto = json!({
            "ja-orig": [{"ext": "vtt", "url": "https://www.youtube.com/api/timedtext?v=abc&kind=asr&lang=ja&fmt=vtt"}],
            "en": [{"ext": "vtt", "url": "https://www.youtube.com/api/timedtext?v=abc&kind=asr&lang=en&fmt=vtt"}]
        });
        let plan = build_track_plan("ja", &manual, &auto);
        assert!(plan.has_native_ja);
        assert_eq!(plan.tracks.len(), 3);
        assert!(plan.translation_source_url.is_none());
    }
}
