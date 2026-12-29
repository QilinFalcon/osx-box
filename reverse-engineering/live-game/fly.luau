-- fly.luau: same camera flight every time. Copy it into vise/scripts to start; it runs once.
-- Noon, clear, clock stopped. Waits 60 s after a player exists (the game takes the camera back while loading), 20 s still, then SECONDS at SPEED along YAW from the player, then 15 s still.
local SPEED, SECONDS, YAW, HEIGHT = 50.0, 40.0, 0.0, 8.0
local call = vise.native.call
local cam, t, phase, x0, y0, z0 = nil, 0.0, "start", 0.0, 0.0, 0.0
local next_note = 0.0
local waited, seen = 0.0, false

local function try(name: string, signature: string, ...)
    local ok, a, b, c = pcall(call, name, signature, ...)
    if not ok then vise.log("fly: " .. name .. " failed: " .. tostring(a)) end
    return ok, a, b, c
end

vise.on_tick(function(dt: number)
    if phase == "done" then return end
    if phase == "start" then
        local ok, ped = pcall(call, "PLAYER::PLAYER_PED_ID", "->h")
        if not ok or not vise.native.handle_valid(ped) then return end
        if not seen then seen = true vise.log("fly: PLAYER") end
        waited += dt
        if waited < 60.0 then return end
        local okp, x, y, z = try("ENTITY::GET_ENTITY_COORDS", "h,b->v3", ped, true)
        if not okp then phase = "done" return end
        x0, y0, z0 = x, y, z + HEIGHT
        try("CLOCK::SET_CLOCK_TIME", "i32,i32,i32,b->", 12, 0, 0, true)
        try("CLOCK::PAUSE_CLOCK", "b->", true)
        try("MISC::SET_WEATHER_TYPE", "u32,b,b,b,f32,b,b->", vise.joaat("CLEAR"), true, true, false, 0.0, false, false)
        try("ENTITY::FREEZE_ENTITY_POSITION", "h,b->", ped, true)
        local okc, handle = try("CAMERA::CREATE_CAMERA_WITH_PARAMS", "u32,v3,v3,f32,b,i32->i32",
            vise.joaat("DEFAULT_SCRIPTED_CAMERA"), x0, y0, z0, 0.0, 0.0, math.rad(YAW), 55.0, true, 2)
        if not okc or handle == 0 then phase = "done" return end
        cam = handle
        try("CAMERA::SET_CAM_ACTIVE", "i32,b->", cam, true)
        try("CAMERA::RENDER_SCRIPT_CAMS", "b,b,i32,b,b,i32->", true, false, 0, true, false, 0)
        vise.log(string.format("fly: START at %.1f %.1f %.1f", x0, y0, z0))
        phase, t = "settle", 0.0
        return
    end
    t += dt
    local moved, v = 0.0, 0.0
    if phase == "settle" then
        if t >= 20.0 then phase, t = "fly", 0.0 vise.log("fly: MOVING") end
    end
    if phase == "fly" then
        moved, v = math.min(t, SECONDS) * SPEED, SPEED
        if t >= next_note then vise.log(string.format("fly: %.0f s, %.0f m", t, moved)) next_note += 5.0 end
        if t >= SECONDS then phase, t = "rest", 0.0 vise.log("fly: STOPPED") end
    end
    if phase == "rest" then
        moved, v = SECONDS * SPEED, 0.0
        if t >= 15.0 then phase = "done" vise.log("fly: DONE") end
    end
    local dx, dy = -math.sin(math.rad(YAW)), math.cos(math.rad(YAW))
    local x, y = x0 + dx * moved, y0 + dy * moved
    pcall(call, "CAMERA::SET_CAM_COORD", "i32,v3,b->", cam, x, y, z0, false)
    pcall(call, "STREAMING::SET_FOCUS_POS_AND_VEL", "v3,v3->", x, y, z0, dx * v, dy * v, 0.0)
end)
