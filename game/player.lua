---@class Player : Object
local Player = define("Player", {
    run_speed = 6,       -- meters per second
    jump_speed = 7.5,    -- meters per second
    gravity = 20,        -- meters per second squared
    dash_distance = 0.9, -- meters
    dash_time = 0.15,    -- seconds
    coyote_time = 0.10,  -- seconds. Can still jump after leaving a ledge
    jump_buffer = 0.12,  -- seconds. An early press still counts
})

function Player:created()
    self.last_on_ground = Stopwatch()
    self.last_jump_press = Stopwatch()
end

function Player:update(input)
    local body = self.body
    body.gravity = self.gravity
    body:run(input.move * self.run_speed)

    if body.on_ground then self.last_on_ground:restart() end
    if input.jump.pressed then self.last_jump_press:restart() end

    local can_jump = self.last_on_ground:within(self.coyote_time)
    local wants_jump = self.last_jump_press:within(self.jump_buffer)
    if can_jump and wants_jump then
        body.velocity.y = self.jump_speed
        self.last_on_ground:clear()
        self.last_jump_press:clear()
    end

    if input.dash.pressed and not input.move:is_zero() then
        self:start("dash", input.move:direction())
    end
end

function Player:dash(direction)
    self.body:slide(direction * self.dash_distance, self.dash_time)
end
