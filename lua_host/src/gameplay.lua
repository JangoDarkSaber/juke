--- The gameplay library. It gives game/player.lua its functions, runs what it starts,
--- and swaps in an edited file while everything stays where it is.
--- It knows nothing about Bevy: src/world.rs calls the functions in `world`, at the end of this file.

local world = { tick = 0, hz = 60 }
local info = {} -- [object] = { name, class, tasks }. An object that is gone has no entry.
local specs = setmetatable({}, { __mode = "k" }) -- [class] = { kind, defaults, remembers, renamed, lines }
local kinds = {} -- [metatable] = the name of the library's own kinds of value
local objects, tasks, messages, history = {}, {}, {}, {}
local version -- the file that is running: { classes, locals, source }
local loading -- the file being checked, while it runs for the first time
local running -- the task whose code is running now

local LAST_MESSAGES, LAST_HISTORY = 200, 50

--- Goes up with every call into game code and every object handled, so the host can tell endless work from a lot of work.
calls = 0

local reported = {} -- faults since the last save. The same one in every tick is reported once.
local function say(fault, text)
    text = tostring(text):gsub("^runtime error: ", "")
    if fault and reported[text] then return end
    reported[text] = fault
    if #messages < LAST_MESSAGES then messages[#messages + 1] = { fault = fault, text = text } end
end

