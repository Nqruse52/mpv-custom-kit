local Element = require('elements/Element')
local Button = require('elements/Button')

-- ASS BGR形式の色（赤系: "5555FF" / 青系にしたい場合は "FFCC33" 等）
local ANIME4K_ACTIVE_COLOR = '5555FF'

---@class RightButtons : Element
local RightButtons = class(Element)

function RightButtons:new() return Class.new(self) --[[@as RightButtons]] end
function RightButtons:init()
	Element.init(self, 'right_buttons', {render_order = 8})

	self.anime4k_btn = Button:new('right_btn_anime4k', {
		render_order = self.render_order,
		icon = 'auto_awesome',
		tooltip = 'Anime4K: OFF',
		on_click = function() mp.command('script-binding anime4k_toggle/toggle_anime4k') end,
	})

	-- Anime4Kボタンのみ範囲判定をなくし、マウス移動で表示・1秒後に自動消去（ボタン上ホバー中は維持）
	self.anime4k_mouse_visibility = 0
	self._anime4k_hide_timer = mp.add_timeout(1, function()
		self.anime4k_mouse_visibility = 0
		request_render()
	end)
	self._anime4k_hide_timer:kill()

	local right_buttons = self
	function self.anime4k_btn:get_visibility()
		if not right_buttons.enabled then return 0 end
		local min_order = (Elements.curtain.opacity > 0 and not self.ignores_curtain) and Elements.curtain.render_order or 0
		if self.render_order < min_order then return 0 end
		local hovered = self.proximity_raw <= 0 and 1 or 0
		return math.max(hovered, right_buttons.anime4k_mouse_visibility)
	end

	self._anime4k_move_disposer = cursor:on('move', function()
		self.anime4k_mouse_visibility = 1
		self._anime4k_hide_timer:kill()
		self._anime4k_hide_timer:resume()
		request_render()
	end)

	self.screenshot_btn = Button:new('right_btn_screenshot', {
		anchor_id = 'right_buttons',
		render_order = self.render_order,
		icon = 'photo_camera',
		tooltip = 'スクリーンショット',
		on_click = function() mp.command('screenshot video') end,
	})

	self.sub_btn = Button:new('right_btn_sub_visibility', {
		anchor_id = 'right_buttons',
		render_order = self.render_order,
		icon = 'subtitles',
		tooltip = '字幕: 表示/非表示',
		on_click = function() mp.command('cycle sub-visibility') end,
	})

	self.ontop_btn = Button:new('right_btn_ontop', {
		anchor_id = 'right_buttons',
		render_order = self.render_order,
		icon = 'push_pin',
		tooltip = '最前面に固定: OFF',
		on_click = function() mp.command('cycle ontop') end,
	})

	self.scale_06_btn = Button:new('right_btn_window_scale_06', {
		anchor_id = 'right_buttons',
		render_order = self.render_order,
		icon = 'aspect_ratio',
		badge = '0.6',
		tooltip = 'ウィンドウサイズ: 0.6倍',
		on_click = function() mp.command('set fullscreen no; set window-maximized no; set window-scale 0.6') end,
	})

	self.scale_btn = Button:new('right_btn_window_scale', {
		anchor_id = 'right_buttons',
		render_order = self.render_order,
		icon = 'aspect_ratio',
		badge = '0.7',
		tooltip = 'ウィンドウサイズ: 0.7倍',
		on_click = function() mp.command('set fullscreen no; set window-maximized no; set window-scale 0.7') end,
	})

	self.autoload_btn = Button:new('right_btn_autoload', {
		anchor_id = 'right_buttons',
		render_order = self.render_order,
		icon = 'repeat_one',
		tooltip = 'フォルダ連続再生: OFF / ループON',
		on_click = function() mp.command('script-binding autoload_toggle/toggle_autoload') end,
	})

	self:update_anime4k_state()
	self:update_sub_state()
	self:update_ontop_state()
	self:update_autoload_state()
	self:update_dimensions()

	mp.observe_property('glsl-shaders', 'string', function(_, val)
		self:update_anime4k_state(val)
	end)
	mp.observe_property('sub-visibility', 'bool', function(_, val)
		self:update_sub_state(val)
	end)
	mp.observe_property('ontop', 'bool', function(_, val)
		self:update_ontop_state(val)
	end)
	mp.observe_property('loop-file', 'string', function(_, val)
		self:update_autoload_state(val)
	end)
end

function RightButtons:destroy()
	if self._anime4k_hide_timer then self._anime4k_hide_timer:kill() end
	if self._anime4k_move_disposer then self._anime4k_move_disposer() end
	self.anime4k_btn:destroy()
	self.screenshot_btn:destroy()
	self.sub_btn:destroy()
	self.ontop_btn:destroy()
	self.scale_06_btn:destroy()
	self.scale_btn:destroy()
	self.autoload_btn:destroy()
	Element.destroy(self)
