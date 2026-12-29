-- decal.luau: places decals at the player's feet for 25 s so a capture catches pass 45. Vectors are packed: x|y in one cell, z in the next.
local call = vise.native.call
local t, n, last, types = 0.0, 0, 0.0, { 1010, 1110, 4010, 4020, 9000, 3020 }
local function bits(f: number): number return string.unpack("<I4", string.pack("<f", f)) end
local function xy(x: number, y: number): number return bits(y) * 4294967296 + bits(x) end
local sig = "i32,u64,u64,u64,u64,u64,u64,f32,f32,f32,f32,f32,f32,f32,f32,i32,i32,b,i32->i32"
local bad = 0
vise.on_tick(function(dt: number)
    if t > 26.0 or bad > 2 then return end
    local ok, ped = pcall(call, "PLAYER::PLAYER_PED_ID", "->h")
    if not ok or not vise.native.handle_valid(ped) then return end
    t += dt
    if t < 1.0 or t - last < 0.1 then return end
    last = t n += 1
    local _, x, y, z = pcall(call, "ENTITY::GET_ENTITY_COORDS", "h,b->v3", ped, true)
    if type(x) ~= "number" then x, y, z = x.x, x.y, x.z end
    local kind = types[(n // 8) % #types + 1]
    local okd, r = pcall(call, "GRAPHICS::ADD_DECAL", sig, kind, xy(x + (n % 5) * 0.6, y), bits(z), 0, bits(-1.0), bits(1.0), 0, 1.2, 1.2, 0.6, 0.0, 0.0, 1.0, 20.0, 0.0, 0, 0, false, 0)
    if not okd then bad += 1 end
    if n % 8 == 0 or not okd then vise.log(string.format("decal: type %d -> %s %s", kind, tostring(okd), tostring(r))) end
end)
