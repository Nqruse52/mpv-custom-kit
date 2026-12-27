local Element = require('elements/Element')
local Button = require('elements/Button')

local ok_ffi, ffi = pcall(require, 'ffi')
local user32, kernel32, dwmapi
local SWP_NOZORDER = 0x0004
local SWP_NOACTIVATE = 0x0010
local SWP_SHOWWINDOW = 0x0040
local DWMWA_EXTENDED_FRAME_BOUNDS = 9

if ok_ffi then
	pcall(function()
		ffi.cdef[[
			typedef int BOOL;
			typedef unsigned long DWORD;
			typedef long HRESULT;
			typedef long LONG;
			typedef void* HWND;
			typedef intptr_t LPARAM;
			typedef struct { LONG left; LONG top; LONG right; LONG bottom; } RECT;
			typedef BOOL (__stdcall *WNDENUMPROC)(HWND hwnd, LPARAM lParam);

			DWORD GetCurrentProcessId(void);
			BOOL EnumWindows(WNDENUMPROC lpEnumFunc, LPARAM lParam);
			DWORD GetWindowThreadProcessId(HWND hWnd, DWORD* lpdwProcessId);
			BOOL IsWindowVisible(HWND hWnd);
			BOOL GetWindowRect(HWND hWnd, RECT* lpRect);
			BOOL SetWindowPos(HWND hWnd, HWND hWndInsertAfter, int X, int Y, int cx, int cy, unsigned int uFlags);
			HRESULT DwmGetWindowAttribute(HWND hwnd, DWORD dwAttribute, void* pvAttribute, DWORD cbAttribute);
		]]
		kernel32 = ffi.load('kernel32')
		user32 = ffi.load('user32')
		pcall(function() dwmapi = ffi.load('dwmapi') end)
	end)
end

local function load_presets()
	local path = mp.command_native({'expand-path', '~~/local-window-presets.json'})
	if not path or path == '' then return {} end
	local f = io.open(path, 'r')
	if not f then return {} end
	local raw = f:read('*a')
	f:close()
	local ok, data = pcall(utils.parse_json, raw)
	if not ok or type(data) ~= 'table' then return {} end
	local list = type(data.presets) == 'table' and data.presets or data
	local result = {}
	for i, p in ipairs(list) do
		if type(p) == 'table' and type(p.x) == 'number' and type(p.y) == 'number'
			and type(p.width) == 'number' and type(p.height) == 'number' then
			result[#result + 1] = {
				id = tostring(p.id or ('preset_' .. i)),
				badge = tostring(p.badge or i),
				icon = tostring(p.icon or 'crop_square'),
				tooltip = tostring(p.tooltip or p.name or ('Preset ' .. i)),
				x = p.x,
				y = p.y,
				width = p.width,
				height = p.height,
				fullscreen = p.fullscreen == true,
				ontop = p.ontop == true,
				borderless = p.borderless == true,
			}
		end
	end
	return result
end

local PRESETS = load_presets()

local enum_state = { target_pid = 0, found = nil }
local enum_cb = nil
if ok_ffi and user32 then
	enum_cb = ffi.cast('WNDENUMPROC', function(hwnd, _)
		local pid_buf = ffi.new('DWORD[1]')
		user32.GetWindowThreadProcessId(hwnd, pid_buf)
		if pid_buf[0] == enum_state.target_pid and user32.IsWindowVisible(hwnd) ~= 0 then
			enum_state.found = hwnd
			return 0
		end
		return 1
	end)
end

local function find_mpv_hwnd()
	if not (ok_ffi and user32 and kernel32) then return nil end
	local wid = mp.get_property_number('window-id')
	if wid and wid > 0 then
		return ffi.cast('HWND', ffi.cast('uintptr_t', wid))
	end
	if not enum_cb then return nil end
	enum_state.target_pid = kernel32.GetCurrentProcessId()
	enum_state.found = nil
	user32.EnumWindows(enum_cb, 0)
	return enum_state.found
end

local function set_window_visible_rect(hwnd, x, y, w, h)
	if not (hwnd and user32) then return end
	local win_rect = ffi.new('RECT')
	local vis_rect = ffi.new('RECT')
	local pad_l, pad_t, pad_r, pad_b = 0, 0, 0, 0

	local got_win = user32.GetWindowRect(hwnd, win_rect) ~= 0
	local got_vis = dwmapi and dwmapi.DwmGetWindowAttribute(
		hwnd,
		DWMWA_EXTENDED_FRAME_BOUNDS,
		vis_rect,
		ffi.sizeof('RECT')
	) == 0

	if got_win and got_vis and vis_rect.right > vis_rect.left and vis_rect.bottom > vis_rect.top then
		pad_l = tonumber(vis_rect.left - win_rect.left) or 0
		pad_t = tonumber(vis_rect.top - win_rect.top) or 0
		pad_r = tonumber(win_rect.right - vis_rect.right) or 0
		pad_b = tonumber(win_rect.bottom - vis_rect.bottom) or 0
	end

	local target_w = math.max(240, w + pad_l + pad_r)
	local target_h = math.max(160, h + pad_t + pad_b)
	local flags = SWP_NOZORDER + SWP_NOACTIVATE + SWP_SHOWWINDOW
	user32.SetWindowPos(hwnd, nil, x - pad_l, y - pad_t, target_w, target_h, flags)
end

local active_timers = {}
local function clear_preset_timers()
	for _, t in ipairs(active_timers) do t:kill() end
	active_timers = {}
end

