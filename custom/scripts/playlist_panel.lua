-- Right-side playlist panel prototype for standalone mpv.
-- Draws playlist rows with ASS and thumbnail slots with overlay-add (IDs 50..65).

local mp = require("mp")
local msg = require("mp.msg")
local utils = require("mp.utils")
local assdraw = require("mp.assdraw")

local OVERLAY_ID_BASE = 50
local DIM_OVERLAY_ID_BASE = 66
local MAX_SLOTS = 16
local MAX_CONCURRENT_JOBS = 2
local HEADER_H = 52
local ROW_PAD_Y = 7
local PANEL_PAD_X = 12
local THUMB_W = 192
local THUMB_H = 108
local ROW_H = THUMB_H + ROW_PAD_Y * 2
local ROW_GAP = 4

local CACHE_DIR = mp.command_native({ "expand-path", "~~/playlist-panel-cache" })
local PROGRESS_FILE = CACHE_DIR .. "/progress.tsv"
local DIM_BGRA_PATH = (CACHE_DIR .. "/_dim_1x1.bgra"):gsub("/", "\\")
local cache_dir_ready = false
local dim_file_ready = false
local progress_map = {}
local progress_loaded = false
local mafuyu_meta = {}
local duration_mem = {}
local dur_queue = {}
local dur_queued_map = {}
local dur_failed_map = {}
local active_dur_jobs = 0
local MAX_CONCURRENT_DUR_JOBS = 2
local CACHE_MAX_BYTES = 500 * 1024 * 1024

local osd_overlay = mp.create_osd_overlay("ass-events")
local visible = false
local playlist = {}
local is_dir_mode = false
local scroll_idx = 1

local MEDIA_EXTS = {
	mp4 = true, mkv = true, webm = true, avi = true, mov = true, wmv = true,
	flv = true, m4v = true, mpg = true, mpeg = true, ts = true, m2ts = true,
	ogv = true, mp3 = true, flac = true, m4a = true, wav = true, ogg = true,
	opus = true, aac = true, wma = true,
}

local function is_media_filename(name)
	local ext = tostring(name or ""):match("%.([^%.]+)$")
	if not ext then
		return false
	end
	return MEDIA_EXTS[ext:lower()] == true
end