--- Whenever the library acts without being asked, it writes down what it did and why.
local function remember(text, ...)
    history[#history + 1] = ("tick %d: " .. text):format(world.tick, ...)
    if #history > LAST_HISTORY then table.remove(history, 1) end
end

local function ticks(seconds)
    if type(seconds) ~= "number" or not (seconds >= 0 and seconds < 1e6) then
        error("a time in seconds is needed here, but this is " .. tostring(seconds), 3)
    end
    return math.max(1, math.ceil(seconds * world.hz - 1e-3))
end

----------------------------------------------------------------------------------------------------
-- Values

local Vec = {}
Vec.__index, kinds[Vec] = Vec, "vec"
local function vec(x, y, z) return setmetatable({ x = x or 0, y = y or 0, z = z or 0 }, Vec) end
function Vec.__add(a, b) return vec(a.x + b.x, a.y + b.y, a.z + b.z) end
function Vec.__sub(a, b) return vec(a.x - b.x, a.y - b.y, a.z - b.z) end
function Vec.__unm(a) return vec(-a.x, -a.y, -a.z) end
function Vec.__mul(a, b)
    if type(a) == "number" then a, b = b, a end
    return vec(a.x * b, a.y * b, a.z * b)
end
function Vec.__eq(a, b) return a.x == b.x and a.y == b.y and a.z == b.z end
function Vec:is_zero() return self.x == 0 and self.y == 0 and self.z == 0 end
function Vec:length() return math.sqrt(self.x ^ 2 + self.y ^ 2 + self.z ^ 2) end
function Vec:direction() return self:is_zero() and vec() or self * (1 / self:length()) end

--- Clocks count whole ticks, so rounding can never cost the player the last one.
local Stopwatch = {}
Stopwatch.__index, kinds[Stopwatch] = Stopwatch, "Stopwatch"
function Stopwatch:restart() self.started = world.tick end
function Stopwatch:clear() self.started = -math.huge end
function Stopwatch:within(seconds) return world.tick - self.started <= seconds * world.hz + 0.5 end

local Countdown = {}
Countdown.__index, kinds[Countdown] = Countdown, "Countdown"
function Countdown:start(seconds) self.ends = world.tick + ticks(seconds) end
function Countdown:finished() return world.tick >= self.ends end

--- Temporary multipliers. Adding one under the same name again replaces it, so it never counts twice.
local Boost = {}
Boost.__index, kinds[Boost] = Boost, "Boost"
function Boost:add(name, amount, seconds) self.active[name] = { amount = amount, ends = world.tick + ticks(seconds) } end
function Boost:amount()
    local total = 1
    for name, boost in pairs(self.active) do
        if world.tick < boost.ends then total = total * boost.amount else self.active[name] = nil end
    end
    return total
end

----------------------------------------------------------------------------------------------------
-- Functions that take time

local tidying = false
--- Runs what a task left to tidy up. That code belongs to no task, so it cannot wait, and it may not start anything:
--- if it started the same function again, there would be two of them.
local function tidy(task)
    local before, was_tidying = running, tidying
    running, tidying = nil, true
    while #task.on_stop > 0 do
        local ok, message = xpcall(table.remove(task.on_stop), debug.traceback)
        if not ok then say(true, message) end
    end
    running, tidying = before, was_tidying
end
local function wait(count)
    if not running then error("this takes time, so it only works in a function that was started with start or loop", 3) end
    coroutine.yield(count)
end

local function finish(task, why)
    if task.done then return end
    task.done = true
    if info[task.owner].tasks[task.name] == task then info[task.owner].tasks[task.name] = nil end
    tidy(task)
    if task.thread and coroutine.status(task.thread) == "suspended" then coroutine.close(task.thread) end
    if why then remember("%s on %s stopped: %s", task.name, task.owner_name, why) end
end

local function resume(task, ...)
    local before = running
    running, calls = task, calls + 1
    local ok, wait = coroutine.resume(task.thread, ...)
    running = before
    if task.done then -- it stopped itself
        if coroutine.status(task.thread) == "suspended" then coroutine.close(task.thread) end
    elseif not ok then
        say(true, debug.traceback(task.thread, wait))
        finish(task, "an error")
    elseif coroutine.status(task.thread) ~= "dead" then
        task.wake = world.tick + wait
    elseif task.again and task.wake then
        -- the next round of a loop, always with the newest code
        tidy(task)
        task.thread, task.wake = nil, nil
    elseif task.again then
        say(true, ("%s on %s must sleep or move at least once in each round"):format(task.name, task.owner_name))
        finish(task, "it never waits")
    else
        finish(task)
    end
end

local function run(task)
    task.class = info[task.owner].class
    local action = rawget(task.class, task.name)
    if not action then return finish(task, "an edit removed it") end
    task.thread = coroutine.create(action)
    resume(task, task.owner, table.unpack(task.args, 1, task.args.n))
end

local function begin(self, name, again, ...)
    if tidying then error("on_stop is for tidying up, so it cannot start " .. tostring(name), 3) end
    local owner = info[self]
    if type(rawget(owner.class, name)) ~= "function" then
        error(("%s has no function called %s"):format(specs[owner.class].kind, tostring(name)), 3)
    end
    if owner.tasks[name] then finish(owner.tasks[name], "it was started again") end
    local task =
        { owner = self, owner_name = owner.name, name = name, again = again, args = table.pack(...), on_stop = {} }
    owner.tasks[name] = task
    tasks[#tasks + 1] = task
    run(task)
end

--- What every object can do.
local Object = {}
--- Runs a function of this object that takes time. It runs at once, up to its first wait.
--- Starting one that is already running starts it over. It stops if this object, or any object given to it, is gone.
function Object:start(name, ...) begin(self, name, false, ...) end
--- Like start, but runs it again whenever it ends. Each round uses the newest version of the file.
function Object:loop(name, ...) begin(self, name, true, ...) end
function Object:stop(name)
    local task = info[self].tasks[name]
    if task then finish(task, "it was told to") end
end

local function sleep(seconds)
    if not running then error("sleep only works in a function that was started with start or loop", 2) end
    coroutine.yield(ticks(seconds))
end
--- Runs when the current function ends, however it ends.
local function on_stop(action)
    if not running then error("on_stop only works in a function that was started with start or loop", 2) end
    table.insert(running.on_stop, action)
    if running.done then tidy(running) end -- it stopped itself, and is on its last lines
end

----------------------------------------------------------------------------------------------------
-- Bodies. The library works out the movement for each tick, and the host carries it out.

local Body = {}
kinds[Body] = "Body"
function Body.__index(body, key)
    if key == "position" then return vec(body.x, body.y, body.z) end
    return Body[key] or error("a body has no " .. tostring(key), 2)
end
local function new_body()
    return setmetatable({
        velocity = vec(), push = vec(), gravity = 0, on_ground = false, mover = false,
        x = 0, y = 0, z = 0, dx = 0, dy = 0, dz = 0,
    }, Body)
end
--- Sideways speed for this tick.
function Body:run(velocity) self.velocity.x, self.velocity.z = velocity.x, velocity.z end
--- Moves this far in this tick, on top of any other movement.
function Body:move(distance) self.push = self.push + distance end
--- Slides quickly at first and slows down, on top of any other movement.
function Body:slide(distance, seconds)
    local n, done = ticks(seconds), 0
    for k = 1, n do
        local t = math.min(1, k / (seconds * world.hz))
        local reached = 1 - (1 - t) ^ 2
        self:move(distance * (reached - done))
        done = reached
        wait(1)
    end
end
--- Moves to a place at a steady speed. The newest move wins.
function Body:move_to(place, seconds)
    if self.mover and self.mover ~= running then finish(self.mover, "another move took over") end
    self.mover = running
    for left = ticks(seconds), 1, -1 do
        self:move((place - self.position) * (1 / left))
        wait(1)
    end
    self.mover = false
end

local function travel(body, dt)
    local velocity, push = body.velocity, body.push
    if body.on_ground and velocity.y < 0 then velocity.y = 0 end
    -- Fall at the average of this tick's start and end speeds, so the tick rate cannot change a jump
    local fall = body.gravity * dt
    body.dx = velocity.x * dt + push.x
    body.dy = (velocity.y - fall * 0.5) * dt + push.y
    body.dz = velocity.z * dt + push.z
    velocity.y = velocity.y - fall
    if push.x ~= 0 or push.y ~= 0 or push.z ~= 0 then body.push = vec() end
end

----------------------------------------------------------------------------------------------------
-- Kinds of object

local function kind(value)
    if type(value) ~= "table" then return type(value) end
    return kinds[getmetatable(value)] or info[value] and "object" or "table"
end

--- `defaults` are shared by every object of this kind. `options.renamed` keeps values when a name changes.
local function define(name, defaults, options)
    if not loading then error("define only works at the top of the file", 2) end
    if loading.classes[name] then error(name .. " is defined twice", 2) end
    local class = {}
    local spec = { kind = name, defaults = {}, remembers = {}, renamed = options and options.renamed or {} }
    specs[class] = spec
    for key, value in pairs(defaults or {}) do
        if type(value) == "table" then
            error(("%s would be shared by every %s. Set it in %s:created() instead"):format(key, name, name), 2)
        end
        spec.defaults[key], class[key] = value, value
    end
    class.__index = class
    -- Mistyped names must not turn into silent nils or new fields
    function class.__newindex(object, key, value)
        if spec.remembers[key] or spec.defaults[key] ~= nil then return rawset(object, key, value) end
        error(("%s has no %s. Give it a starting value in %s:created()"):format(name, tostring(key), name), 2)
    end
    loading.classes[name] = class
    return setmetatable(class, {
        __index = function(_, key)
            if Object[key] then return Object[key] end
            if not spec.remembers[key] then error(("%s has no %s"):format(name, tostring(key)), 2) end
        end,
    })
end

--- Runs created() on a stand-in, to learn what an object of this kind remembers and how each value starts.
local function starting_values(class, real_body)
    local body = new_body()
    body.x, body.y, body.z = real_body.x, real_body.y, real_body.z
    local values, remembers, nothing = {}, {}, function() end
    local stand_in = setmetatable({}, {
        __index = function(_, key)
            if remembers[key] then return values[key] end
            if key == "body" then return body end
            if key == "start" or key == "loop" then return nothing end
            return class[key]
        end,
        __newindex = function(_, key, value)
            values[key], remembers[key] = value, kind(value)
        end,
    })
    local created = rawget(class, "created")
    if created then created(stand_in) end
    for key, what in pairs(remembers) do
        if what == "function" then
            error(("%s.%s would keep its old code after an edit. Write it as function %s:%s() instead")
                :format(specs[class].kind, key, specs[class].kind, key), 0)
        end
    end
    return values, remembers
end

local function exists(object) return object ~= nil and info[object] ~= nil end

----------------------------------------------------------------------------------------------------
-- Loading a file, and swapping it in

local function log(...)
    local parts = table.pack(...)
    for i = 1, parts.n do parts[i] = tostring(parts[i]) end
    say(false, table.concat(parts, " "))
end

--- Everything a game file can see. Files, processes, raw coroutines and loading code are left out on purpose.
local available = {
    define = define, exists = exists, sleep = sleep, on_stop = on_stop, vec = vec, log = log, print = log,
    Stopwatch = function() return setmetatable({ started = -math.huge }, Stopwatch) end,
    Countdown = function() return setmetatable({ ends = -math.huge }, Countdown) end,
    Boost = function() return setmetatable({ active = {} }, Boost) end,
    math = math, string = string, table = table, pairs = pairs, ipairs = ipairs, next = next, select = select,
    type = type, tostring = tostring, tonumber = tonumber, error = error, assert = assert, pcall = pcall,
    setmetatable = setmetatable, getmetatable = getmetatable,
}

--- Tables are compared by what is in them. Objects and classes are only ever compared by identity.
local function is_data(value) return type(value) == "table" and not info[value] and not specs[value] end
local function copy(value, made)
    if not is_data(value) then return value end
    made = made or {}
    if not made[value] then
        made[value] = {}
        for k, v in next, value do made[value][k] = copy(v, made) end
    end
    return made[value]
end
local function same(a, b, seen)
    if not (is_data(a) and is_data(b)) then return rawequal(a, b) end
    seen = seen or {}
    if seen[a] == b then return true end
    seen[a] = b
    for k, v in next, a do if not same(v, rawget(b, k), seen) then return false end end
    for k in next, b do if rawget(a, k) == nil then return false end end
    return true
end

--- Finds the file's own local variables, by looking at what its functions use.
local function find_locals(action, found, seen)
    if seen[action] then return end
    seen[action] = true
    for i = 1, math.huge do
        local name, value = debug.getupvalue(action, i)
        if not name then return end
        if type(value) == "function" then
            if debug.getinfo(value, "S").source == debug.getinfo(action, "S").source then
                find_locals(value, found, seen)
            end
        elseif name ~= "_ENV" and not specs[value] and not found[name] then
            found[name] = { action = action, index = i, kind = kind(value), first = copy(value) }
        end
    end
end

--- Runs a file by itself, without touching the game. Raises an error if anything is wrong with it.
local function check(source, name)
    local env = setmetatable({}, {
        __index = function(_, key)
            return available[key] or error(tostring(key) .. " is not defined", 2)
        end,
        __newindex = function(_, key)
            error(('%s is not defined. Write "local" in front to make it'):format(tostring(key)), 2)
        end,
    })
    local chunk, message = load(source, "=" .. name, "t", env)
    if not chunk then error(message, 0) end
    loading = { classes = {}, locals = {} }
    local ok, problem = pcall(chunk)
    local new = loading
    loading = nil
    if not ok then error(problem, 0) end
    local lines, seen = {}, {}
    for line in (source .. "\n"):gmatch("(.-)\r?\n") do lines[#lines + 1] = line end
    for _, class in pairs(new.classes) do
        local spec = specs[class]
        local _, remembers = starting_values(class, new_body())
        spec.remembers, spec.lines = remembers, lines
        for _, to in pairs(spec.renamed) do
            if not remembers[to] and spec.defaults[to] == nil then
                error(("renamed mentions %s, but %s does not have it"):format(tostring(to), spec.kind), 0)
            end
        end
        for _, action in pairs(class) do
            if type(action) == "function" and action ~= class.__newindex then find_locals(action, new.locals, seen) end
        end
    end
    return new
end

local function text_of(class, name)
    local action = rawget(class, name)
    if type(action) ~= "function" then return nil end
    local at = debug.getinfo(action, "S")
    return table.concat(specs[class].lines, "\n", at.linedefined, at.lastlinedefined)
end

--- Names that running code may still use, but that the new class no longer has in the same form.
local function lost_names(old_class, new_class)
    local old, new, lost = specs[old_class], specs[new_class], {}
    for key, was in pairs(old.remembers) do
        if new.remembers[key] ~= was then lost[key] = new.remembers[key] and "changed" or "removed" end
    end
    for key, value in pairs(old.defaults) do
        local now = new.defaults[key]
        if type(now) ~= type(value) and not new.remembers[key] then lost[key] = now ~= nil and "changed" or "removed" end
    end
    for key, value in next, old_class do
        if type(value) == "function" and key ~= "__newindex" and type(rawget(new_class, key)) ~= "function" then
            lost[key] = "removed"
        end
    end
    return lost
end

--- What one object has to change to fit the new class. Nothing is touched yet.
local function plan(object, new_class, lost)
    local old, new, set, clear = specs[info[object].class], specs[new_class], {}, {}
    local values = starting_values(new_class, object.body)
    for key, wanted in pairs(new.remembers) do
        local live = rawget(object, key)
        if not old.remembers[key] and live == nil then
            set[key] = values[key] -- new, or shared by all until now
        elseif lost[key] and kind(live) ~= wanted then
            clear[key], set[key] = true, values[key]
        end
    end
    for key in pairs(old.remembers) do if not new.remembers[key] then clear[key] = true end end
    for key in pairs(old.defaults) do if lost[key] then clear[key] = true end end
    for from, to in pairs(new.renamed) do
        local live = rawget(object, from)
        if live ~= nil and not old.remembers[to] and old.defaults[to] == nil then
            local wanted = new.remembers[to] or type(new.defaults[to])
            if kind(live) ~= wanted and wanted ~= "nil" then
                error(("%s.%s is a %s, so it cannot become %s, which is a %s")
                    :format(new.kind, from, kind(live), to, wanted), 0)
            end
            set[to] = live
        end
    end
    return { object = object, class = new_class, set = set, clear = clear }
end

--- Checks everything first, then changes everything together, or changes nothing.
local function swap_in(new)
    local plans, lost, changes, kept = {}, {}, {}, {}
    for _, object in ipairs(objects) do
        calls = calls + 1
        local class = info[object].class
        local new_class, name = new.classes[specs[class].kind], specs[class].kind
        if not new_class then return "refused", name .. " is still used by objects in the level" end
        lost[new_class] = lost[new_class] or lost_names(class, new_class)
        local what = next(lost[new_class])
        for _, task in pairs(info[object].tasks) do
            if what and task.thread then -- a loop between two rounds is not in the middle of anything
                return "waiting", ('%s.%s is still used by "%s", which is running on %s. This will go in when it finishes.')
                    :format(name, what, task.name, info[object].name)
            end
        end
        plans[#plans + 1] = plan(object, new_class, lost[new_class])
    end
    for name, was in pairs(version.locals) do
        local now, _, value = new.locals[name], debug.getupvalue(was.action, was.index)
        if not same(value, was.first) then -- the game changed it while playing, so it is state
            kept[name] = { now = now and now.kind == kind(value) and now, value = value, first = was.first }
        end
    end

    -- Nothing below can fail.
    for _, p in ipairs(plans) do
        calls = calls + 1
        for key in pairs(p.clear) do rawset(p.object, key, nil) end
        for key, value in pairs(p.set) do rawset(p.object, key, value) end
        info[p.object].class = p.class
        setmetatable(p.object, p.class)
    end
    for name, k in pairs(kept) do
        if k.now then
            debug.setupvalue(k.now.action, k.now.index, k.value)
            k.now.first = k.first
        else
            say(false, name .. " had changed while playing, and its value is lost")
        end
    end
    for name, class in pairs(new.classes) do
        local spec, was = specs[class], version.classes[name]
        for key, value in pairs(spec.defaults) do
            local before = was and specs[was].defaults[key]
            if type(value) == "number" and type(before) == "number" and value ~= before then
                changes[#changes + 1] = { name = key, from = before, to = value }
            end
        end
        for key, how in pairs(lost[class] or {}) do
            if how == "changed" then
                say(false, ("%s.%s is now a %s and starts over")
                    :format(name, key, spec.remembers[key] or type(spec.defaults[key])))
            end
        end
    end
    for _, task in ipairs(tasks) do
        if not task.done and not task.again and not task.stale
            and text_of(task.class, task.name) ~= text_of(info[task.owner].class, task.name) then
            task.stale = world.tick
        end
    end
    version, reported = new, {}
    table.sort(changes, function(a, b) return a.name < b.name end)
    return "live", changes
end

----------------------------------------------------------------------------------------------------
-- What the host calls

--- Returns "live" and a list of changed numbers, "waiting" and a reason, or "refused" and a reason.
function world.load(source, name)
    world.waiting = false
    local ok, new = pcall(check, source, name)
    if not ok then return "refused", new end
    if not version then
        version = new
        return "live", {}
    end
    local fine, result, detail = pcall(swap_in, new)
    if not fine then return "refused", result end
    world.waiting = result == "waiting"
    return result, detail
end

function world.spawn(class_name, name)
    local class = version.classes[class_name]
    if not class then return nil end
    local object = setmetatable({ body = new_body() }, class)
    info[object] = { name = name, class = class, tasks = {} }
    objects[#objects + 1] = object
    local created = rawget(class, "created")
    if created then
        local ok, message = xpcall(created, debug.traceback, object)
        if not ok then say(true, message) end
    end
    return object, object.body
end

function world.remove(object)
    if not info[object] then return end
    local name = info[object].name
    for _, task in ipairs(tasks) do
        local uses = task.owner == object
        for i = 1, task.args.n do uses = uses or rawequal(task.args[i], object) end
        if uses and not task.done then finish(task, name .. " is gone") end
    end
    info[object] = nil
    for i, other in ipairs(objects) do
        if other == object then
            table.remove(objects, i)
            break
        end
    end
    -- Anything that still holds it gets a clear error instead of old numbers
    for key in pairs(object) do object[key] = nil end
    local function gone() error(name .. " is gone. Check exists() first", 2) end
    setmetatable(object, { __index = gone, __newindex = gone })
end

--- One tick: every update in order, then whatever is due, then movement.
function world.step(input)
    world.tick = world.tick + 1
    local dt = 1 / world.hz
    for i = 1, #objects do
        local object = objects[i]
        local update = rawget(info[object].class, "update")
        if update then
            calls = calls + 1
            local ok, message = xpcall(update, debug.traceback, object, input, dt)
            if not ok then say(true, message) end
        end
    end
    for i = 1, #tasks do
        local task = tasks[i]
        if task.done then
        elseif not task.thread then
            if not world.waiting then run(task) end -- the next round of a loop
        elseif task.wake <= world.tick then
            resume(task)
            if task.again and not task.thread and not task.done and not world.waiting then run(task) end
        elseif task.stale and world.tick - task.stale > 5 * world.hz then
            task.stale = nil
            say(false, ("%s on %s is still running the code from before the edit. Use loop so that edits can reach it")
                :format(task.name, task.owner_name))
        end
    end
    local kept = 0
    for i = 1, #tasks do
        local task = tasks[i]
        if not task.done then
            kept = kept + 1
            tasks[kept] = task
        end
    end
    for i = #tasks, kept + 1, -1 do tasks[i] = nil end
    for i = 1, #objects do
        calls = calls + 1
        -- One object with a broken speed must not stop the others
        local object = objects[i]
        if not pcall(travel, object.body, dt) then
            say(true, info[object].name .. " cannot move, because its velocity or gravity is not a number")
            object.body.velocity, object.body.push, object.body.gravity = vec(), vec(), 0
            object.body.dx, object.body.dy, object.body.dz = 0, 0, 0
        end
    end
end

--- The value an object uses, and whether it is the object's own.
function world.tuned(object, name)
    local own = rawget(object, name)
    if own ~= nil then return own, true end
    return specs[info[object].class].defaults[name], false
end
function world.set_own(object, name, value) rawset(object, name, value) end

function world.take_messages()
    local all = messages
    messages = {}
    return all
end
--- What the library did by itself lately, for finding out why something happened.
function world.history() return table.concat(history, "\n") end
function world.input(x, y, jump, dash)
    return { move = vec(x, 0, y), jump = { pressed = jump }, dash = { pressed = dash } }
end

for name, action in pairs(world) do
    if type(action) == "function" then
        world[name] = function(...)
            calls = calls + 1
            return action(...)
        end
    end
end

return world
