-- anime4k_shot/main.lua
-- Save 4K screenshots (WebP or 10-bit AVIF) with active GLSL shaders (e.g. Anime4K) applied,
-- using a native Rust DLL (wgpu DX12/Vulkan + libwebp / SVT-AV1) directly inside mpv.
-- Falls back to the built-in `screenshot video` when no GLSL shader is active.
-- Format selection is exposed via uosc menu and persisted in `~~/script-opts/anime4k_shot.json`.

local mp = require("mp")
local msg = require("mp.msg")
local utils = require("mp.utils")

local cfg = {
	format = "webp", -- "webp" (default) or "avif"
	webp_quality = 90, -- 1..100
	webp_compression = 2, -- 0..6
	avif_crf = 20, -- 1..63
	avif_preset = 8, -- 0..13
}

local function clamp_int(v, lo, hi, fallback)
	local n = tonumber(v)
	if not n then
		return fallback
	end
	n = math.floor(n + 0.5)
	if n < lo then
		return lo
	end
	if n > hi then
		return hi
	end
	return n
end

local function get_config_path()
	return mp.command_native({ "expand-path", "~~/script-opts/anime4k_shot.json" })
end

local function load_config()
	local path = get_config_path()
	if not path or path == "" then
		return
	end
	local f = io.open(path, "r")
	if not f then
		return
	end
	local content = f:read("*a")
	f:close()
	if not content or content == "" then
		return
	end
	local parsed = utils.parse_json(content)
	if type(parsed) ~= "table" then
		return
	end
	if parsed.format == "avif" or parsed.format == "webp" then
		cfg.format = parsed.format
	end
	cfg.webp_quality = clamp_int(parsed.webp_quality, 1, 100, cfg.webp_quality)
	cfg.webp_compression = clamp_int(parsed.webp_compression, 0, 6, cfg.webp_compression)
	cfg.avif_crf = clamp_int(parsed.avif_crf, 1, 63, cfg.avif_crf)
	cfg.avif_preset = clamp_int(parsed.avif_preset, 0, 13, cfg.avif_preset)
end

local function save_config()
	local path = get_config_path()
	if not path or path == "" then
		return false
	end
	local json_str = string.format(
		'{\n  "format": "%s",\n  "webp_quality": %d,\n  "webp_compression": %d,\n  "avif_crf": %d,\n  "avif_preset": %d\n}\n',
		cfg.format,
		cfg.webp_quality,
		cfg.webp_compression,
		cfg.avif_crf,
		cfg.avif_preset
	)
	local f, err = io.open(path, "w")
	if not f then
		msg.warn("anime4k_shot: failed to save config (" .. tostring(path) .. "): " .. tostring(err))
		return false
	end
	f:write(json_str)
	f:close()
	return true
end

local function apply_mpv_screenshot_props()
	if cfg.format == "avif" then
		mp.set_property("screenshot-format", "avif")
		mp.set_property("screenshot-avif-encoder", "libsvtav1")
		mp.set_property("screenshot-avif-opts", string.format("crf=%d,preset=%d", cfg.avif_crf, cfg.avif_preset))
		mp.set_property("screenshot-avif-pixfmt", "yuv420p10le")
		mp.set_property("screenshot-high-bit-depth", "yes")
		mp.set_property("screenshot-tag-colorspace", "yes")
	else
		mp.set_property("screenshot-format", "webp")
		mp.set_property_number("screenshot-webp-quality", cfg.webp_quality)
		mp.set_property_number("screenshot-webp-compression", cfg.webp_compression)
		mp.set_property("screenshot-webp-lossless", "no")
	end
end

local function open_format_menu()
	local menu = {
		type = "anime4k_shot_format",
		title = "Screenshot Format",
		items = {
			{
				title = "WebP (標準・汎用性高・高速)",
				hint = string.format("q=%d / comp=%d", cfg.webp_quality, cfg.webp_compression),
				value = { "script-message-to", "anime4k_shot", "set-format", "webp" },
				active = (cfg.format == "webp"),
			},
			{
				title = "AVIF (10-bit・高圧縮・軽量)",
				hint = string.format("crf=%d / preset=%d", cfg.avif_crf, cfg.avif_preset),
				value = { "script-message-to", "anime4k_shot", "set-format", "avif" },
				active = (cfg.format == "avif"),
			},
		},
	}
	local payload = utils.format_json(menu)
	if payload then
		mp.commandv("script-message-to", "uosc", "open-menu", payload)
	end
end

