-- night.luau: night on foot, then decals on the ground at the player, to make passes 19 and 45 run.
local call = vise.native.call
local t, stage, seen = 0.0, 0, false
local function try(...) local ok, e = pcall(call, ...) if not ok then vise.log("night: " .. tostring(e)) end return ok, e end
vise.on_tick(function(dt: number)
    local ok, ped = pcall(call, "PLAYER::PLAYER_PED_ID", "->h")
    if not ok or not vise.native.handle_valid(ped) then return end
    t += dt
    if stage == 0 and t > 1.0 then
        stage = 1 try("CLOCK::SET_CLOCK_TIME", "i32,i32,i32,b->", 23, 30, 0, true) try("CLOCK::PAUSE_CLOCK", "b->", true) vise.log("night: SET")
    end
end)
