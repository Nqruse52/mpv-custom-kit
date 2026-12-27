local LOW_QUALITY_FORMAT = "bestvideo[height<=360]+bestaudio/best[height<=360]/best"
local HIGH_QUALITY_FORMAT = "bestvideo+bestaudio/best"

local low_quality_enabled = false

local function get_format()
    if low_quality_enabled then
        return LOW_QUALITY_FORMAT
    end

    return HIGH_QUALITY_FORMAT
end

local function set_default_format(format)
    local ok = pcall(mp.commandv, "set", "ytdl-format", format)
    if not ok then
        pcall(mp.set_property, "options/ytdl-format", format)
    end
end

local function reload_current_file()
    local path = mp.get_property("path")
    if not path or path == "" then
        mp.osd_message("No file or URL is loaded.")
        return
    end

    local position = mp.get_property_number("time-pos", 0) or 0
    local paused = mp.get_property_bool("pause", false)
    local format = get_format()
    local options = table.concat({
        string.format("start=%.3f", position),
        "pause=" .. (paused and "yes" or "no"),
        "ytdl-format=" .. format,
    }, ",")

    set_default_format(format)
    mp.commandv("loadfile", path, "replace", options)

    if low_quality_enabled then
        mp.osd_message("Low quality (~360p video + best audio)")
    else
        mp.osd_message("High quality")
    end
end

local function toggle_quality()
    low_quality_enabled = not low_quality_enabled
    reload_current_file()
end

mp.register_script_message("quality-toggle", toggle_quality)
