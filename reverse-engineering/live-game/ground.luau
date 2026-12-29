-- ground.luau: is the flat ground caused by the script? Same place, first with the forced streaming point and camera, then without both, then back to the street.
local call = vise.native.call
local steps = { { "keys-forced-1", 1 }, { "keys-forced-2", 1 }, { "keys-free-1", 2 }, { "keys-free-2", 2 }, { "street-back", 3 } }
local X, Y, Z = -2275.58, -5708.98, 4.33
local cam, i, t, waited, seen, done = nil, 0, 1e9, 0.0, false, false
local function try(name: string, signature: string, ...)
    local ok, a = pcall(call, name, signature, ...)
    if not ok then vise.log("tour: " .. name .. " failed: " .. tostring(a)) end
    return ok, a
end
local function move(ped, x, y, z) try("ENTITY::SET_ENTITY_COORDS_NO_OFFSET", "h,v3,b,b,b,f32->", ped, x, y, z, false, false, false, 0.0) end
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
        local s = steps[i]
        if not s then done = true vise.log("tour: DONE") return end
        if i == 1 then
            try("CLOCK::SET_CLOCK_TIME", "i32,i32,i32,b->", 12, 30, 0, true)
            try("CLOCK::PAUSE_CLOCK", "b->", true)
            try("MISC::SET_WEATHER_TYPE", "u32,b,b,b,f32,b,b->", vise.joaat("CLEAR"), true, true, false, 0.0, false, false)
            try("ENTITY::FREEZE_ENTITY_POSITION", "h,b->", ped, true)
            move(ped, X, Y, Z)
            local _, handle = try("CAMERA::CREATE_CAMERA_WITH_PARAMS", "u32,v3,v3,f32,b,i32->i32", vise.joaat("DEFAULT_SCRIPTED_CAMERA"), X, Y, Z + 2.0, 0.0, 0.0, 0.0, 55.0, true, 2)
            cam = handle
            try("CAMERA::SET_CAM_ACTIVE", "i32,b->", cam, true)
            try("CAMERA::RENDER_SCRIPT_CAMS", "b,b,i32,b,b,i32->", true, false, 0, true, false, 0)
        elseif i == 3 then
            try("CAMERA::RENDER_SCRIPT_CAMS", "b,b,i32,b,b,i32->", false, false, 0, true, false, 0)
            try("CAMERA::DESTROY_CAM", "i32,b->", cam, false)
            try("STREAMING::CLEAR_FOCUS", "->")
            try("ENTITY::FREEZE_ENTITY_POSITION", "h,b->", ped, false)
        elseif i == 5 then
            move(ped, 1556.2, -22.9, 2.6)
        end
        vise.log("tour: SCENE " .. s[1])
    end
    if i == 1 or i == 2 then
        pcall(call, "CAMERA::SET_CAM_COORD", "i32,v3,b->", cam, X, Y, Z + 2.0, false)
        pcall(call, "CAMERA::SET_CAM_ROT", "i32,v3,i32,b->", cam, math.rad(-5.0), 0.0, math.rad(30.0), 2, false)
        pcall(call, "STREAMING::SET_FOCUS_POS_AND_VEL", "v3,v3->", X, Y, Z + 2.0, 0.0, 0.0, 0.0)
    end
end)
