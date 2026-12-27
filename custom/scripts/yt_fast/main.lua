-- yt_fast/main.lua
-- YouTube URL を InnerTube + ローカルHTTP先読みプロキシ (yt_fast.dll / yt_stream_engine) で高速解決する
-- 解決できない場合や YouTube 以外の URL は通常の yt-dlp にフォールバックする
-- タイトル・字幕は再生開始後に yt_fast.dll の裏スレッドで取得・正規化（自動翻訳含む）し、
-- ローカル一時 VTT として非ブロッキングで後付けする
--
-- script-opts 対応:
--   yt_fast-enabled=no  : この起動では yt_fast 全体を無効化する（外部ランチャー用）
--   yt_fast-sub=no      : 字幕取得を無効化する（高速再生・タイトルのみ／音声のみ再生向け）
-- また mpv 標準の --no-video (vid=no) と --ytdl-format (height<=N / best / bestaudio) を尊重する

local mp_options = require('mp.options')
local utils = require('mp.utils')
local ok_ffi, ffi = pcall(require, 'ffi')
if not ok_ffi then return end

local opts = {
    enabled = true,
    sub = true,
}
mp_options.read_options(opts, 'yt_fast')

ffi.cdef[[
    int yt_fast_is_youtube(const char* url);
    int yt_fast_resolve(const char* url, char* out_buf, size_t out_cap);
    int yt_fast_resolve_opts(const char* url, uint64_t max_height, int audio_only, int single_stream, char* out_buf, size_t out_cap);
    uint64_t yt_fast_meta_start(const char* url, const char* ytdlp_path);
    uint64_t yt_fast_meta_start_opts(const char* url, const char* ytdlp_path, int fetch_sub);
    int yt_fast_meta_poll(uint64_t job_id, char* out_buf, size_t out_cap);
    void yt_fast_meta_cancel(uint64_t job_id);
    void yt_fast_meta_cleanup(void);
]]

local function get_script_dir()
    local script_dir = mp.get_script_directory()
    if script_dir and script_dir ~= '' then
        return script_dir
    end
    local src = debug.getinfo(1, 'S').source
    if src and src:sub(1, 1) == '@' then
        local dir = src:sub(2):match('^(.*)[/\\]')
        if dir then
            return dir
        end
    end
    return mp.command_native({'expand-path', '~~/scripts/yt_fast'})
end

local script_dir = get_script_dir()
local dll_path = script_dir .. '/yt_fast.dll'
local log_path = script_dir .. '/last_run.log'

local function find_ytdlp_bin()
    local bundled = mp.command_native({'expand-path', '~~/../yt-dlp.exe'})
    if bundled and bundled ~= '' then
        local info = utils.file_info(bundled)
        if info and info.is_file then
            return bundled, 'bundled'
        end
    end
    return 'yt-dlp', 'path'
end

local ok_lib, lib = pcall(ffi.load, dll_path)
if not ok_lib then
    mp.msg.warn('yt_fast: failed to load DLL from ' .. tostring(dll_path) .. ': ' .. tostring(lib))
    return
end

local ytdlp_bin, ytdlp_source = find_ytdlp_bin()
local URL_BUF_SIZE = 4096
local EVENT_BUF_SIZE = 16384
local url_buf = ffi.new('char[?]', URL_BUF_SIZE)
local event_buf = ffi.new('char[?]', EVENT_BUF_SIZE)

local POLL_INTERVAL_SEC = 0.15

local pending_meta = nil -- { url = string, entry_id = number|nil, want_sub = boolean }
local active_job_id = 0ULL
local poll_timer = nil
local load_seq = 0
local title_overridden = false
local saved_sub_visibility = nil
local auto_shown_sub = false
local log_lines = {}

local function write_diag_log()
    local f = io.open(log_path, 'w')
    if not f then return end
    f:write(table.concat(log_lines, '\n') .. '\n')
    f:close()
end

local function reset_diag_log(header)
    log_lines = {string.format('[%s] %s', os.date('%H:%M:%S'), header)}
    write_diag_log()
end