end

function RightButtons:update_anime4k_state(shaders)
	local current = shaders or mp.get_property('glsl-shaders', '')
	local is_on = current ~= '' and current:find('Anime4K') ~= nil
	self.anime4k_btn.foreground = is_on and ANIME4K_ACTIVE_COLOR or fg
	self.anime4k_btn.tooltip = is_on and 'Anime4K: ON (クリックでOFF)' or 'Anime4K: OFF (クリックでON)'
	request_render()
end

function RightButtons:update_sub_state(visible)
	if visible == nil then
		visible = mp.get_property_bool('sub-visibility', true)
	end
	self.sub_btn.icon = visible and 'subtitles' or 'subtitles_off'
	self.sub_btn.tooltip = visible and '字幕: 表示中 (クリックで非表示)' or '字幕: 非表示 (クリックで表示)'
	request_render()
end

function RightButtons:update_ontop_state(ontop)
	if ontop == nil then
		ontop = mp.get_property_bool('ontop', false)
	end
	self.ontop_btn.active = ontop
	self.ontop_btn.tooltip = ontop and '最前面に固定: ON (クリックで解除)' or '最前面に固定: OFF (クリックで固定)'
	request_render()
end

function RightButtons:update_autoload_state(loop_file)
	local current_loop = loop_file or mp.get_property('loop-file', 'inf')
	local is_autoload = options.autoload and current_loop ~= 'inf'
	self.autoload_btn.active = is_autoload
	self.autoload_btn.icon = is_autoload and 'repeat' or 'repeat_one'
	self.autoload_btn.tooltip = is_autoload
		and 'フォルダ連続再生: ON (クリックでループに戻す)'
		or 'フォルダ連続再生: OFF / ループON (クリックで連続再生)'
	request_render()
end

function RightButtons:update_dimensions()
	local size = round(options.controls_size * 1.10 * state.scale)
	local gap = round(6 * state.scale)
	local margin = round(10 * state.scale)

	local min_y = Elements:v('controls', 'by')
		or Elements:v('window_border', 'size', 0)
	local max_y = (Elements:v('timeline', 'enabled') and Elements:v('timeline', 'ay'))
		or (Elements:v('top_bar', 'enabled') and Elements:v('top_bar', 'ay'))
		or display.height - Elements:v('window_border', 'size', 0)
	local available_height = max_y - min_y
	local total_height = size * 7 + gap * 6

	self.enabled = available_height > total_height + 20
	self.anime4k_btn.enabled = self.enabled
	self.screenshot_btn.enabled = self.enabled
	self.sub_btn.enabled = self.enabled
	self.ontop_btn.enabled = self.enabled
	self.scale_06_btn.enabled = self.enabled
	self.scale_btn.enabled = self.enabled
	self.autoload_btn.enabled = self.enabled
	if not self.enabled then return end

	-- 右側の Volume スライダーが有効な場合はそのすぐ左隣、なければ右端に配置
	local vol_enabled = Elements:v('volume', 'enabled')
	local right_edge = (vol_enabled and Elements:v('volume', 'ax'))
		or (display.width - Elements:v('window_border', 'size', 0))
	local ax = round(right_edge - margin - size)
	local ay = round(min_y + (available_height - total_height) / 2)
	local bx = ax + size
	local by = ay + total_height

	self:set_coordinates(ax, ay, bx, by)
	self.anime4k_btn:set_coordinates(ax, ay, bx, ay + size)
	self.screenshot_btn:set_coordinates(ax, ay + size + gap, bx, ay + size * 2 + gap)
	self.sub_btn:set_coordinates(ax, ay + size * 2 + gap * 2, bx, ay + size * 3 + gap * 2)
	self.ontop_btn:set_coordinates(ax, ay + size * 3 + gap * 3, bx, ay + size * 4 + gap * 3)
	self.scale_06_btn:set_coordinates(ax, ay + size * 4 + gap * 4, bx, ay + size * 5 + gap * 4)
	self.scale_btn:set_coordinates(ax, ay + size * 5 + gap * 5, bx, ay + size * 6 + gap * 5)
	self.autoload_btn:set_coordinates(ax, ay + size * 6 + gap * 6, bx, by)
	self.proximity_in = round(display.width * 0.02)
	self.proximity_out = round(display.width * 0.05)
end

function RightButtons:on_display() self:update_dimensions() end
function RightButtons:on_prop_border() self:update_dimensions() end
function RightButtons:on_prop_title_bar() self:update_dimensions() end
function RightButtons:on_controls_reflow() self:update_dimensions() end
function RightButtons:on_options()
	self:update_autoload_state()
	self:update_dimensions()
end

function RightButtons:render()
	-- 個々のボタンは Button 要素側で描画・クリック処理される
end

return RightButtons