local function build_directory_items()
	local cur_path = mp.get_property("path")
	if type(cur_path) ~= "string" or cur_path == "" or cur_path:match("^https?://") or cur_path:match("^edl://") then
		return nil, 1
	end
	local dir, cur_name = utils.split_path(cur_path)
	if not dir or dir == "" or dir == "." then
		local wd = mp.get_property("working-directory") or ""
		if wd ~= "" then
			dir = wd
		end
	end
	local entries = utils.readdir(dir, "files")
	if not entries or #entries == 0 then
		return nil, 1
	end
	local files = {}
	for _, name in ipairs(entries) do
		if is_media_filename(name) then
			files[#files + 1] = name
		end
	end
	table.sort(files, function(a, b)
		return a:lower() < b:lower()
	end)
	if #files == 0 then
		return nil, 1
	end
	local items = {}
	local cur_idx = 1
	local cur_lower = (cur_name or ""):lower()
	for i, name in ipairs(files) do
		local is_cur = (name:lower() == cur_lower)
		if is_cur then
			cur_idx = i
		end
		items[i] = {
			filename = utils.join_path(dir, name),
			title = name,
			current = is_cur,
			from_dir = true,
		}
	end
	return items, cur_idx
end

local function refresh_items()
	local pl = mp.get_property_native("playlist") or {}
	if #pl > 1 then
		playlist = pl
		is_dir_mode = false
		return mp.get_property_number("playlist-pos-1") or 1
	end
	local dir_items, cur_idx = build_directory_items()
	if dir_items and #dir_items > 1 then
		playlist = dir_items
		is_dir_mode = true
		return cur_idx
	end
	playlist = pl
	is_dir_mode = false
	return mp.get_property_number("playlist-pos-1") or 1
end
local hover_slot = nil
local active_overlays = {}
local active_jobs = 0
local job_queue = {}
local job_queued_map = {}
local failed_map = {}
local cache_hits = 0
local cache_misses = 0
local mouse_bound = false

local function ensure_cache_dir()
	if cache_dir_ready then
		return true
	end
	local info = utils.file_info(CACHE_DIR)
	if info and info.is_dir then
		cache_dir_ready = true
		return true
	end
	local win_dir = CACHE_DIR:gsub("/", "\\")
	mp.command_native({
		name = "subprocess",
		playback_only = false,
		capture_stdout = true,
		capture_stderr = true,
		args = { "cmd.exe", "/c", "mkdir", win_dir },
	})
	info = utils.file_info(CACHE_DIR)
	if info and info.is_dir then
		cache_dir_ready = true
		return true
	end
	os.execute('mkdir "' .. win_dir .. '" >nul 2>&1')
	info = utils.file_info(CACHE_DIR)
	cache_dir_ready = (info and info.is_dir) == true
	if not cache_dir_ready then
		msg.warn("Failed to create cache dir: " .. win_dir)
	end
	return cache_dir_ready
end

local function hash_key(str)
	local h1 = 5381
	local h2 = 2166136261
	for i = 1, #str do
		local b = string.byte(str, i)
		h1 = ((h1 * 33) + b) % 4294967296
		h2 = ((h2 * 16777619) + b) % 4294967296
	end
	return string.format("%08x%08x", h1, h2)
end

local function ass_escape(str)
	return (tostring(str or ""):gsub("\\", "\\\\"):gsub("{", "\\{"):gsub("}", "\\}"))
end

local function utf8_chars(str)
	local out = {}
	for ch in tostring(str or ""):gmatch("[%z\1-\127\194-\244][\128-\191]*") do
		out[#out + 1] = ch
	end
	return out
end

local function char_display_width(ch)
	-- ASCII / halfwidth chars take roughly 0.55 em in Meiryo
	if #ch == 1 then
		local b = string.byte(ch)
		if b and b >= 32 and b <= 126 then
			if ch == "i" or ch == "l" or ch == "I" or ch == "." or ch == "," or ch == " " or ch == ":" then
				return 0.36
			elseif ch == "W" or ch == "M" then
				return 0.85
			end
			return 0.56
		end
	end
	return 1.0
end

local function wrap_utf8_lines(str, max_width_em, max_lines)
	local chars = utf8_chars(str)
	local lines = {}
	local cur = {}
	local cur_w = 0
	local i = 1
	while i <= #chars do
		local ch = chars[i]
		local cw = char_display_width(ch)
		if #lines == max_lines - 1 and cur_w + cw > max_width_em then
			-- Trim trailing chars to fit ellipsis on the final line
			while #cur > 0 and cur_w + 1.0 > max_width_em do
				local last = table.remove(cur)
				cur_w = cur_w - char_display_width(last)
			end
			lines[#lines + 1] = table.concat(cur) .. "…"
			return lines
		end
		if cur_w + cw > max_width_em and #cur > 0 then
			lines[#lines + 1] = table.concat(cur)
			cur = {}
			cur_w = 0
			if ch == " " then
				i = i + 1
			end
		else
			cur[#cur + 1] = ch
			cur_w = cur_w + cw
			i = i + 1
		end
	end
	if #cur > 0 then
		lines[#lines + 1] = table.concat(cur)
	end
	return lines
end

local function split_episode_title(raw)
	local s = tostring(raw or "")
	-- Match "Series Name - S01E56 Episode Title"
	local ep_code, rest = s:match("^.-%s+%-%s+(S%d+E%d+)%s+(.+)$")
	if ep_code and rest and #rest > 0 then
		return rest, ep_code
	end
	return s, nil
end

local function extract_youtube_id(raw)
	if type(raw) ~= "string" then
		return nil
	end
	-- Match local yt_stream_engine proxy URL: http://127.0.0.1:<port>/yt/<video_id>/...
	local id = raw:match("/yt/([%w%-_]+)/")
	if id and #id == 11 then
		return id
	end
	id = raw:match("[?&]v=([%w%-_]+)")
	if id and #id == 11 then
		return id
	end
	id = raw:match("youtu%.be/([%w%-_]+)")
	if id and #id == 11 then
		return id
	end
	id = raw:match("/shorts/([%w%-_]+)") or raw:match("/live/([%w%-_]+)")
	if id and #id == 11 then
		return id
	end
	return nil
end

local function find_local_thumb(path)
	if type(path) ~= "string" or path == "" then
		return nil
	end
	if path:match("^https?://") then
		return nil
	end
	local dir, file = utils.split_path(path)
	local stem = file:match("^(.+)%.[^%.]+$") or file
	local exts = { "jpg", "jpeg", "png", "webp", "avif" }
	for _, ext in ipairs(exts) do
		local c = utils.join_path(dir, stem .. "-thumb." .. ext)
		local info = utils.file_info(c)
		if info and info.is_file then
			return c
		end
	end
	for _, ext in ipairs(exts) do
		local c = utils.join_path(dir, stem .. "." .. ext)
		local info = utils.file_info(c)
		if info and info.is_file then
			return c
		end
	end
	return nil
end

local function resolve_thumb_source(item)
	local filename = item.filename or ""
	local local_img = find_local_thumb(filename)
	if local_img then
		return local_img, false
	end
	local yt_id = extract_youtube_id(filename)
	if yt_id then
		return "https://i.ytimg.com/vi/" .. yt_id .. "/mqdefault.jpg", false
	end
	if filename ~= "" and not filename:match("^https?://") then
		local info = utils.file_info(filename)
		if info and info.is_file then
			local lower = filename:lower()
			if not lower:match("%.strm$") then
				return filename, true
			end
		end
	end
	return nil, false
end

local function cache_path_for(item)
	local key = (item.filename or "") .. "|" .. THUMB_W .. "x" .. THUMB_H
	return CACHE_DIR .. "/" .. hash_key(key) .. ".bgra"
end

local function item_state_key(filename)
	local raw = tostring(filename or "")
	local yt_id = extract_youtube_id(raw)
	if yt_id then
		return "yt:" .. yt_id
	end
	return "f:" .. hash_key(raw:lower())
end

local function format_duration(sec)
	sec = tonumber(sec)
	if not sec or sec <= 0 then
		return nil
	end
	local total = math.floor(sec + 0.5)
	local h = math.floor(total / 3600)
	local m = math.floor((total % 3600) / 60)
	local s = total % 60
	if h > 0 then
		return string.format("%d:%02d:%02d", h, m, s)
	end
	return string.format("%d:%02d", m, s)
end

local function load_progress_map()
	if progress_loaded then
		return
	end
	progress_loaded = true
	local f = io.open(PROGRESS_FILE:gsub("/", "\\"), "r")
	if not f then
		return
	end
	for line in f:lines() do
		local k, pos, dur = line:match("^([^\t]+)\t([^\t]+)\t([^\t]+)$")
		if k then
			progress_map[k] = { pos = tonumber(pos) or 0, dur = tonumber(dur) or 0 }
		end
	end
	f:close()
end

local function save_progress_map()
	if not ensure_cache_dir() then
		return
	end
	local path = PROGRESS_FILE:gsub("/", "\\")
	local tmp = path .. ".tmp"
	local f = io.open(tmp, "w")
	if not f then
		return
	end
	for k, v in pairs(progress_map) do
		if v.dur and v.dur > 0 then
			f:write(string.format("%s\t%.1f\t%.1f\n", k, v.pos or 0, v.dur))
		end
	end
	f:close()
	os.remove(path)
	os.rename(tmp, path)
end

local function ensure_dim_bgra()
	if dim_file_ready then
		return true
	end
	if not ensure_cache_dir() then
		return false
	end
	local info = utils.file_info(DIM_BGRA_PATH)
	if info and info.is_file and info.size == 4 then
		dim_file_ready = true
		return true
	end
	local f = io.open(DIM_BGRA_PATH, "wb")
	if not f then
		return false
	end
	-- 1x1 semi-transparent black pixel in BGRA (alpha 0x66 = ~40% darken)
	f:write(string.char(0x00, 0x00, 0x00, 0x66))
	f:close()
	dim_file_ready = true
	return true
end

local function record_current_progress(finished_eof)
	local path = mp.get_property("path")
	local pos = mp.get_property_number("time-pos")
	local dur = mp.get_property_number("duration")
	if not path or path == "" or not dur or dur <= 1 then
		return
	end
	load_progress_map()
	local key = item_state_key(path)
	local cur_pos = math.max(0, math.min(pos or 0, dur))
	if finished_eof or (dur > 3 and (cur_pos >= dur - 5 or (cur_pos / dur) >= 0.94)) then
		cur_pos = dur
	end
	progress_map[key] = { pos = cur_pos, dur = dur }
	duration_mem[key] = dur
	save_progress_map()
end

local function read_nfo_duration(filename)
	if type(filename) ~= "string" or filename == "" or filename:match("^https?://") then
		return nil
	end
	local nfo_path = filename:gsub("%.[^%.\\/]+$", "") .. ".nfo"
	local f = io.open(nfo_path, "r")
	if not f then
		return nil
	end
	local content = f:read("*a")
	f:close()
	if not content then
		return nil
	end
	local sec = content:match("<durationinseconds>(%d+)</durationinseconds>")
	if sec then
		local n = tonumber(sec)
		if n and n > 0 then
			return n
		end
	end
	return nil
end

local function dur_cache_path(key)
	return (CACHE_DIR .. "/" .. hash_key(key) .. ".dur"):gsub("/", "\\")
end

local function get_mafuyu_meta(item)
	if not item or item.from_dir or not item.id then
		return nil
	end
	return mafuyu_meta[tostring(item.id)]
end

local function get_cached_duration(item)
	local m = get_mafuyu_meta(item)
	if m and tonumber(m.dur) and tonumber(m.dur) > 0 then
		return tonumber(m.dur)
	end
	local filename = item.filename or ""
	local key = item_state_key(filename)
	if duration_mem[key] and duration_mem[key] > 0 then
		return duration_mem[key]
	end
	local pm = progress_map[key]
	if pm and pm.dur and pm.dur > 0 then
		duration_mem[key] = pm.dur
		return pm.dur
	end
	local dpath = dur_cache_path(key)
	local f = io.open(dpath, "r")
	if f then
		local txt = f:read("*l")
		f:close()
		local n = tonumber(txt or "")
		if n and n > 0 then
			duration_mem[key] = n
			return n
		end
	end
	local nfo_sec = read_nfo_duration(filename)
	if nfo_sec then
		duration_mem[key] = nfo_sec
		return nfo_sec
	end
	-- Queue ffprobe for local media files only (never probe remote URLs)
	if filename ~= "" and not filename:match("^https?://") and not filename:lower():match("%.strm$") then
		if not dur_failed_map[key] and not dur_queued_map[key] then
			local info = utils.file_info(filename)
			if info and info.is_file then
				dur_queued_map[key] = true
				dur_queue[#dur_queue + 1] = { key = key, path = filename, cache_path = dpath }
			end
		end
	end
	return nil
end

local function get_progress_ratio(item, dur_sec)
	local filename = item.filename or ""
	local key = item_state_key(filename)
	local raw_ratio = 0
	local dur = 0
	local pos = 0
	if item.current == true then
		pos = mp.get_property_number("time-pos") or 0
		dur = mp.get_property_number("duration") or dur_sec or 0
	else
		local m = get_mafuyu_meta(item)
		if m then
			if m.played == true then
				return 1.0, true
			end
			local pct = tonumber(m.pct) or 0
			if pct > 0 then
				local r = math.max(0, math.min(1, pct / 100))
				return r, r >= 0.94
			end
		end
		local pm = progress_map[key]
		if pm and pm.dur and pm.dur > 1 then
			pos = pm.pos or 0
			dur = pm.dur
		end
	end
	if dur > 1 then
		raw_ratio = math.max(0, math.min(1, pos / dur))
		if dur > 3 and (pos >= dur - 5 or raw_ratio >= 0.94) then
			return 1.0, true
		end
	end
	return raw_ratio, false
end

local function get_layout()
	local osd_w, osd_h = mp.get_osd_size()
	if not osd_w or osd_w <= 0 or not osd_h or osd_h <= 0 then
		return nil
	end
	local scale = math.max(0.50, math.min(1.0, math.min(osd_w / 1600, osd_h / 960)))
	local header_h = math.floor(HEADER_H * scale)
	local pad_x = math.max(8, math.floor(PANEL_PAD_X * scale))
	local row_pad_y = math.max(5, math.floor(ROW_PAD_Y * scale))
	local row_gap = math.max(3, math.floor(ROW_GAP * scale))
	local thumb_dw = math.max(86, math.floor(THUMB_W * 0.9 * scale))
	local thumb_dh = math.max(49, math.floor(THUMB_H * 0.9 * scale))
	local row_h = thumb_dh + row_pad_y * 2
	local inner_pad_x = math.max(4, math.floor(6 * scale))
	local text_gap = math.max(8, math.floor(14 * scale))

	local panel_w = math.floor(math.max(math.min(osd_w - 16, 211), math.min(401, osd_w * 0.234)))
	local panel_x = osd_w - panel_w
	local panel_y = 0
	local panel_h = osd_h
	local list_y = header_h + math.max(4, math.floor(6 * scale))
	local avail_h = math.max(row_h, panel_h - list_y - math.max(4, math.floor(8 * scale)))
	local rows_fit = math.floor(math.max(1, math.min(MAX_SLOTS, (avail_h + row_gap) / (row_h + row_gap))))

	local font_header = math.max(19, math.floor(31 * scale))
	local font_stats = math.max(13, math.floor(18 * scale))
	local font_title = math.max(15, math.floor(25 * scale))
	local font_meta = math.max(13, math.floor(19 * scale))
	local line_step = math.max(20, math.floor(33 * scale))

	return {
		osd_w = osd_w,
		osd_h = osd_h,
		scale = scale,
		header_h = header_h,
		pad_x = pad_x,
		row_pad_y = row_pad_y,
		row_gap = row_gap,
		inner_pad_x = inner_pad_x,
		text_gap = text_gap,
		thumb_dw = thumb_dw,
		thumb_dh = thumb_dh,
		row_h = row_h,
		panel_x = panel_x,
		panel_y = panel_y,
		panel_w = panel_w,
		panel_h = panel_h,
		list_y = list_y,
		rows_fit = rows_fit,
		font_header = font_header,
		font_stats = font_stats,
		font_title = font_title,
		font_meta = font_meta,
		line_step = line_step,
	}
end

local function clear_overlays()
	for id, _ in pairs(active_overlays) do
		mp.command_native_async({ "overlay-remove", id }, function() end)
	end
	active_overlays = {}
end

local function clamp_scroll(rows_fit)
	local max_scroll = math.max(1, #playlist - rows_fit + 1)
	if scroll_idx < 1 then
		scroll_idx = 1
	elseif scroll_idx > max_scroll then
		scroll_idx = max_scroll
	end
end

local render

local function pump_dur_jobs()
	if not visible then
		dur_queue = {}
		dur_queued_map = {}
		return
	end
	while active_dur_jobs < MAX_CONCURRENT_DUR_JOBS and #dur_queue > 0 do
		local job = table.remove(dur_queue, 1)
		active_dur_jobs = active_dur_jobs + 1
		mp.command_native_async({
			name = "subprocess",
			playback_only = false,
			capture_stdout = true,
			capture_stderr = true,
			args = {
				"ffprobe",
				"-v", "error",
				"-show_entries", "format=duration",
				"-of", "default=noprint_wrappers=1:nokey=1",
				job.path,
			},
		}, function(success, result)
			active_dur_jobs = active_dur_jobs - 1
			dur_queued_map[job.key] = nil
			local out = result and result.stdout and result.stdout:match("([%d%.]+)")
			local sec = tonumber(out or "")
			if success and sec and sec > 0 then
				duration_mem[job.key] = sec
				if ensure_cache_dir() then
					local f = io.open(job.cache_path, "w")
					if f then
						f:write(string.format("%.1f\n", sec))
						f:close()
					end
				end
				if visible then
					render()
				end
			else
				dur_failed_map[job.key] = true
			end
			if visible then
				pump_dur_jobs()
			end
		end)
	end
end

local function pump_jobs()
	if not visible then
		job_queue = {}
		job_queued_map = {}
		return
	end
	while active_jobs < MAX_CONCURRENT_JOBS and #job_queue > 0 do
		local job = table.remove(job_queue, 1)
		local src = job.source
		local is_video = job.is_video
		local out_path = job.cache_path:gsub("/", "\\")
		local tmp_path = out_path .. ".tmp"
		active_jobs = active_jobs + 1

		local vf = string.format(
			"scale=%d:%d:force_original_aspect_ratio=increase,crop=%d:%d",
			THUMB_W,
			THUMB_H,
			THUMB_W,
			THUMB_H
		)
		local args = { "ffmpeg", "-hide_banner", "-loglevel", "error" }
		if is_video then
			args[#args + 1] = "-ss"
			args[#args + 1] = "5"
		end
		args[#args + 1] = "-i"
		args[#args + 1] = src
		args[#args + 1] = "-frames:v"
		args[#args + 1] = "1"
		args[#args + 1] = "-vf"
		args[#args + 1] = vf
		args[#args + 1] = "-f"
		args[#args + 1] = "rawvideo"
		args[#args + 1] = "-pix_fmt"
		args[#args + 1] = "bgra"
		args[#args + 1] = "-y"
		args[#args + 1] = tmp_path

		mp.command_native_async({
			name = "subprocess",
			playback_only = false,
			capture_stdout = false,
			capture_stderr = true,
			args = args,
		}, function(success, result)
			active_jobs = active_jobs - 1
			job_queued_map[job.cache_path] = nil
			local ok = success and result and result.status == 0
			if ok then
				local info = utils.file_info(tmp_path)
				local expected = THUMB_W * THUMB_H * 4
				if info and info.size == expected then
					os.remove(out_path)
					os.rename(tmp_path, out_path)
				else
					msg.warn("Unexpected thumb size for " .. src)
					os.remove(tmp_path)
					failed_map[job.cache_path] = true
				end
			else
				msg.warn("ffmpeg failed for " .. src .. ": " .. tostring(result and result.stderr or ""))
				os.remove(tmp_path)
				failed_map[job.cache_path] = true
			end
			if visible then
				render()
				pump_jobs()
			end
		end)
	end
end

local function enqueue_thumb(item)
	local cpath = cache_path_for(item)
	local info = utils.file_info(cpath)
	local expected = THUMB_W * THUMB_H * 4
	if info and info.is_file and info.size == expected then
		cache_hits = cache_hits + 1
		return cpath:gsub("/", "\\")
	end
	if failed_map[cpath] then
		return nil
	end
	cache_misses = cache_misses + 1
	if not job_queued_map[cpath] then
		local src, is_video = resolve_thumb_source(item)
		if not src then
			failed_map[cpath] = true
			return nil
		end
		job_queued_map[cpath] = true
		job_queue[#job_queue + 1] = {
			source = src,
			is_video = is_video,
			cache_path = cpath,
		}
	end
	return nil
end

local function draw_rect(ass, x, y, w, h, color_bgr, alpha_hex)
	ass:new_event()
	ass:append(string.format("{\\an7\\pos(%d,%d)\\bord0\\shad0\\1c&H%s&\\1a&H%s&}", x, y, color_bgr, alpha_hex))
	ass:draw_start()
	ass:rect_cw(0, 0, w, h)
	ass:draw_stop()
end

local function draw_text(ass, x, y, text, size, color_bgr, align, bold)
	ass:new_event()
	ass:append(
		string.format(
			"{\\an%d\\pos(%d,%d)\\fnMeiryo\\fs%d\\b%d\\bord0\\shad0\\1c&H%s&}%s",
			align or 7,
			x,
			y,
			size,
			bold and 1 or 0,
			color_bgr,
			ass_escape(text)
		)
	)
end

local function set_video_margin(ratio, panel_w)
	mp.set_property_number("video-margin-ratio-right", ratio)
	mp.set_property_number("user-data/playlist-panel/width", panel_w or 0)
end

render = function()
	if not visible then
		set_video_margin(0, 0)
		osd_overlay:remove()
		clear_overlays()
		return
	end

	local layout = get_layout()
	if not layout then
		return
	end

	set_video_margin(math.max(0, math.min(0.6, layout.panel_w / layout.osd_w)), layout.panel_w)

	clamp_scroll(layout.rows_fit)
	ensure_cache_dir()
	load_progress_map()

	local ass = assdraw.ass_new()
	-- Panel background (pure black for OLED) and subtle border
	draw_rect(ass, layout.panel_x, layout.panel_y, layout.panel_w, layout.panel_h, "000000", "00")
	draw_rect(ass, layout.panel_x, layout.panel_y, 1, layout.panel_h, "2A2A2A", "00")
	draw_rect(ass, layout.panel_x + 1, layout.header_h, layout.panel_w - 1, 1, "2A2A2A", "00")

	local title_txt = string.format(is_dir_mode and "Folder (%d)" or "Playlist (%d)", #playlist)
	draw_text(
		ass,
		layout.panel_x + layout.pad_x,
		math.floor((layout.header_h - layout.font_header) / 2),
		title_txt,
		layout.font_header,
		"FFFFFF",
		7,
		true
	)

	local stats_txt = string.format("jobs:%d  hit:%d  miss:%d", active_jobs + #job_queue, cache_hits, cache_misses)
	draw_text(
		ass,
		layout.osd_w - layout.pad_x,
		math.floor((layout.header_h - layout.font_stats) / 2),
		stats_txt,
		layout.font_stats,
		"A49B94",
		9,
		false
	)

	local used_ids = {}
	local row_w = layout.panel_w - layout.pad_x * 2
	local text_area_w = math.max(60, row_w - layout.inner_pad_x - layout.thumb_dw - layout.text_gap - layout.inner_pad_x)
	local max_width_em = math.max(6.0, text_area_w / (layout.font_title * 0.72))

	for slot = 1, layout.rows_fit do
		local idx = scroll_idx + slot - 1
		local item = playlist[idx]
		if not item then
			break
		end

		local row_x = layout.panel_x + layout.pad_x
		local row_y = layout.list_y + (slot - 1) * (layout.row_h + layout.row_gap)
		local is_current = item.current == true
		local is_hover = hover_slot == slot

		if is_current then
			draw_rect(ass, row_x, row_y, row_w, layout.row_h, "1F1F1F", "00")
			draw_rect(ass, row_x, row_y, 3, layout.row_h, "FFFFFF", "00")
		elseif is_hover then
			draw_rect(ass, row_x, row_y, row_w, layout.row_h, "141414", "00")
		end

		-- Thumbnail placeholder box
		local tx = row_x + layout.inner_pad_x
		local ty = row_y + layout.row_pad_y
		draw_rect(ass, tx, ty, layout.thumb_dw, layout.thumb_dh, "0A0A0A", "00")

		local raw_title = (type(item.title) == "string" and #item.title > 0) and item.title
			or (item.filename and item.filename:match("([^/\\]+)$"))
			or ("Item " .. idx)
		local clean_title, ep_code = split_episode_title(raw_title)
		local lines = wrap_utf8_lines(clean_title, max_width_em, 2)

		local label_x = tx + layout.thumb_dw + layout.text_gap
		if lines[1] then
			draw_text(
				ass,
				label_x,
				ty + 2,
				lines[1],
				layout.font_title,
				is_current and "FFFFFF" or "E1DEDB",
				7,
				is_current
			)
		end
		if lines[2] then
			draw_text(
				ass,
				label_x,
				ty + 2 + layout.line_step,
				lines[2],
				layout.font_title,
				is_current and "FFFFFF" or "E1DEDB",
				7,
				is_current
			)
		end

		local dur_sec = get_cached_duration(item)
		local ratio, is_watched = get_progress_ratio(item, dur_sec)
		local dur_label = format_duration(dur_sec)

		local meta = is_current and string.format("#%d  再生中", idx) or string.format("#%d", idx)
		if is_watched and not is_current then
			meta = meta .. "  ・  視聴済み"
		end
		if ep_code then
			meta = meta .. "  ・  " .. ep_code
		end
		if dur_label then
			meta = meta .. "  ・  " .. dur_label
		end
		draw_text(
			ass,
			label_x,
			ty + layout.thumb_dh - layout.font_meta - 1,
			meta,
			layout.font_meta,
			is_current and "FFFFFF" or "A49B94",
			7,
			false
		)

		local cpath = enqueue_thumb(item)
		local oid = OVERLAY_ID_BASE + slot - 1
		if cpath then
			used_ids[oid] = true
			active_overlays[oid] = true
			mp.command_native_async({
				"overlay-add",
				oid,
				tx,
				ty,
				cpath,
				0,
				"bgra",
				THUMB_W,
				THUMB_H,
				THUMB_W * 4,
				layout.thumb_dw,
				layout.thumb_dh,
			}, function() end)
			if is_watched and ensure_dim_bgra() then
				local dim_id = DIM_OVERLAY_ID_BASE + slot - 1
				used_ids[dim_id] = true
				active_overlays[dim_id] = true
				mp.command_native_async({
					"overlay-add",
					dim_id,
					tx,
					ty,
					DIM_BGRA_PATH,
					0,
					"bgra",
					1,
					1,
					4,
					layout.thumb_dw,
					layout.thumb_dh,
				}, function() end)
			end
		end

		-- Progress bar directly below the thumbnail so overlay-add never covers it
		if ratio > 0.005 then
			local bar_h = math.max(3, math.floor(4 * layout.scale))
			local bar_y = ty + layout.thumb_dh + 1
			local fill_w = (ratio >= 1.0) and layout.thumb_dw or math.max(4, math.floor(layout.thumb_dw * ratio))
			draw_rect(ass, tx, bar_y, layout.thumb_dw, bar_h, "383838", "00")
			draw_rect(ass, tx, bar_y, fill_w, bar_h, "4444EF", "00")
		end
	end

	-- Remove unused slots
	for oid, _ in pairs(active_overlays) do
		if not used_ids[oid] then
			active_overlays[oid] = nil
			mp.command_native_async({ "overlay-remove", oid }, function() end)
		end
	end

	osd_overlay.res_x = layout.osd_w
	osd_overlay.res_y = layout.osd_h
	osd_overlay.data = ass.text
	osd_overlay:update()

	pump_jobs()
	pump_dur_jobs()
end

local function slot_at_mouse()
	local mx, my = mp.get_mouse_pos()
	local layout = get_layout()
	if not layout or not mx or not my then
		return nil, false
	end
	local inside = mx >= layout.panel_x and mx <= layout.osd_w and my >= 0 and my <= layout.osd_h
	if not inside then
		return nil, false
	end
	for slot = 1, layout.rows_fit do
		local row_y = layout.list_y + (slot - 1) * (layout.row_h + layout.row_gap)
		if my >= row_y and my <= row_y + layout.row_h then
			local idx = scroll_idx + slot - 1
			if playlist[idx] then
				return slot, true
			end
		end
	end
	return nil, true
end

local function on_mouse_move()
	if not visible then
		return
	end
	local slot = slot_at_mouse()
	if slot ~= hover_slot then
		hover_slot = slot
		render()
	end
end

local function on_wheel(delta)
	if not visible then
		return
	end
	local _, inside = slot_at_mouse()
	if not inside then
		mp.command("osd-auto add volume " .. (delta < 0 and "2" or "-2"))
		return
	end
	local layout = get_layout()
	if not layout then
		return
	end
	scroll_idx = scroll_idx + delta
	clamp_scroll(layout.rows_fit)
	render()
end

local set_bindings

local function on_click()
	if not visible then
		return
	end
	local slot, inside = slot_at_mouse()
	if slot then
		local idx = scroll_idx + slot - 1
		local item = playlist[idx]
		if item then
			if item.from_dir then
				mp.commandv("loadfile", item.filename, "replace")
			else
				mp.commandv("set", "playlist-pos-1", tostring(idx))
			end
		end
	elseif not inside then
		visible = false
		set_bindings(false)
		render()
	end
end

set_bindings = function(enable)
	if enable and not mouse_bound then
		mouse_bound = true
		mp.add_forced_key_binding("ESC", "playlist-panel-close", function()
			visible = false
			set_bindings(false)
			render()
		end)
		mp.add_forced_key_binding("WHEEL_UP", "playlist-panel-wheel-up", function()
			on_wheel(-1)
		end)
		mp.add_forced_key_binding("WHEEL_DOWN", "playlist-panel-wheel-down", function()
			on_wheel(1)
		end)
		mp.add_forced_key_binding("MBTN_LEFT", "playlist-panel-click", on_click)
		mp.observe_property("mouse-pos", "native", on_mouse_move)
	elseif not enable and mouse_bound then
		mouse_bound = false
		mp.remove_key_binding("playlist-panel-close")
		mp.remove_key_binding("playlist-panel-wheel-up")
		mp.remove_key_binding("playlist-panel-wheel-down")
		mp.remove_key_binding("playlist-panel-click")
		mp.unobserve_property(on_mouse_move)
	end
end

local function toggle_panel()
	visible = not visible
	if visible then
		local cur = refresh_items()
		local layout = get_layout()
		if layout then
			scroll_idx = math.max(1, cur - math.floor(layout.rows_fit / 2))
			clamp_scroll(layout.rows_fit)
		end
		set_bindings(true)
	else
		set_bindings(false)
	end
	render()
end

mp.observe_property("user-data/mafuyu/playlist-meta", "native", function(_, val)
	if type(val) == "table" then
		mafuyu_meta = val
	else
		mafuyu_meta = {}
	end
	if visible then
		render()
	end
end)

mp.observe_property("playlist", "native", function()
	if visible then
		refresh_items()
		render()
	end
end)

mp.register_event("end-file", function(ev)
	local is_eof = ev and ev.reason == "eof"
	record_current_progress(is_eof)
end)

mp.register_event("file-loaded", function()
	if visible then
		refresh_items()
		render()
	end
end)

mp.observe_property("pause", "bool", function(_, paused)
	if paused then
		record_current_progress()
		if visible then
			render()
		end
	end
end)

mp.observe_property("osd-dimensions", "native", function()
	if visible then
		render()
	end
end)

mp.register_event("shutdown", function()
	record_current_progress()
	set_video_margin(0, 0)
	clear_overlays()
end)

local function prune_bgra_cache_async()
	if not ensure_cache_dir() then
		return
	end
	local win_dir = CACHE_DIR:gsub("/", "\\"):gsub("'", "''")
	local ps_cmd = string.format(
		"$max = %d; $files = @(Get-ChildItem -LiteralPath '%s' -Filter '*.bgra' -File -ErrorAction SilentlyContinue); "
			.. "$total = ($files | Measure-Object -Property Length -Sum).Sum; "
			.. "if ($total -le $max) { exit 0 }; "
			.. "$files | Sort-Object LastWriteTimeUtc | ForEach-Object { "
			.. "if ($total -le $max) { break }; "
			.. "$total -= $_.Length; Remove-Item -LiteralPath $_.FullName -Force -ErrorAction SilentlyContinue }",
		CACHE_MAX_BYTES,
		win_dir
	)
	mp.command_native_async({
		name = "subprocess",
		playback_only = false,
		capture_stdout = false,
		capture_stderr = false,
		args = { "powershell", "-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", ps_cmd },
	}, function() end)
end

mp.add_timeout(5, prune_bgra_cache_async)

-- Bind via input.conf to avoid colliding with autoload_toggle defaults.
mp.add_key_binding(nil, "toggle", toggle_panel)
