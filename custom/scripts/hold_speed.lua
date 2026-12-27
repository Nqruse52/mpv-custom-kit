-- hold_speed.lua
-- Spaceキーおよび左クリック長押しで再生速度を2倍にするスクリプト
--   Spaceキー短押し: 一時停止/再生のトグル（デフォルト動作を維持）
--   左クリック短押し: 何もしない（ダブルクリック全画面化などと競合しない）
--   長押し: 再生速度を2倍に（離すと元に戻る）
--           一時停止中でも長押しすると再生して2倍速になる

local fast_speed = 2.0
local saved_speed = 1.0
local was_paused = false
local is_holding = false
local active_key = nil
local hold_timer = nil

local function activate_fast_speed()
    if not is_holding then
        is_holding = true
        was_paused = mp.get_property_bool("pause")
        if was_paused then
            mp.set_property_bool("pause", false)
        end
        mp.set_property_number("speed", fast_speed)
        mp.osd_message("⏩ 2x Speed")
    end
end

local function deactivate_fast_speed()
    if is_holding then
        mp.set_property_number("speed", saved_speed)
        if was_paused then
            mp.set_property_bool("pause", true)
        end
        mp.osd_message("▶ Normal Speed")
        is_holding = false
    end
end

local function handle_key(key_name, is_space)
    return function(e)
        if e.event == "down" then
            if not active_key then
                active_key = key_name
                saved_speed = mp.get_property_number("speed")
                -- 300ms(0.3秒)長押しで倍速判定
                hold_timer = mp.add_timeout(0.3, activate_fast_speed)
            end
        elseif e.event == "up" then
            if active_key == key_name then
                if hold_timer then
                    hold_timer:kill()
                    hold_timer = nil
                end
                
                if is_holding then
                    deactivate_fast_speed()
                else
                    -- 長押しにならなかった（短押しだった）場合
                    if is_space then
                        mp.commandv("cycle", "pause")
                    end
                end
                active_key = nil
            end
        end
    end
end

mp.add_forced_key_binding("SPACE", "hold-speed-space", handle_key("SPACE", true), {complex = true})
mp.add_forced_key_binding("MBTN_LEFT", "hold-speed-mouse", handle_key("MBTN_LEFT", false), {complex = true})
