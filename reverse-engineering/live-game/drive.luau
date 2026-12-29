-- drive.luau: goes to a parked car in the Keys, asks the shell to press the enter button ("drive: PRESS"), and lets the game's own driver drive it (three scenes), then scans around for interiors and visits up to four.
local call = vise.native.call
local waited, t, stage, seen, done, sub = 0.0, 0.0, "wait", false, false, 0
local last = nil
local found, order, gx, gy, cx, cy, cz, car = {}, {}, -30, -30, 0, 0, 0, nil
local function try(name: string, signature: string, ...)
    local r = table.pack(pcall(call, name, signature, ...))
    if not r[1] then vise.log("tour: " .. name .. " failed: " .. tostring(r[2])) end
    return table.unpack(r, 1, r.n)
end
local function where(ped) local _, x, y, z = try("ENTITY::GET_ENTITY_COORDS", "h,b->v3", ped, true) return x, y, z end
local function finish() done = true vise.log("tour: DONE") end
vise.on_tick(function(dt: number)
    if done then return end
    local ok, ped = pcall(call, "PLAYER::PLAYER_PED_ID", "->h")
    if not ok or not vise.native.handle_valid(ped) then return end
    if not seen then seen = true vise.log("fly: PLAYER") end
    waited += dt t += dt
    if waited < 60.0 then return end
    if stage == "wait" then
        stage = "enter" t = 0.0
        try("CLOCK::SET_CLOCK_TIME", "i32,i32,i32,b->", 12, 30, 0, true)
        try("ENTITY::SET_ENTITY_COORDS_NO_OFFSET", "h,v3,b,b,b,f32->", ped, -2275.58, -5708.98, 4.33, false, false, false, 0.0)
    elseif stage == "enter" then
        if t < 40.0 + sub * 15.0 then return end
        local _, inside = try("PED::IS_PED_IN_ANY_VEHICLE", "h,b->b", ped, false)
        if inside then
            stage = "drive" sub = 0 t = 100.0
            local okv, v = try("PED::GET_VEHICLE_PED_IS_USING", "h->h", ped)
            if okv and v then car = v try("TASK::TASK_VEHICLE_DRIVE_WANDER", "h,h,f32,i32,b->", ped, v, 25.0, 786603, false) end
        elseif sub == 0 then
            sub = 1
            local x, y, z = where(ped)
            local okv, v = try("VEHICLE::GET_CLOSEST_VEHICLE", "v3,f32,u64,i32->h", x, y, z, 8.0, 0, 0)
            if okv and v and vise.native.handle_valid(v) then
                vise.log("drive: car found")
                try("PED::SET_PED_INTO_VEHICLE", "h,h,i32->", ped, v, -1)
            else vise.log("drive: no empty car within 8 m") end
        elseif sub >= 6 then vise.log("drive: NO CAR") stage = "scan0" sub = 0
        else sub += 1 vise.log("drive: PRESS " .. sub) end
    elseif stage == "drive" then
        if t >= 40.0 then
            sub += 1 t = 0.0
            local x, y, z = where(ped)
            local _, inside = try("PED::IS_PED_IN_ANY_VEHICLE", "h,b->b", ped, false)
            vise.log(string.format("drive: at %.1f %.1f %.1f in car %s", x, y, z, tostring(inside)))
            if sub > 3 then stage = "scan0" else vise.log("tour: SCENE driving-" .. sub) end
        end
    elseif stage == "scan0" then
        cx, cy, cz = where(ped) stage = "scan"
    elseif stage == "scan" then
        for _ = 1, 12 do
            local x, y = cx + gx * 5, cy + gy * 5
            for _, up in { 0.5, 4.0 } do
                local oki, id = pcall(call, "INTERIOR::GET_INTERIOR_AT_COORDS", "v3->i32", x, y, cz + up)
                if oki and id and id ~= 0 and id ~= -1 then
                    if not found[id] then found[id] = { 0, 0, 0, 0 } table.insert(order, id) end
                    if up == 0.5 and last == id then found[id].x = x - 5 found[id].y = y found[id].z = cz + up end
                    if up == 0.5 then last = id end
                    local f = found[id] f[1] += x f[2] += y f[3] = cz + up f[4] += 1
                end
            end
            gx += 1
            if gx > 30 then gx = -30 gy += 1 end
            if gy > 30 then break end
        end
        if gy > 30 then
            table.sort(order, function(a, b) return found[a][4] > found[b][4] end)
            vise.log("drive: interiors found " .. #order)
            for i, id in order do if i <= 12 then local f = found[id] vise.log(string.format("drive: interior %d cells %d at %.1f %.1f %.1f", id, f[4], f[1] / f[4], f[2] / f[4], f[3])) end end
            stage = "inside" sub = 0 t = 100.0
        end
    elseif stage == "inside" then
        if t >= 40.0 then
            if sub > 0 then local _, id = try("INTERIOR::GET_INTERIOR_FROM_ENTITY", "h->i32", ped) local x, y, z = where(ped) vise.log(string.format("drive: scene %d ended in interior %s at %.1f %.1f %.1f", sub, tostring(id), x, y, z)) end
            sub += 1 t = 0.0
            local id = order[sub]
            if not id or sub > 4 then finish() return end
            local f = found[id]
            try("INTERIOR::PIN_INTERIOR_IN_MEMORY", "i32->", id)
            try("ENTITY::SET_ENTITY_COORDS_NO_OFFSET", "h,v3,b,b,b,f32->", ped, f.x or f[1] / f[4], f.y or f[2] / f[4], (f.z or f[3]) + 0.6, false, false, false, 0.0)
            vise.log("tour: SCENE inside-" .. sub)
        end
    end
end)