local function append_diag_log(msg)
    log_lines[#log_lines + 1] = string.format('[%s] %s', os.date('%H:%M:%S'), msg)
    write_diag_log()
end

local function trim_str(s)
    if type(s) ~= 'string' then return '' end
    return (s:gsub('^%s+', ''):gsub('%s+$', ''))
end

local function norm_path(p)
    if type(p) ~= 'string' then return '' end
    return p:gsub('\\', '/'):lower()
end

local function stop_poll_timer()
    if poll_timer then
        pcall(function() poll_timer:kill() end)
        poll_timer = nil
    end
end

local function cancel_meta_fetch()
    stop_poll_timer()
    if active_job_id ~= 0ULL then
        pcall(function() lib.yt_fast_meta_cancel(active_job_id) end)
        active_job_id = 0ULL
    end
end

local function clear_title_override()
    if title_overridden then
        mp.set_property('force-media-title', '')
        title_overridden = false
    end
end

local function restore_sub_visibility_if_needed()
    if auto_shown_sub and saved_sub_visibility ~= nil then
        mp.set_property_bool('sub-visibility', saved_sub_visibility)
    end
    auto_shown_sub = false
    saved_sub_visibility = nil
end

local function parse_format_options()
    local vid = trim_str(mp.get_property('vid', 'auto')):lower()
    local fmt = trim_str(mp.get_property('ytdl-format', '')):lower()

    local audio_only = (vid == 'no' or vid == '0' or vid == 'false')
    if not audio_only and fmt ~= '' then
        if fmt:match('^bestaudio') and not fmt:match('bestvideo') then
            audio_only = true
        end
    end

    local single_stream = false
    if not audio_only and (fmt == 'best' or fmt:match('^best%[') ~= nil) then
        if not fmt:match('bestvideo') then
            single_stream = true
        end
    end

    local max_height = 0
    local h_str = fmt:match('height%s*<=%s*(%d+)')
    if h_str then
        max_height = tonumber(h_str) or 0
    end

    return max_height, audio_only and 1 or 0, single_stream and 1 or 0
end

local function reload_sub_by_path(target_path)
    local want = norm_path(target_path)
    local tracks = mp.get_property_native('track-list', {})
    if type(tracks) == 'table' then
        for _, t in ipairs(tracks) do
            if t.type == 'sub' and norm_path(t['external-filename']) == want and t.id then
                local title = (type(t.title) == 'string' and t.title ~= '') and t.title or '日本語 (自動翻訳)'
                local lang = (type(t.lang) == 'string' and t.lang ~= '') and t.lang or 'ja'
                local flag = t.selected and 'select' or 'auto'
                local ok_rm = pcall(mp.commandv, 'sub-remove', tostring(t.id))
                local ok_add = pcall(mp.command_native, {'sub-add', target_path, flag, title, lang})
                if ok_rm and ok_add then
                    append_diag_log(string.format('sub_reload ok sid=%s title=%s flag=%s', tostring(t.id), title, flag))
                    return
                end
                break
            end
        end
    end
    pcall(mp.commandv, 'sub-reload')
    append_diag_log('sub_reload fallback')
end

local function handle_meta_event(my_seq, ev, want_sub)
    if my_seq ~= load_seq or type(ev) ~= 'table' then return end
    local kind = ev.type

    if kind == 'title' then
        if type(ev.title) == 'string' and ev.title ~= '' then
            mp.set_property('force-media-title', ev.title)
            title_overridden = true
            append_diag_log('title_set=yes')
        end
    elseif kind == 'sub' then
        if not want_sub then return end
        if type(ev.path) ~= 'string' or ev.path == '' then return end
        local flag = ev.select and 'select' or 'auto'
        local title = (type(ev.title) == 'string' and ev.title ~= '') and ev.title or (ev.lang or 'Subtitle')
        local lang = (type(ev.lang) == 'string' and ev.lang ~= '') and ev.lang or 'und'
        local ok, err = pcall(mp.command_native, {'sub-add', ev.path, flag, title, lang})
        if ok then
            append_diag_log(string.format(
                'sub_add ok lang=%s flag=%s norm=%s title=%s',
                lang, flag, tostring(ev.normalized), title
            ))
            if ev.select then
                mp.set_property_bool('sub-visibility', true)
                auto_shown_sub = true
            end
        else
            append_diag_log(string.format('sub_add err lang=%s msg=%s', lang, tostring(err)))
        end
    elseif kind == 'sub_reload' then
        if not want_sub then return end
        if type(ev.path) == 'string' and ev.path ~= '' then
            reload_sub_by_path(ev.path)
        end
    elseif kind == 'log' then
        if type(ev.msg) == 'string' then
            append_diag_log(ev.msg)
        end
    elseif kind == 'error' then
        local msg = tostring(ev.msg or 'unknown error')
        append_diag_log('meta_error: ' .. msg)
        mp.msg.warn('yt_fast: ' .. msg)
    elseif kind == 'done' then
        append_diag_log(string.format(
            'meta_done tracks=%s elapsed_ms=%s',
            tostring(ev.tracks or 0), tostring(ev.elapsed_ms or 0)
        ))
        mp.msg.info(string.format('yt_fast: finished attaching %s subtitle track(s)', tostring(ev.tracks or 0)))
    end
end

local function start_meta_fetch(url, want_sub)
    cancel_meta_fetch()
    load_seq = load_seq + 1
    local my_seq = load_seq

    -- Refresh yt-dlp binary check in case it was added after startup
    ytdlp_bin, ytdlp_source = find_ytdlp_bin()
    append_diag_log(string.format('start_meta_fetch seq=%d bin_src=%s want_sub=%s', my_seq, ytdlp_source, tostring(want_sub)))
    mp.msg.info('yt_fast: fetching title/subtitles in background via yt_fast.dll')

    local job_id = lib.yt_fast_meta_start_opts(url, ytdlp_bin, want_sub and 1 or 0)
    if job_id == 0ULL then
        append_diag_log('meta_start_failed')
        return
    end
    active_job_id = job_id

    poll_timer = mp.add_periodic_timer(POLL_INTERVAL_SEC, function()
        if my_seq ~= load_seq or active_job_id ~= job_id then
            stop_poll_timer()
            return
        end
        while true do
            local rc = lib.yt_fast_meta_poll(job_id, event_buf, EVENT_BUF_SIZE)
            if rc == 1 then
                local raw = ffi.string(event_buf)
                local ok, ev = pcall(utils.parse_json, raw)
                if ok and type(ev) == 'table' then
                    handle_meta_event(my_seq, ev, want_sub)
                end
            elseif rc == 0 then
                break
            else
                active_job_id = 0ULL
                stop_poll_timer()
                break
            end
        end
    end)
end

-- ytdl_hook (priority 10) より先に実行する
mp.add_hook('on_load', 9, function()
    cancel_meta_fetch()
    clear_title_override()
    pending_meta = nil
    load_seq = load_seq + 1

    if not opts.enabled then
        mp.msg.info('yt_fast: disabled via script-opts')
        return
    end

    local raw_url = mp.get_property('stream-open-filename', '')
    local url = trim_str(raw_url)
    if url == '' or not url:match('^https?://') then
        restore_sub_visibility_if_needed()
        return
    end

    if lib.yt_fast_is_youtube(url) ~= 1 then
        restore_sub_visibility_if_needed()
        return
    end

    if saved_sub_visibility == nil then
        saved_sub_visibility = mp.get_property_bool('sub-visibility', false)
    end

    local max_height, audio_only, single_stream = parse_format_options()
    local want_sub = (opts.sub == true) and (audio_only == 0)

    local entry_id = mp.get_property_number('playlist-playing-pos')
    local rc = lib.yt_fast_resolve_opts(url, max_height, audio_only, single_stream, url_buf, URL_BUF_SIZE)
    if rc == 1 then
        local resolved = ffi.string(url_buf)
        mp.set_property('stream-open-filename', resolved)
        mp.set_property('file-local-options/ytdl', 'no')
        pending_meta = {url = url, entry_id = entry_id, want_sub = want_sub}
        reset_diag_log(string.format(
            'on_load resolved seq=%d entry=%s max_h=%d audio=%d single=%d sub=%s',
            load_seq, tostring(entry_id), max_height, audio_only, single_stream, tostring(want_sub)
        ))
        mp.msg.info('yt_fast: resolved via InnerTube proxy')
    else
        reset_diag_log(string.format('on_load fallback rc=%d', rc))
        mp.msg.warn('yt_fast: fallback to yt-dlp')
    end
end)

mp.register_event('file-loaded', function()
    if pending_meta then
        local url = pending_meta.url
        local want_sub = pending_meta.want_sub
        pending_meta = nil
        append_diag_log('file-loaded -> trigger meta fetch')
        start_meta_fetch(url, want_sub)
    end
end)

mp.register_event('end-file', function(ev)
    cancel_meta_fetch()
    load_seq = load_seq + 1
    clear_title_override()
    if pending_meta then
        append_diag_log(string.format('end-file reason=%s (kept pending)', tostring(ev and ev.reason)))
    end
end)

mp.register_event('shutdown', function()
    cancel_meta_fetch()
    pcall(function() lib.yt_fast_meta_cleanup() end)
end)
