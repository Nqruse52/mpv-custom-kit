-- ============================================
-- 単体ループ / フォルダ連続再生 (autoload) 切り替えスクリプト
-- ============================================

local function is_autoload_enabled()
	local script_opts = mp.get_property_native("script-opts", {})
	return script_opts["uosc-autoload"] == "yes"
end

-- p / P キー、または右側ボタンから呼び出されるトグル処理
function toggle_autoload()
	local loop_file = mp.get_property("loop-file", "inf")
	local autoload = is_autoload_enabled()

	if loop_file == "inf" or not autoload then
		-- 連続再生モード ON（単体ループを解除し、同階層フォルダの次ファイルを自動再生）
		mp.set_property("loop-file", "no")
		mp.commandv("change-list", "script-opts", "append", "uosc-autoload=yes")
		mp.osd_message("フォルダ連続再生: ON (ループOFF)", 2)
	else
		-- 通常モードに戻す（単体ループ ON・連続再生 OFF）
		mp.set_property("loop-file", "inf")
		mp.commandv("change-list", "script-opts", "append", "uosc-autoload=no")
		mp.set_property("keep-open-pause", "yes")
		mp.osd_message("フォルダ連続再生: OFF (ループON)", 2)
	end
end

mp.add_key_binding("p", "toggle_autoload", toggle_autoload)
mp.add_key_binding("P", "toggle_autoload_upper", toggle_autoload)
