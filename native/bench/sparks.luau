--!native
--!strict
-- sparks.volley in Luau, the way the Lua version of the jump lab is written: one table for each object.
local values = require("./values")
local DT, GRAVITY, BOUNCE = 1 / 60, 10, 0.8
type Spark = { x: number, y: number, z: number, vx: number, vy: number, vz: number }
local all: { Spark } = {}
for i = 1, #values, 6 do
    table.insert(all, { x = values[i], y = values[i + 1], z = values[i + 2], vx = values[i + 3], vy = values[i + 4], vz = values[i + 5] })
end
local function update(s: Spark)
    s.vy -= GRAVITY * DT
    s.x += s.vx * DT
    s.y += s.vy * DT
    s.z += s.vz * DT
    if s.y < 0 then
        s.y = -s.y
        s.vy = -s.vy * BOUNCE
    end
end
local TICKS, TIMES = TICKS_HERE, 7
for _ = 1, TIMES do
    local from = os.clock()
    for _ = 1, TICKS do
        for _, s in all do
            update(s)
        end
    end
    print("ns", (os.clock() - from) * 1e9 / (TICKS * #all))
end
for i = 1, 200 do
    print("at", all[i].x, all[i].y, all[i].z)
end