local function set_format(fmt)
	if fmt ~= "webp" and fmt ~= "avif" then
		return
	end
	cfg.format = fmt
	apply_mpv_screenshot_props()
	save_config()
	if fmt == "avif" then
		mp.osd_message(
			string.format("スクショ形式: AVIF (10-bit, crf=%d, preset=%d)", cfg.avif_crf, cfg.avif_preset),
			2.5
		)
	else
		mp.osd_message(
			string.format("スクショ形式: WebP (q=%d, comp=%d)", cfg.webp_quality, cfg.webp_compression),
			2.5
		)
	end
	msg.info("anime4k_shot: format changed to " .. fmt)
end

load_config()
apply_mpv_screenshot_props()

mp.register_script_message("open-format-menu", open_format_menu)
mp.register_script_message("set-format", set_format)

local ok_ffi, ffi = pcall(require, "ffi")
if not ok_ffi then
	msg.warn("anime4k_shot: LuaJIT FFI unavailable, falling back to screenshot video")
	mp.add_key_binding("s", "take-screenshot", function()
		mp.command("osd-auto screenshot video")
	end)
	return
end

ffi.cdef[[
	int anime4k_shot_submit(
		const uint8_t* pixels,
		size_t pixel_len,
		uint32_t width,
		uint32_t height,
		uint32_t stride,
		uint32_t pixel_format,
		const char* shader_list,
		uint32_t target_w,
		uint32_t target_h,
		uint32_t output_format,
		uint8_t param1,
		uint8_t param2,
		const char* output_path,
		const char* display_name
	);
	int anime4k_shot_poll(char* out_buf, size_t out_cap);
	int anime4k_shot_backend_name(char* out_buf, size_t out_cap);
	int anime4k_shot_prewarm(const char* shader_list);
	void anime4k_shot_release(void);
	void anime4k_shot_shutdown(void);
]]

local function get_dll_path()
	local script_dir = mp.get_script_directory()
	if script_dir and script_dir ~= "" then
		return utils.join_path(script_dir, "anime4k_shot.dll")
	end
	local src = debug.getinfo(1, "S").source
	if src and src:sub(1, 1) == "@" then
		local dir = src:sub(2):match("^(.*)[/\\]")
		if dir then
			return utils.join_path(dir, "anime4k_shot.dll")
		end
	end
	return mp.command_native({ "expand-path", "~~/scripts/anime4k_shot/anime4k_shot.dll" })
end

local dll_path = get_dll_path()
local ok_lib, lib = pcall(ffi.load, dll_path)
if not ok_lib then
	msg.warn("anime4k_shot: failed to load DLL (" .. tostring(dll_path) .. "): " .. tostring(lib))
	mp.add_key_binding("s", "take-screenshot", function()
		mp.command("osd-auto screenshot video")
	end)
	return
end

local POLL_BUF_SIZE = 1024
local poll_buf = ffi.new("char[?]", POLL_BUF_SIZE)
local pending_jobs = 0
local poll_timer = nil

local function sanitize_name(name)
	local s = tostring(name or "mpv-shot")
	s = s:gsub('[\\/:*?"<>|%%]', "_")
	s = s:gsub("^%s+", ""):gsub("%s+$", "")
	if #s > 120 then
		s = s:sub(1, 120)
	end
	if s == "" then
		s = "mpv-shot"
	end
	return s
end

local function format_timestamp(sec)
	sec = math.max(0, tonumber(sec) or 0)
	local total = math.floor(sec)
	local h = math.floor(total / 3600)
	local m = math.floor((total % 3600) / 60)
	local s = total % 60
	return string.format("%02d-%02d-%02d", h, m, s)
end

local function get_base_name()
	local path = mp.get_property("path") or ""
	if path:match("^https?://") or path:match("^edl://") then
		return sanitize_name(mp.get_property("media-title") or "stream")
	end
	local fn = mp.get_property("filename/no-ext")
	if fn and fn ~= "" then
		return sanitize_name(fn)
	end
	return sanitize_name(mp.get_property("media-title") or "mpv-shot")
end

local function get_screenshot_dir()
	local dir = mp.get_property("screenshot-directory")
	if not dir or dir == "" then
		dir = mp.get_property("screenshot-dir")
	end
	if not dir or dir == "" then
		dir = mp.get_property("working-directory") or "."
	end
	local expanded = mp.command_native({ "expand-path", dir })
	if expanded and expanded ~= "" then
		return expanded
	end
	return dir
end

