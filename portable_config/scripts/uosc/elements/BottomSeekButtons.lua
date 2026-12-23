local Element = require('elements/Element')
local Button = require('elements/Button')

---@class BottomSeekButtons : Element
local BottomSeekButtons = class(Element)

function BottomSeekButtons:new() return Class.new(self) --[[@as BottomSeekButtons]] end
function BottomSeekButtons:init()
	Element.init(self, 'bottom_seek_buttons', {render_order = 8})

	self.back_btn = Button:new('bottom_btn_seek_back', {
		anchor_id = 'bottom_seek_buttons',
		render_order = self.render_order,
		icon = 'replay_5',
		tooltip = '5秒戻す',
		on_click = function() mp.command('seek -5') end,
	})

	self.forward_btn = Button:new('bottom_btn_seek_forward', {
		anchor_id = 'bottom_seek_buttons',
		render_order = self.render_order,
		icon = 'forward_5',
		tooltip = '5秒送る',
		on_click = function() mp.command('seek 5') end,
	})

	self:update_dimensions()
end

function BottomSeekButtons:destroy()
	self.back_btn:destroy()
	self.forward_btn:destroy()
	Element.destroy(self)
end

function BottomSeekButtons:update_dimensions()
	local size = round(options.controls_size * 1.52 * state.scale)
	local gap = round(8 * state.scale)
	local margin = round(6 * state.scale)
	local total_width = size * 2 + gap

	local bottom_edge = Elements:v('timeline', 'enabled') and Elements:v('timeline', 'ay')
		or (Elements:v('top_bar', 'enabled') and Elements:v('top_bar', 'ay'))
		or (display.height - Elements:v('window_border', 'size', 0))
	local top_edge = Elements:v('controls', 'by')
		or Elements:v('window_border', 'size', 0)

	self.enabled = (bottom_edge - top_edge) > size + margin * 2
	self.back_btn.enabled = self.enabled
	self.forward_btn.enabled = self.enabled
	if not self.enabled then return end

	local ax = round((display.width - total_width) / 2)
	local by = round(bottom_edge - margin - display.height * 0.03)
	local ay = by - size
	local bx = ax + total_width

	self:set_coordinates(ax, ay, bx, by)
	self.back_btn:set_coordinates(ax, ay, ax + size, by)
	self.forward_btn:set_coordinates(ax + size + gap, ay, bx, by)
	self.proximity_in = round(3 * state.scale)
	self.proximity_out = round(25 * state.scale)
end

function BottomSeekButtons:on_display() self:update_dimensions() end
function BottomSeekButtons:on_prop_border() self:update_dimensions() end
function BottomSeekButtons:on_prop_title_bar() self:update_dimensions() end
function BottomSeekButtons:on_controls_reflow() self:update_dimensions() end
function BottomSeekButtons:on_options() self:update_dimensions() end

function BottomSeekButtons:render()
	-- 個々のボタンは Button 要素側で描画・クリック処理される
end

return BottomSeekButtons
