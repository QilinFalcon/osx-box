-- daynight.luau: same spot, 70 s at 12:30 then 70 s at 23:30, for GPU cost.
local call = vise.native.call
local t, stage = 0.0, 0
vise.on_tick(function(dt: number)
    local ok, ped = pcall(call, "PLAYER::PLAYER_PED_ID", "->h")
    if not ok or not vise.native.handle_valid(ped) then return end
    if stage == 0 then stage = 1 vise.log("fly: PLAYER") end
    t += dt
    local function clock(h: number, name: string)
        pcall(call, "CLOCK::SET_CLOCK_TIME", "i32,i32,i32,b->", h, 30, 0, true) pcall(call, "CLOCK::PAUSE_CLOCK", "b->", true)
        vise.log("tour: SCENE " .. name)
    end
    if stage == 1 and t > 40.0 then stage = 2 clock(12, "day") end
    if stage == 2 and t > 110.0 then stage = 3 clock(23, "night") end
    if stage == 3 and t > 180.0 then stage = 4 vise.log("tour: DONE") end
end)
