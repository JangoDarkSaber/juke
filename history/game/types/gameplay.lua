---@meta
-- What game/player.lua can use, written for the editor. The Lua language server and EmmyLua read it to complete names
-- and underline mistakes. The game itself never loads this file. The code is in lua_host/src/gameplay.lua.

---@class Vec
---@field x number
---@field y number up
---@field z number
---@operator add(Vec): Vec
---@operator sub(Vec): Vec
---@operator unm: Vec
---@operator mul(number): Vec
local Vec = {}
---@return boolean
function Vec:is_zero() end
---@return number
function Vec:length() end
---The same direction with a length of 1, or zero if there is none
---@return Vec
function Vec:direction() end

---@class Body
---@field velocity Vec meters per second
---@field position Vec meters. Only for reading
---@field on_ground boolean
---@field gravity number meters per second squared
local Body = {}
---Sideways speed for this tick
---@param velocity Vec
function Body:run(velocity) end
---Moves this far in this tick, on top of any other movement
---@param distance Vec
function Body:move(distance) end
---Slides quickly at first and slows down. Waits until it is done
---@param distance Vec
---@param seconds number
function Body:slide(distance, seconds) end
---Moves to a place at a steady speed. The newest move wins. Waits until it is done
---@param place Vec
---@param seconds number
function Body:move_to(place, seconds) end

---@class Object
---@field body Body
local Object = {}
---Runs a function of this object that takes time. Starting it again starts it over.
---It stops if this object, or any object given to it, is gone
---@param name string
function Object:start(name, ...) end
---Runs a function again and again. Each round uses the newest version of the file
---@param name string
function Object:loop(name, ...) end
---@param name string
function Object:stop(name) end

---@class Button
---@field pressed boolean true for the one tick when the button goes down
---@class Input
---@field move Vec from -1 to 1
---@field jump Button
---@field dash Button

---@class Stopwatch
local StopwatchMethods = {}
function StopwatchMethods:restart() end
function StopwatchMethods:clear() end
---Whether it was restarted at most this long ago. False if it never was
---@param seconds number
---@return boolean
function StopwatchMethods:within(seconds) end

---@class Countdown
local CountdownMethods = {}
---@param seconds number
function CountdownMethods:start(seconds) end
---@return boolean
function CountdownMethods:finished() end

---@class Boost
local BoostMethods = {}
---The same name again replaces the earlier one
---@param name string
---@param amount number
---@param seconds number
function BoostMethods:add(name, amount, seconds) end
---@return number
function BoostMethods:amount() end

---Makes a kind of object. `defaults` are shared by all of them, and an object can have its own value instead
---@generic T
---@param name string
---@param defaults? T
---@param options? { renamed: table<string, string> }
---@return T
function define(name, defaults, options) end
---@param object? Object
---@return boolean
function exists(object) end
---Waits. Only in a function that was started with start or loop
---@param seconds number
function sleep(seconds) end
---Runs when the current function ends, however it ends
---@param action fun()
function on_stop(action) end
function log(...) end
---@param x? number
---@param y? number up
---@param z? number
---@return Vec
function vec(x, y, z) end
---@return Stopwatch
function Stopwatch() end
---@return Countdown
function Countdown() end
---@return Boost
function Boost() end