local function expand_shader_list(raw)
	if not raw or raw == "" then
		return ""
	end
	local parts = {}
	for entry in raw:gmatch("[^;]+") do
		local trimmed = entry:gsub("^%s+", ""):gsub("%s+$", "")
		if trimmed ~= "" then
			local expanded = mp.command_native({ "expand-path", trimmed })
			parts[#parts + 1] = (expanded and expanded ~= "") and expanded or trimmed
		end
	end
	return table.concat(parts, ";")
end

local reserved_paths = {}

local function unique_output_path(dir, stem, ext)
	for i = 1, 999 do
		local name = string.format("%s_%02d.%s", stem, i, ext)
		local full = utils.join_path(dir, name)
		if not reserved_paths[full] and not utils.file_info(full) then
			reserved_paths[full] = true
			return full, name
		end
	end
	local fallback_name = string.format("%s_%d.%s", stem, os.time(), ext)
	local full = utils.join_path(dir, fallback_name)
	reserved_paths[full] = true
	return full, fallback_name
end

local function stop_poll()
	if poll_timer then
		poll_timer:kill()
		poll_timer = nil
	end
end

local function poll_notifications()
	while true do
		local rc = lib.anime4k_shot_poll(poll_buf, POLL_BUF_SIZE)
		if rc == 0 then
			break
		end
		local text = ffi.string(poll_buf)
		if pending_jobs > 0 then
			pending_jobs = pending_jobs - 1
		end
		if rc > 0 then
			msg.info("anime4k_shot: saved " .. text)
		else
			msg.error("anime4k_shot error: " .. text)
			mp.osd_message("Screenshot (Anime4K) failed: " .. text, 4)
		end
	end
	if pending_jobs <= 0 then
		pending_jobs = 0
		reserved_paths = {}
		stop_poll()
	end
end

local function ensure_poll()
	if not poll_timer then
		poll_timer = mp.add_periodic_timer(0.05, poll_notifications)
	end
end

local function take_shader_screenshot()
	local shaders_raw = mp.get_property("glsl-shaders", "")
	if not shaders_raw or shaders_raw == "" then
		mp.command("osd-auto screenshot video")
		return
	end

	local shaders = expand_shader_list(shaders_raw)
	if shaders == "" then
		mp.command("osd-auto screenshot video")
		return
	end

	local raw = mp.command_native({ "screenshot-raw", "video" })
	if not raw or not raw.data or not raw.w or not raw.h or not raw.stride then
		msg.warn("anime4k_shot: screenshot-raw failed, falling back to screenshot video")
		mp.command("osd-auto screenshot video")
		return
	end

	local fmt = tostring(raw.format or "bgr0"):lower()
	local pixel_fmt = 0
	if fmt == "bgr0" or fmt == "bgra" then
		pixel_fmt = 0
	elseif fmt == "rgba" or fmt == "rgb0" then
		pixel_fmt = 1
	else
		msg.warn("anime4k_shot: unsupported raw format '" .. fmt .. "', falling back")
		mp.command("osd-auto screenshot video")
		return
	end

	local pos = mp.get_property_number("time-pos", 0) or 0
	local out_dir = get_screenshot_dir()
	local stem = string.format("%s_%s", get_base_name(), format_timestamp(pos))

	local ext, out_fmt, p1, p2
	if cfg.format == "avif" then
		ext = "avif"
		out_fmt = 0
		p1 = cfg.avif_crf
		p2 = cfg.avif_preset
	else
		ext = "webp"
		out_fmt = 1
		p1 = cfg.webp_quality
		p2 = cfg.webp_compression
	end

	local final_path, final_name = unique_output_path(out_dir, stem, ext)

	local rc = lib.anime4k_shot_submit(
		ffi.cast("const uint8_t*", raw.data),
		#raw.data,
		math.floor(raw.w),
		math.floor(raw.h),
		math.floor(raw.stride),
		pixel_fmt,
		shaders,
		0,
		0,
		out_fmt,
		p1,
		p2,
		final_path,
		final_name
	)

	if rc ~= 1 then
		reserved_paths[final_path] = nil
		msg.error("anime4k_shot: submit failed, falling back to screenshot video")
		mp.command("osd-auto screenshot video")
		return
	end

	pending_jobs = pending_jobs + 1
	mp.osd_message("Screenshot (Anime4K): '" .. final_name .. "'", 2)
	ensure_poll()
end

mp.observe_property("glsl-shaders", "string", function(_, val)
	if not val or val == "" then
		pcall(function()
			lib.anime4k_shot_release()
		end)
	else
		local shaders = expand_shader_list(val)
		if shaders ~= "" then
			pcall(function()
				lib.anime4k_shot_prewarm(shaders)
			end)
		end
	end
end)

mp.register_event("shutdown", function()
	stop_poll()
	pcall(function()
		lib.anime4k_shot_shutdown()
	end)
end)

mp.add_key_binding("s", "take-screenshot", take_shader_screenshot)
