-- yt_fast/main.lua
-- YouTube URL を InnerTube + ローカルHTTP先読みプロキシ (yt_fast.dll) で高速解決する
-- 解決できない場合や YouTube 以外の URL は通常の yt-dlp にフォールバックする

local ok_ffi, ffi = pcall(require, 'ffi')
if not ok_ffi then return end

ffi.cdef[[
    int yt_fast_is_youtube(const char* url);
    int yt_fast_resolve(const char* url, char* out_buf, size_t out_cap);
]]

local function get_dll_path()
    local script_dir = mp.get_script_directory()
    if script_dir and script_dir ~= '' then
        return script_dir .. '/yt_fast.dll'
    end
    local src = debug.getinfo(1, 'S').source
    if src and src:sub(1, 1) == '@' then
        local dir = src:sub(2):match('^(.*)[/\\]')
        if dir then
            return dir .. '\\yt_fast.dll'
        end
    end
    return mp.command_native({'expand-path', '~~/scripts/yt_fast/yt_fast.dll'})
end

local dll_path = get_dll_path()
local ok_lib, lib = pcall(ffi.load, dll_path)
if not ok_lib then
    mp.msg.warn('yt_fast: failed to load DLL from ' .. tostring(dll_path) .. ': ' .. tostring(lib))
    return
end

local BUF_SIZE = 4096
local buf = ffi.new('char[?]', BUF_SIZE)

-- ytdl_hook (priority 10) より先に実行する
mp.add_hook('on_load', 9, function()
    local url = mp.get_property('stream-open-filename', '')
    if url == '' then return end
    if not (url:match('^https?://')) then return end

    if lib.yt_fast_is_youtube(url) ~= 1 then
        return
    end

    local rc = lib.yt_fast_resolve(url, buf, BUF_SIZE)
    if rc == 1 then
        local resolved = ffi.string(buf)
        mp.set_property('stream-open-filename', resolved)
        mp.set_property('file-local-options/ytdl', 'no')
        mp.msg.info('yt_fast: resolved via InnerTube proxy')
    else
        mp.msg.warn('yt_fast: fallback to yt-dlp')
    end
end)
