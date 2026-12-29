-- car.luau: finds the nearest car by widening the search, sits the player in it and lets the game drive it for four scenes. Hot-loadable.
local call = vise.native.call
local t, tries, scene, car, done = 0.0, 0, 0, nil, false
local spots = { false, { -2275.58, -5708.98, 4.33 }, { 1556.2, -22.9, 2.6 } }
local function try(name: string, signature: string, ...)
    local ok, a, b, c = pcall(call, name, signature, ...)
    return ok, a, b, c
end
vise.on_tick(function(dt: number)
    if done then return end
    local ok, ped = try("PLAYER::PLAYER_PED_ID", "->h")
    if not ok or not vise.native.handle_valid(ped) then return end
    t += dt
    if not car then
        if t < 6.0 then return end
        t = 0.0 tries += 1
        if tries % 8 == 0 then
            local s = spots[(tries // 8) % 3 + 1]
            if s then try("ENTITY::SET_ENTITY_COORDS_NO_OFFSET", "h,v3,b,b,b,f32->", ped, s[1], s[2], s[3], false, false, false, 0.0) end
        end
        if tries > 40 then done = true vise.log("tour: DONE") return end
        local _, x, y, z = try("ENTITY::GET_ENTITY_COORDS", "h,b->v3", ped, true)
        for _, r in { 5.0, 10.0, 15.0, 22.0, 30.0, 45.0 } do
            local okv, v
            for _, f in { 0x56, 0x46, 0x2, 0x10, 0x1d7 } do
                okv, v = try("VEHICLE::GET_CLOSEST_VEHICLE", "v3,f32,u64,i32->h", x, y, z, r, 0, f)
                if not okv then vise.log("drive: fault flags " .. f) end
                if okv and v and vise.native.handle_valid(v) then vise.log("drive: found with flags " .. f) break end
            end
            if v and vise.native.handle_valid(v) then
                try("PED::SET_PED_INTO_VEHICLE", "h,h,i32->", ped, v, -1)
                local _, inside = try("PED::IS_PED_IN_ANY_VEHICLE", "h,b,b,b->b", ped, false, false, false)
                vise.log("drive: car at radius " .. r .. " inside " .. tostring(inside))
                car = v
                try("VEHICLE::SET_VEHICLE_ENGINE_ON", "h,b,b,b->", v, true, true, false)
                try("TASK::TASK_VEHICLE_DRIVE_WANDER", "h,h,f32,i32,b->", ped, v, 25.0, 786603, false)
                t = 100.0
                break
            end
        end
        if not car then vise.log("drive: no car, try " .. tries) end
        return
    end
    if t >= 40.0 then
        t = 0.0 scene += 1
        local _, x, y, z = try("ENTITY::GET_ENTITY_COORDS", "h,b->v3", ped, true)
        local _, v = try("ENTITY::GET_ENTITY_SPEED", "h->f32", car)
        vise.log(string.format("drive: at %.1f %.1f %.1f speed %s", x, y, z, tostring(v)))
        if scene > 4 then done = true vise.log("tour: DONE") return end
        vise.log("tour: SCENE driving-" .. scene)
    end
end)
