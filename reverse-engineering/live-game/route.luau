-- route.luau (made by mkroute.js): moves the player and the camera along a route the user drove, at car speed. Four scenes.
local call = vise.native.call
local P = {{-608.2188,1853.5049,2.59534},{-580.1116,1854.719,2.195384},{-561,1855.25,2.142381},{-528.75,1856,1.762846},{-507.125,1856.25,1.653023},{-487.125,1856.25,1.4857},{-462,1856.25,1.833806},{-438.75,1856.25,1.98596},{-412.25967,1856.25,2.040711},{-386.6563,1856.25,2.110179},{-363.0625,1856.25,2.047887},{-328.1699,1856.25,2.589343},{-304.375,1856.438,2.642319},{-276,1856.438,2.638895},{-251.875,1856.531,2.438438},{-225.5625,1856.563,1.997782},{-191.1563,1856.625,1.802005},{-163.81607,1860.6318,1.799394},{-135.89809,1866.1526,2.214043},{-109.0938,1872.188,2.580394},{-83.75,1879.313,2.765973},{-68.408264,1884.5105,2.754921},{-48.960384,1894.7612,3.470671},{-27.252947,1902.7048,4.582451},{2.669253,1913.0079,6.064257},{19.934649,1918.9363,6.596679},{42.908245,1927.0674,6.837926},{67.69795,1935.3164,6.782648},{88.00348,1942.4319,6.567861},{117.95394,1953.301,6.067119},{139.62823,1960.2332,5.609109},{168.98706,1967.2216,5.273724},{193.78804,1967.125,4.900204},{215.96158,1967.1808,4.701712},{235.75,1967.2552,4.528842},{258.25,1967.3396,4.494697},{275.75,1967.4745,4.678384},{305.75,1967.5529,5.048292},{336,1967.567,5.214893},{356.5,1967.544,5.377134},{376.5,1967.5596,6.29703},{403.58215,1967.5286,8.205095},{431.5,1967.5668,10.42868},{450.25,1967.5,11.774126},{467,1967.5,12.649904},{486.22958,1967.5,13.125935},{512.1867,1967.5,13.010821},{533.25,1967.5,13.025093},{549.25,1967.5,13.026316},{571.75,1967.5,13.02467},{597.21875,1967.5,13.040731},{618.25,1967.5,12.545158},{645.875,1967.4397,10.870623},{670.125,1967.4397,8.56004},{694.625,1967.6226,6.033973},{719.5,1967.5684,3.731672},{748.5,1967.6412,2.089252},{781.75,1967.6414,1.879495},{798.25,1967.558,1.950106},{815.75,1967.4827,2.218313},{833,1967.25,2.553042},{863.441,1966.5991,2.887681},{888.83527,1964.6462,2.58342},{910.231,1963.5735,2.149009},{934.1471,1959.1632,1.938791},{957.2023,1956.0851,1.903363},{978.0888,1956.5253,1.852418},{1002.75,1948,1.911376},{1028,1937.5,2.432981},{1051.7333,1926.4746,3.072466},{1083.7626,1913.0221,3.860888},{1098.2188,1904.8125,4.151296},{1119.3906,1891.5313,4.527194},{1140,1877.3125,4.919476},{1160.4375,1861,4.970971},{1179.9375,1843.5313,5.135021},{1196.3678,1828.8809,5.03929},{1213.4204,1816.9899,4.96748}}
local scenes = { { name = "move-day-1", h = 13, v = 25.0 }, { name = "move-day-2", h = 13, v = 25.0 }, { name = "move-night", h = 23, v = 25.0 }, { name = "still-day", h = 13, v = 0.0 } }
local i, t, waited, seen, done, check, at, along, dir, cam, yaw, far = 0, 1e9, 0.0, false, false, 0.0, 1, 0.0, 1, nil, nil, 0.0
local function try(n, s, ...) local ok, a = pcall(call, n, s, ...) if not ok then vise.log("tour: " .. n .. " failed: " .. tostring(a)) end return ok, a end
vise.on_tick(function(dt: number)
    if done then return end
    local ok, ped = pcall(call, "PLAYER::PLAYER_PED_ID", "->h")
    if not ok or not vise.native.handle_valid(ped) then return end
    if not seen then seen = true vise.log("fly: PLAYER") end
    waited += dt
    if waited < 20.0 then return end
    if not cam then
        try("ENTITY::FREEZE_ENTITY_POSITION", "h,b->", ped, true)
        local p = P[1]
        try("ENTITY::SET_ENTITY_COORDS_NO_OFFSET", "h,v3,b,b,b,f32->", ped, p[1], p[2], p[3] + 1.0, false, false, false, 0.0)
        try("MISC::SET_WEATHER_TYPE", "u32,b,b,b,f32,b,b->", vise.joaat("CLEAR"), true, true, false, 0.0, false, false)
        local okc, h = try("CAMERA::CREATE_CAMERA_WITH_PARAMS", "u32,v3,v3,f32,b,i32->i32", vise.joaat("DEFAULT_SCRIPTED_CAMERA"), p[1], p[2], p[3] + 2.0, 0.0, 0.0, 0.0, 55.0, true, 2)
        if not okc or h == 0 then done = true vise.log("tour: DONE") return end
        cam = h
        try("CAMERA::SET_CAM_ACTIVE", "i32,b->", cam, true)
        try("CAMERA::RENDER_SCRIPT_CAMS", "b,b,i32,b,b,i32->", true, false, 0, false, false, 0)
        waited = 0.0
        return
    end
    t += dt
    if t >= 60.0 then
        i += 1 t = 0.0
        if not scenes[i] then done = true vise.log("tour: DONE") return end
        try("CLOCK::SET_CLOCK_TIME", "i32,i32,i32,b->", scenes[i].h, 0, 0, true)
        try("CLOCK::PAUSE_CLOCK", "b->", true)
        vise.log("tour: SCENE " .. scenes[i].name)
    end
    local step = scenes[i].v * math.min(dt, 0.25)
    along += step far += step
    local a, b, len
    while true do
        if at + dir < 1 or at + dir > #P then dir = -dir end
        a, b = P[at], P[at + dir]
        len = math.sqrt((b[1] - a[1]) ^ 2 + (b[2] - a[2]) ^ 2)
        if along < len then break end
        along -= len at += dir
    end
    local k = along / math.max(len, 0.01)
    local x, y, z = a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k, a[3] + (b[3] - a[3]) * k + 1.0
    local want = math.atan2(-(b[1] - a[1]), b[2] - a[2])
    yaw = yaw or want
    yaw += ((want - yaw + math.pi) % (2 * math.pi) - math.pi) * math.min(1.0, dt * 3.0)
    pcall(call, "ENTITY::SET_ENTITY_COORDS_NO_OFFSET", "h,v3,b,b,b,f32->", ped, x, y, z, false, false, false, 0.0)
    pcall(call, "ENTITY::SET_ENTITY_HEADING", "h,f32->", ped, yaw)
    pcall(call, "CAMERA::SET_CAM_COORD", "i32,v3,b->", cam, x + 4.0 * math.sin(yaw), y - 4.0 * math.cos(yaw), z + 1.0, false)
    pcall(call, "CAMERA::SET_CAM_ROT", "i32,v3,i32,b->", cam, -0.06, 0.0, yaw, 2, false)
    check += dt
    if check > 10.0 then
        check = 0.0
        local _, fx, fy = pcall(call, "CAMERA::GET_FINAL_RENDERED_CAM_COORD", "->v3")
        local _, idle = pcall(call, "CAMERA::IS_CINEMATIC_IDLE_CAM_RENDERING", "->b")
        vise.log(string.format("move: %.0f m so far, at %.0f %.0f %.1f, camera %.1f m from the player, idle camera %s", far, x, y, z, math.sqrt((fx - x) ^ 2 + (fy - y) ^ 2), tostring(idle)))
    end
end)
