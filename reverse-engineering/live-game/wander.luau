-- wander.luau: once the player sits in a car (spawned with the VISE menu), lets the game drive it and marks four 40 s scenes.
local call = vise.native.call
local t, scene, car, done, seen = 0.0, 0, nil, false, false
vise.on_tick(function(dt: number)
    if done then return end
    local ok, ped = pcall(call, "PLAYER::PLAYER_PED_ID", "->h")
    if not ok or not vise.native.handle_valid(ped) then return end
    if not seen then seen = true vise.log("fly: PLAYER") end
    t += dt
    if not car then
        if t < 2.0 then return end
        t = 0.0
        local oki, inside = pcall(call, "PED::IS_PED_IN_ANY_VEHICLE", "h,b,b,b->b", ped, false, false, false)
        if not (oki and inside) then return end
        local okv, v = pcall(call, "PED::GET_VEHICLE_PED_IS_USING", "h->h", ped)
        if not okv or not v then vise.log("drive: no handle " .. tostring(v)) return end
        car = v t = 100.0
        local okw, e = pcall(call, "TASK::TASK_VEHICLE_DRIVE_WANDER", "h,h,f32,i32,b->", ped, v, 25.0, 786603, false)
        vise.log("drive: in a car, wander " .. tostring(okw) .. " " .. tostring(e))
        return
    end
    if t >= 40.0 then
        t = 0.0 scene += 1
        local _, x, y, z = pcall(call, "ENTITY::GET_ENTITY_COORDS", "h,b->v3", ped, true)
        local _, v = pcall(call, "ENTITY::GET_ENTITY_SPEED", "h->f32", car)
        vise.log(string.format("drive: at %.1f %.1f %.1f speed %s", x, y, z, tostring(v)))
        if scene > 4 then done = true vise.log("tour: DONE") return end
        vise.log("tour: SCENE driving-" .. scene)
    end
end)
