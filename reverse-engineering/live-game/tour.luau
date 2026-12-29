-- tour.luau: one scene every 45 s. Weather, hour, place, camera height and pitch are fixed per scene.
local call = vise.native.call
local scenes = {
    { name = "rain-noon", w = "RAIN", h = 12, x = 1556.2, y = -22.9, z = 2.6, up = 3.0, yaw = 0.0, pitch = 0.0 },
    { name = "storm-night", w = "THUNDER", h = 1, x = 1556.2, y = -22.9, z = 2.6, up = 3.0, yaw = 90.0, pitch = 0.0 },
    { name = "fog-dawn", w = "FOGGY", h = 6, x = 1556.2, y = -22.9, z = 2.6, up = 3.0, yaw = 180.0, pitch = 0.0 },
    { name = "clear-sunset", w = "CLEAR", h = 19, x = 1556.2, y = -22.9, z = 2.6, up = 3.0, yaw = 90.0, pitch = 0.0 },
    { name = "keys-beach", w = "CLEAR", h = 12, x = -2275.58, y = -5708.98, z = 4.33, up = 2.0, yaw = 30.0, pitch = -5.0 },
    { name = "bay-water", w = "CLEAR", h = 12, x = 123.02, y = -1631.72, z = 3.0, up = 1.0, yaw = 90.0, pitch = -5.0 },
    { name = "under-water", w = "CLEAR", h = 12, x = 123.02, y = -1631.72, z = 3.0, up = -7.0, yaw = 90.0, pitch = 0.0 },
    { name = "high-above", w = "CLEAR", h = 12, x = -16.9, y = -905.0, z = 185.0, up = 250.0, yaw = 180.0, pitch = -25.0 },
    { name = "marsh", w = "CLOUDS", h = 16, x = -4495.0, y = -3739.0, z = 6.5, up = 2.0, yaw = -60.0, pitch = 0.0 },
}
local cam, i, t, waited, seen, done = nil, 0, 1e9, 0.0, false, false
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
    if waited < 60.0 then return end
    t += dt
    if t >= 45.0 then
        i += 1 t = 0.0
        local s = scenes[i]
        if not s then done = true vise.log("tour: DONE") return end
        try("ENTITY::FREEZE_ENTITY_POSITION", "h,b->", ped, true)
        try("ENTITY::SET_ENTITY_COORDS_NO_OFFSET", "h,v3,b,b,b,f32->", ped, s.x, s.y, s.z, false, false, false, 0.0)
        try("CLOCK::SET_CLOCK_TIME", "i32,i32,i32,b->", s.h, 30, 0, true)
        try("CLOCK::PAUSE_CLOCK", "b->", true)
        try("MISC::SET_WEATHER_TYPE", "u32,b,b,b,f32,b,b->", vise.joaat(s.w), true, true, false, 0.0, false, false)
        if cam == nil then
            local okc, handle = try("CAMERA::CREATE_CAMERA_WITH_PARAMS", "u32,v3,v3,f32,b,i32->i32", vise.joaat("DEFAULT_SCRIPTED_CAMERA"),
                s.x, s.y, s.z + s.up, 0.0, 0.0, 0.0, 55.0, true, 2)
            if not okc or handle == 0 then done = true return end
            cam = handle
            try("CAMERA::SET_CAM_ACTIVE", "i32,b->", cam, true)
            try("CAMERA::RENDER_SCRIPT_CAMS", "b,b,i32,b,b,i32->", true, false, 0, true, false, 0)
        end
        vise.log("tour: SCENE " .. s.name)
    end
    local s = scenes[i]
    if s and cam then
        pcall(call, "CAMERA::SET_CAM_COORD", "i32,v3,b->", cam, s.x, s.y, s.z + s.up, false)
        pcall(call, "CAMERA::SET_CAM_ROT", "i32,v3,i32,b->", cam, math.rad(s.pitch), 0.0, math.rad(s.yaw), 2, false)
        pcall(call, "STREAMING::SET_FOCUS_POS_AND_VEL", "v3,v3->", s.x, s.y, s.z + s.up, 0.0, 0.0, 0.0)
    end
end)
