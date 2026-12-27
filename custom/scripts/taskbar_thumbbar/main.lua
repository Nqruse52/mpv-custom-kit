-- taskbar_thumbbar.lua
-- Windows タスクバーのサムネイルにプレイリスト移動、再生・一時停止、5秒シーク、ホイール音量調整を追加する

local ok_ffi, ffi = pcall(require, 'ffi')
if not ok_ffi then return end

ffi.cdef[[
	int thumbbar_init(intptr_t hwnd, int paused);
	int thumbbar_set_paused(int paused);
	unsigned int thumbbar_poll_command(void);
	int thumbbar_poll_wheel_steps(void);
	void thumbbar_show_volume(int volume);
	void thumbbar_cleanup(void);
]]

local dll_path = mp.get_script_directory() .. '/taskbar_thumbbar.dll'
local ok_lib, lib = pcall(ffi.load, dll_path)
if not ok_lib then
	mp.msg.warn('Failed to load taskbar_thumbbar.dll: ' .. tostring(lib))
	return
end

local CMD_PREV = 1001
local CMD_PLAY_PAUSE = 1002
local CMD_NEXT = 1003
local CMD_SEEK_BACK = 1004
local CMD_SEEK_FORWARD = 1005

local initialized = false
local retry_timer = nil
local retry_count = 0

local function try_init()
	local wid = mp.get_property_number('window-id')
	if not wid or wid <= 0 then
		return false
	end

	local paused = mp.get_property_bool('pause', false) and 1 or 0
	local hr = lib.thumbbar_init(ffi.cast('intptr_t', wid), paused)
	if hr >= 0 then
		initialized = true
		mp.msg.info('Taskbar thumbbar initialized')
		if retry_timer then
			retry_timer:kill()
			retry_timer = nil
		end
		return true
	end
	return false
end

local function schedule_init()
	if initialized or retry_timer then return end
	retry_count = 0
	retry_timer = mp.add_periodic_timer(0.15, function()
		retry_count = retry_count + 1
		if try_init() or retry_count >= 20 then
			if retry_timer then
				retry_timer:kill()
				retry_timer = nil
			end
		end
	end)
end

mp.observe_property('window-id', 'number', function(_, wid)
	if wid and wid > 0 then
		schedule_init()
	end
end)

mp.register_event('file-loaded', function()
	if not initialized then
		schedule_init()
	end
end)

mp.observe_property('pause', 'bool', function(_, val)
	if initialized then
		lib.thumbbar_set_paused(val and 1 or 0)
	end
end)

mp.add_periodic_timer(0.05, function()
	if not initialized then return end
	local cmd = lib.thumbbar_poll_command()
	if cmd == CMD_PREV then
		mp.commandv('playlist-prev')
	elseif cmd == CMD_PLAY_PAUSE then
		mp.commandv('cycle', 'pause')
	elseif cmd == CMD_NEXT then
		mp.commandv('playlist-next')
	elseif cmd == CMD_SEEK_BACK then
		mp.commandv('seek', '-5', 'relative+exact')
	elseif cmd == CMD_SEEK_FORWARD then
		mp.commandv('seek', '5', 'relative+exact')
	end

	local steps = lib.thumbbar_poll_wheel_steps()
	if steps ~= 0 then
		local cur_vol = mp.get_property_number('volume', 0)
		local vol_max = mp.get_property_number('volume-max', 150)
		local next_vol = math.max(0, math.min(vol_max, cur_vol + steps * 2))
		mp.set_property_number('volume', next_vol)
		mp.osd_message(string.format('音量: %d%%', math.floor(next_vol + 0.5)), 1.0)
		lib.thumbbar_show_volume(math.floor(next_vol + 0.5))
	end
end)

mp.register_event('shutdown', function()
	if retry_timer then
		retry_timer:kill()
		retry_timer = nil
	end
	lib.thumbbar_cleanup()
end)
