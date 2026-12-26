--!native
--!strict
-- guards.volley in Luau, with a coroutine for each attack, as the Lua version's library does it.
local values = require("./values")
local DT = 1 / 60
type Mage = { amount: number, walked: number, stunned: number, gone: boolean }
type Guard = { target: Mage?, delay: number, age: number, hits: number, ready: number, glow: number, task: thread? }
local mages: { Mage }, guards: { Guard } = {}, {}
for _ = 1, #values, 2 do
    table.insert(mages, { amount = 100, walked = 0, stunned = 0, gone = false })
end
for i = 1, #values, 2 do
    table.insert(guards, { target = mages[values[i] + 1], delay = values[i + 1], age = 0, hits = 0, ready = 0, glow = 0 })
end
type Task = { co: thread, wake: number }
local tasks: { Task } = {}
local tick = 0
local function attack(g: Guard, enemy: Mage)
    if enemy.gone then
        return
    end
    g.glow += 1
    enemy.stunned += 1
    coroutine.yield(30)
    g.glow -= 1
    enemy.stunned -= 1
    if enemy.gone then
        return
    end
    enemy.amount -= 10
    g.hits += 1
end
local function update_mage(m: Mage)
    if m.stunned == 0 then
        m.walked += 2 * DT
    end
    if m.amount < 30 then
        m.amount = 100
    end
end
local function update_guard(g: Guard)
    g.age += DT
    local target = g.target
    if target and not target.gone and g.age >= g.delay and tick >= g.ready then
        g.ready = tick + 60
        local co = coroutine.create(attack)
        g.task = co
        table.insert(tasks, { co = co, wake = tick })
        coroutine.resume(co, g, target)
        tasks[#tasks].wake = tick + 30
    end
end
local function step()
    tick += 1
    for _, m in mages do
        update_mage(m)
    end
    for _, g in guards do
        update_guard(g)
    end
    local n = 0
    for i, t in tasks do
        if t.wake <= tick then
            coroutine.resume(t.co)
        end
        if coroutine.status(t.co) ~= "dead" then
            n += 1
            tasks[n] = t
        end
    end
    for i = #tasks, n + 1, -1 do
        tasks[i] = nil
    end
end
local TICKS, TIMES = TICKS_HERE, 7
for _ = 1, TIMES do
    local from = os.clock()
    for _ = 1, TICKS do
        step()
    end
    print("ns", (os.clock() - from) * 1e9 / (TICKS * 2 * #guards))
end
for i = 1, 200 do
    print("at", mages[i].amount, mages[i].walked, guards[i].hits)
end
