-- right_click_action.lua
-- 未読み込み（アイドル状態）のときは右クリックでクリップボードの URL / パスを貼り付けて再生し、
-- メディア読み込み中は通常どおり再生 / 一時停止を切り替える

local function is_idle()
    if mp.get_property_bool('idle-active', false) then
        return true
    end
    local path = mp.get_property('path', '')
    return not path or path == ''
end

local function trim(s)
    if type(s) ~= 'string' then return '' end
    return (s:gsub('^%s+', ''):gsub('%s+$', ''))
end

local function load_from_clipboard()
    pcall(mp.commandv, 'update-clipboard', 'text')
    local text = trim(mp.get_property('clipboard/text', ''))
    -- エクスプローラー等からコピーした引用符付きローカルパスにも対応
    local unquoted = text:match('^"(.*)"$')
    if unquoted then
        text = trim(unquoted)
    end
    if text == '' then
        mp.osd_message('クリップボードが空です', 2)
        return
    end
    mp.commandv('loadfile', text, 'replace')
    mp.osd_message('読み込み: ' .. text, 2)
end

local function on_right_click()
    if is_idle() then
        load_from_clipboard()
    else
        mp.commandv('cycle', 'pause')
    end
end

mp.add_key_binding(nil, 'right-click-action', on_right_click)
