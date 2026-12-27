-- ============================================
-- Anime4K OSD Display Toggle Script (Ultra High Quality - UL Models)
-- ============================================

-- UL (Ultra Large) 最重量・最高精度モデル
local mode_a_ultra = "~~/shaders/Anime4K_Clamp_Highlights.glsl;~~/shaders/Anime4K_Restore_CNN_UL.glsl;~~/shaders/Anime4K_Upscale_CNN_x2_UL.glsl;~~/shaders/Anime4K_AutoDownscalePre_x2.glsl;~~/shaders/Anime4K_AutoDownscalePre_x4.glsl;~~/shaders/Anime4K_Upscale_CNN_x2_M.glsl"
local mode_b_ultra = "~~/shaders/Anime4K_Clamp_Highlights.glsl;~~/shaders/Anime4K_Restore_CNN_Soft_UL.glsl;~~/shaders/Anime4K_Upscale_CNN_x2_UL.glsl;~~/shaders/Anime4K_AutoDownscalePre_x2.glsl;~~/shaders/Anime4K_AutoDownscalePre_x4.glsl;~~/shaders/Anime4K_Upscale_CNN_x2_M.glsl"
local mode_c_ultra = "~~/shaders/Anime4K_Clamp_Highlights.glsl;~~/shaders/Anime4K_Upscale_Denoise_CNN_x2_UL.glsl;~~/shaders/Anime4K_AutoDownscalePre_x2.glsl;~~/shaders/Anime4K_AutoDownscalePre_x4.glsl;~~/shaders/Anime4K_Upscale_CNN_x2_M.glsl"

-- u キー: ON (Ultra Mode A) と OFF のトグル
function toggle_anime4k()
    local current = mp.get_property("glsl-shaders", "")
    if current == "" or not current:find("Anime4K") then
        mp.commandv("change-list", "glsl-shaders", "set", mode_a_ultra)
        mp.osd_message("Anime4K: ON (Ultra Mode A)", 2)
    else
        mp.commandv("change-list", "glsl-shaders", "set", "")
        mp.osd_message("Anime4K: OFF", 2)
    end
end

-- U (Shift+u) キー: OFF -> Ultra Mode A -> Ultra Mode B -> Ultra Mode C -> OFF の循環
function cycle_anime4k()
    local current = mp.get_property("glsl-shaders", "")
    if current == "" or not current:find("Anime4K") then
        mp.commandv("change-list", "glsl-shaders", "set", mode_a_ultra)
        mp.osd_message("Anime4K: Ultra Mode A (1080p)", 2)
    elseif current:find("Restore_CNN_UL.glsl") then
        mp.commandv("change-list", "glsl-shaders", "set", mode_b_ultra)
        mp.osd_message("Anime4K: Ultra Mode B (720p)", 2)
    elseif current:find("Restore_CNN_Soft_UL.glsl") then
        mp.commandv("change-list", "glsl-shaders", "set", mode_c_ultra)
        mp.osd_message("Anime4K: Ultra Mode C (480p/Denoise)", 2)
    else
        mp.commandv("change-list", "glsl-shaders", "set", "")
        mp.osd_message("Anime4K: OFF", 2)
    end
end

mp.add_key_binding("u", "toggle_anime4k", toggle_anime4k)
mp.add_key_binding("U", "cycle_anime4k", cycle_anime4k)
mp.add_key_binding("a", "toggle_anime4k_a", toggle_anime4k)
mp.add_key_binding("A", "cycle_anime4k_a", cycle_anime4k)
