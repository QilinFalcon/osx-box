-- street.luau: busy city streets at positions the user saved and verified (scene files spot2 and ocean-drive). 90 s per scene.
local call = vise.native.call
local scenes = {
    { name = "downtown-day", h = 13, x = -1055.8756, y = 1305.205, z = 4.6323853, yaw = 4.1572027 + 0.022053719, pitch = -0.05485958 },
    { name = "downtown-night", h = 23, x = -1055.8756, y = 1305.205, z = 4.6323853, yaw = 4.1572027 + 0.022053719, pitch = -0.05485958 },
    { name = "ocean-drive-day", h = 13, x = 1966.0, y = 490.0, z = 4.2, yaw = 0.0, pitch = -0.06 },
}
local cam, i, t, waited, seen, done, check = nil, 0, 1e9, 0.0, false, false, 0.0
local function try(name: string, signature: string, ...)
    local ok, a = pcall(call, name, signature, ...)
    if not ok then vise.log("tour: " .. name .. " failed: " .. tostring(a)) end
    return ok, a
end
vise.on_tick(function(dt: number)
    if done then return end
    local ok, ped = pcall(call, "PLAYER::PLAYER_PED_ID", "->h")
    if not ok or not vise.native.handle_valid(ped) then return end
    if not seen then seen = true vise.log("fly: PLAYER") end
    waited += dt
    if waited < 25.0 then return end
    t += dt
    local s = scenes[i]
    if t >= 90.0 then
        i += 1 t = 0.0
        s = scenes[i]
        if not s then done = true vise.log("tour: DONE") return end
        try("ENTITY::FREEZE_ENTITY_POSITION", "h,b->", ped, true)
        try("ENTITY::SET_ENTITY_COORDS_NO_OFFSET", "h,v3,b,b,b,f32->", ped, s.x, s.y, s.z, false, false, false, 0.0)
        try("ENTITY::SET_ENTITY_HEADING", "h,f32->", ped, s.yaw)
        try("CLOCK::SET_CLOCK_TIME", "i32,i32,i32,b->", s.h, 0, 0, true)
        try("CLOCK::PAUSE_CLOCK", "b->", true)
        try("MISC::SET_WEATHER_TYPE", "u32,b,b,b,f32,b,b->", vise.joaat("CLEAR"), true, true, false, 0.0, false, false)
        if cam == nil then
            local okc, handle = try("CAMERA::CREATE_CAMERA_WITH_PARAMS", "u32,v3,v3,f32,b,i32->i32", vise.joaat("DEFAULT_SCRIPTED_CAMERA"),
                s.x, s.y, s.z + 1.0, 0.0, 0.0, 0.0, 55.0, true, 2)
            if not okc or handle == 0 then done = true return end
            cam = handle
            try("CAMERA::SET_CAM_ACTIVE", "i32,b->", cam, true)
            try("CAMERA::RENDER_SCRIPT_CAMS", "b,b,i32,b,b,i32->", true, false, 0, false, false, 0)
        end
        vise.log("tour: SCENE " .. s.name)
    end
    if s and cam then
        -- 3.5 m behind the player, a little above the head, as the game's own camera
        local cx, cy, cz = s.x + 3.5 * math.sin(s.yaw), s.y - 3.5 * math.cos(s.yaw), s.z + 0.9
        pcall(call, "CAMERA::SET_CAM_COORD", "i32,v3,b->", cam, cx, cy, cz, false)
        pcall(call, "CAMERA::SET_CAM_ROT", "i32,v3,i32,b->", cam, s.pitch, 0.0, s.yaw, 2, false)
        check += dt
        if check > 10.0 then
            check = 0.0
            local a, fx, fy, fz = pcall(call, "CAMERA::GET_FINAL_RENDERED_CAM_COORD", "->v3")
            local b, on = pcall(call, "CAMERA::IS_CAM_RENDERING", "i32->b", cam)
            local c, idle = pcall(call, "CAMERA::IS_CINEMATIC_IDLE_CAM_RENDERING", "->b")
            if a then vise.log(string.format("camera: off by %.2f m, ours on %s, idle camera %s", math.sqrt((fx - cx) ^ 2 + (fy - cy) ^ 2 + (fz - cz) ^ 2), tostring(on), tostring(idle)))
            else vise.log("camera: " .. tostring(fx)) end
            if not on then pcall(call, "CAMERA::SET_CAM_ACTIVE", "i32,b->", cam, true) pcall(call, "CAMERA::RENDER_SCRIPT_CAMS", "b,b,i32,b,b,i32->", true, false, 0, false, false, 0) end
        end
    end
end)
