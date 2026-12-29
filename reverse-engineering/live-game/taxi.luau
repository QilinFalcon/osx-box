-- taxi.luau: stands at the downtown junction (spot2), asks for a car from the spawner plugin (run/spawner), lets the game drive it, marks four 45 s scenes.
local call = vise.native.call
local spot = { -1055.8756, 1305.205, 4.6323853 }
local t, scene, car, done, seen, stage, logged, check = 0.0, 0, nil, false, false, 0, 0, 0.0
local tries = 0
local function valid(v) local ok, r = pcall(vise.native.handle_valid, v) return ok and r end
vise.on_tick(function(dt: number)
    if done then return end
    local ok, ped = pcall(call, "PLAYER::PLAYER_PED_ID", "->h")
    if not ok or not vise.native.handle_valid(ped) then return end
    if not seen then seen = true vise.log("fly: PLAYER") end
    t += dt
    if stage == 0 and t > 15.0 then
        stage = 1 t = 0.0
        pcall(call, "ENTITY::SET_ENTITY_COORDS_NO_OFFSET", "h,v3,b,b,b,f32->", ped, spot[1], spot[2], spot[3], false, false, false, 0.0)
        pcall(call, "CLOCK::SET_CLOCK_TIME", "i32,i32,i32,b->", 13, 0, 0, true)
        pcall(call, "CLOCK::PAUSE_CLOCK", "b->", true)
        return
    end
    if stage == 1 and t > 20.0 then
        vise.log("drive: READY FOR CAR") stage = 2 t = 0.0
        return
    end
    if stage == 2 then
        check += dt
        if check < 1.0 then return end
        check = 0.0
        local _, inside = pcall(call, "PED::IS_PED_IN_ANY_VEHICLE", "h,b,b,b->b", ped, false, false, false)
        if inside ~= true then
            if t > 90.0 then vise.log("drive: no car after 90 s") done = true vise.log("tour: DONE") end
            return
        end
        local okc, c = pcall(call, "PED::GET_VEHICLE_PED_IS_USING", "h,b->h", ped, false)
        if not okc or not valid(c) then vise.log("drive: inside but no car handle " .. tostring(c)) return end
        car = c
        local okw, w = pcall(call, "TASK::TASK_VEHICLE_DRIVE_WANDER", "h,h,f32,i32,b->", ped, car, 25.0, 786603, false)
        vise.log("drive: inside, wander " .. tostring(okw) .. " " .. tostring(w))
        stage = 3 t = 30.0
        return
    end
    if stage == 3 then
        check += dt
        if check > 10.0 then
            check = 0.0
            local _, x, y, z = pcall(call, "ENTITY::GET_ENTITY_COORDS", "h,b->v3", ped, true)
            local _, v = pcall(call, "ENTITY::GET_ENTITY_SPEED", "h->f32", car)
            local _, idle = pcall(call, "CAMERA::IS_CINEMATIC_IDLE_CAM_RENDERING", "->b")
            vise.log(string.format("drive: at %.0f %.0f %.1f, speed %.1f m/s, idle camera %s", x, y, z, v, tostring(idle)))
        end
        if t >= 50.0 then
            t = 0.0 scene += 1
            if scene > 4 then done = true vise.log("tour: DONE") return end
            vise.log("tour: SCENE driving-" .. scene)
        end
    end
end)
