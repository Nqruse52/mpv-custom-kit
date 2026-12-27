local Element = require('elements/Element')
local Button = require('elements/Button')

---@class BottomLeftButtons : Element
local BottomLeftButtons = class(Element)

function BottomLeftButtons:new() return Class.new(self) --[[@as BottomLeftButtons]] end
function BottomLeftButtons:init()
	Element.init(self, 'bottom_left_buttons', {render_order = 8})

	self.restart_btn = Button:new('bottom_left_btn_restart', {
		anchor_id = 'bottom_left_buttons',
		render_order = self.render_order,
		icon = 'first_page',
		tooltip = '最初に戻る',
		on_click = function() mp.commandv('seek', 0, 'absolute') end,
	})

	self.back_btn = Button:new('bottom_left_btn_seek_back', {
		anchor_id = 'bottom_left_buttons',
		render_order = self.render_order,
		icon = 'replay_5',
		tooltip = '5秒戻す',
		on_click = function() mp.command('seek -5') end,
	})

	self.forward_btn = Button:new('bottom_left_btn_seek_forward', {
		anchor_id = 'bottom_left_buttons',
		render_order = self.render_order,
		icon = 'forward_5',
		tooltip = '5秒送る',
		on_click = function() mp.command('seek 5') end,
	})

	self.next_btn = Button:new('bottom_left_btn_next', {
		anchor_id = 'bottom_left_buttons',
		render_order = self.render_order,
		icon = 'last_page',
		tooltip = '次の動画',
		on_click = function() mp.command('script-binding uosc/next') end,
	})

	self.buttons = {self.restart_btn, self.back_btn, self.forward_btn}
	if options.bottom_left_next then
		self.buttons[#self.buttons + 1] = self.next_btn
	end
	self:update_dimensions()
end

function BottomLeftButtons:destroy()
	for _, btn in ipairs({self.restart_btn, self.back_btn, self.forward_btn, self.next_btn}) do
		if btn then btn:destroy() end
	end
	Element.destroy(self)
end

function BottomLeftButtons:update_dimensions()
	self.buttons = {self.restart_btn, self.back_btn, self.forward_btn}
	if options.bottom_left_next then
		self.buttons[#self.buttons + 1] = self.next_btn
	end
	self.next_btn.enabled = false

	local window_border = Elements:v('window_border', 'size', 0)
	local scale_ratio = options.bottom_left_scale or 1.25
	local size = round(options.controls_size * scale_ratio * state.scale)
	local margin_x = round(10 * state.scale)
	local margin_y = round(8 * state.scale)
	local total_width = size * #self.buttons

	local bottom_edge = (Elements:v('timeline', 'enabled') and Elements:v('timeline', 'ay'))
		or (Elements:v('top_bar', 'enabled') and Elements:v('top_bar', 'ay'))
		or (display.height - window_border)
	local top_edge = Elements:v('controls', 'by') or window_border

	self.enabled = (bottom_edge - top_edge) > size + margin_y * 2
		and (display.width - window_border * 2) > total_width + margin_x * 2
	for _, btn in ipairs(self.buttons) do btn.enabled = self.enabled end
	if not self.enabled then return end

	local ax = round(window_border + margin_x)
	local by = round(bottom_edge - margin_y)
	local ay = by - size
	local bx = ax + total_width

	self:set_coordinates(ax, ay, bx, by)
	for i, btn in ipairs(self.buttons) do
		local btn_ax = ax + (i - 1) * size
		btn:set_coordinates(btn_ax, ay, btn_ax + size, by)
	end
	self.proximity_in = round(3 * state.scale)
	self.proximity_out = round(25 * state.scale)
end

function BottomLeftButtons:on_display() self:update_dimensions() end
function BottomLeftButtons:on_prop_border() self:update_dimensions() end
function BottomLeftButtons:on_prop_title_bar() self:update_dimensions() end
function BottomLeftButtons:on_controls_reflow() self:update_dimensions() end
function BottomLeftButtons:on_options() self:update_dimensions() end

function BottomLeftButtons:render()
	local visibility = self:get_visibility()
	if visibility <= 0 then return end

	local ass = assdraw.ass_new()
	for _, btn in ipairs(self.buttons) do
		if btn.enabled then
			ass:rect(btn.ax, btn.ay, btn.bx, btn.by, {
				color = bg,
				radius = state.radius,
				opacity = visibility * 0.25,
				border = 1,
				border_color = fg,
			})
		end
	end
	return ass
end

return BottomLeftButtons
