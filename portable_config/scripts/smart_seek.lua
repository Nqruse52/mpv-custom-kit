-- smart_seek.lua
-- 再生状態に応じてシーク動作を変更するスクリプト

local function smart_seek_left()
    local pause = mp.get_property_native("pause")
    if pause then
        -- 一時停止中は1フレーム戻る
        mp.commandv("frame-back-step")
    else
        -- 再生中は5秒戻る
        mp.commandv("seek", "-5", "relative")
    end
end

local function smart_seek_right()
    local pause = mp.get_property_native("pause")
    if pause then
        -- 一時停止中は1フレーム進む（再生解除せずシークで移動して音声・中央アイコンを抑制）
        mp.commandv("frame-step", 1, "seek")
    else
        -- 再生中は5秒進む
        mp.commandv("seek", "5", "relative")
    end
end

-- {repeatable=true} を設定することで、キー押しっぱなしでの連続実行（リピート）を可能にします
mp.add_key_binding(nil, "smart-seek-left", smart_seek_left, {repeatable=true})
mp.add_key_binding(nil, "smart-seek-right", smart_seek_right, {repeatable=true})
