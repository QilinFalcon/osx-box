// mkroute.js: writes route.luau from a recorded route file (points driven by the user, so all on a road).
const fs=require('fs'),os=require('os');const P=fs.readFileSync(process.argv[2]||os.homedir()+'/macbox-local/scene/user1.route','utf8').trim().split('\n').map(l=>l.trim().split(/\s+/).map(Number)).filter(p=>p.length===3);
let L=0;for(let i=1;i<P.length;i++)L+=Math.hypot(P[i][0]-P[i-1][0],P[i][1]-P[i-1][1]);console.log(P.length+' points, '+L.toFixed(0)+' m');
fs.writeFileSync('route.luau',`-- route.luau (made by mkroute.js): moves the player and the camera along a route the user drove, at car speed. Four scenes.
local call = vise.native.call
local P = {${P.map(p=>`{${p.join(',')}}`).join(',')}}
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
`)