local DEFAULT_WINDOW_SCALE = 0.7
local is_applying_preset = false
local was_fullscreen_observed = mp.get_property_bool('fullscreen', false)
local fullscreen_preset_active = false

local function apply_preset(preset)
	clear_preset_timers()
	is_applying_preset = true
	fullscreen_preset_active = preset.fullscreen and true or false

	local was_fs = mp.get_property_bool('fullscreen', false)
	if was_fs then
		mp.set_property_bool('fullscreen', false)
	end
	mp.set_property_bool('window-maximized', false)
	if mp.get_property_bool('border', false) then
		mp.set_property_bool('border', false)
	end
	mp.set_property_bool('ontop', preset.ontop)
	if not preset.fullscreen then
		mp.set_property_bool('keepaspect-window', false)
	end

	local delay_move = was_fs and 0.08 or 0.03
	table.insert(active_timers, mp.add_timeout(delay_move, function()
		local hwnd = find_mpv_hwnd()
		if hwnd then
			set_window_visible_rect(hwnd, preset.x, preset.y, preset.width, preset.height)
		end

		if preset.fullscreen then
			table.insert(active_timers, mp.add_timeout(0.09, function()
				mp.set_property_bool('fullscreen', true)
				table.insert(active_timers, mp.add_timeout(0.15, function()
					is_applying_preset = false
				end))
			end))
		else
			for _, d in ipairs({0.18, 0.42}) do
				table.insert(active_timers, mp.add_timeout(d, function()
					local h = find_mpv_hwnd()
					if h then
						set_window_visible_rect(h, preset.x, preset.y, preset.width, preset.height)
					end
					if d == 0.42 then
						is_applying_preset = false
					end
				end))
			end
		end
	end))
end

local function on_fullscreen_change(_, is_fs)
	if is_fs == nil then return end
	if was_fullscreen_observed and not is_fs and not is_applying_preset and fullscreen_preset_active then
		fullscreen_preset_active = false
		table.insert(active_timers, mp.add_timeout(0.05, function()
			if mp.get_property_bool('fullscreen', false) then return end
			mp.set_property_bool('window-maximized', false)
			mp.set_property_bool('keepaspect-window', true)
			mp.set_property_number('window-scale', DEFAULT_WINDOW_SCALE)
		end))
	end
	was_fullscreen_observed = is_fs
end

---@class LeftButtons : Element
local LeftButtons = class(Element)

function LeftButtons:new() return Class.new(self) --[[@as LeftButtons]] end
function LeftButtons:init()
	Element.init(self, 'left_buttons', {render_order = 8})

	self.buttons = {}
	for _, preset in ipairs(PRESETS) do
		local p = preset
		local btn = Button:new('left_btn_' .. p.id, {
			anchor_id = 'left_buttons',
			render_order = self.render_order,
			icon = p.icon,
			badge = p.badge,
			tooltip = p.tooltip,
			on_click = function() apply_preset(p) end,
		})
		self.buttons[#self.buttons + 1] = btn
	end

	self:update_dimensions()
	mp.observe_property('fullscreen', 'bool', on_fullscreen_change)
end

function LeftButtons:destroy()
	clear_preset_timers()
	mp.unobserve_property(on_fullscreen_change)
	for _, btn in ipairs(self.buttons) do btn:destroy() end
	Element.destroy(self)
end

function LeftButtons:update_dimensions()
	if not options.left_buttons_enabled or #self.buttons == 0 then
		self.enabled = false
		for _, btn in ipairs(self.buttons) do btn.enabled = false end
		return
	end

	local size = round(options.controls_size * 1.10 * state.scale)
	local gap = round(6 * state.scale)
	local margin = round(10 * state.scale)

	local min_y = Elements:v('controls', 'by')
		or Elements:v('window_border', 'size', 0)
	local max_y = (Elements:v('timeline', 'enabled') and Elements:v('timeline', 'ay'))
		or (Elements:v('top_bar', 'enabled') and Elements:v('top_bar', 'ay'))
		or display.height - Elements:v('window_border', 'size', 0)
	local available_height = max_y - min_y
	local count = #self.buttons
	local total_height = size * count + gap * (count - 1)

	self.enabled = available_height > total_height + 20
	for _, btn in ipairs(self.buttons) do btn.enabled = self.enabled end
	if not self.enabled then return end

	local left_edge = Elements:v('window_border', 'size', 0)
	local ax = round(left_edge + margin)
	local ay = round(min_y + (available_height - total_height) / 2)
	local bx = ax + size
	local by = ay + total_height

	self:set_coordinates(ax, ay, bx, by)
	for i, btn in ipairs(self.buttons) do
		local btn_ay = ay + (i - 1) * (size + gap)
		btn:set_coordinates(ax, btn_ay, bx, btn_ay + size)
	end

	self.proximity_in = round(display.width * 0.02)
	self.proximity_out = round(display.width * 0.05)
end

function LeftButtons:on_display() self:update_dimensions() end
function LeftButtons:on_prop_border() self:update_dimensions() end
function LeftButtons:on_prop_title_bar() self:update_dimensions() end
function LeftButtons:on_controls_reflow() self:update_dimensions() end
function LeftButtons:on_options() self:update_dimensions() end

function LeftButtons:render()
	-- 個々のボタンは Button 要素側で描画・クリック処理される
end

mp.register_script_message('apply-left-preset', function(index_str)
	if not options.left_buttons_enabled then return end
	local idx = tonumber(index_str)
	local preset = idx and PRESETS[idx]
	if preset then
		apply_preset(preset)
	end
end)

return LeftButtons
