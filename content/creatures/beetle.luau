--!strict
-- The rhinoceros beetle plods about until you come close. Then it takes off, finds its
-- distance, and charges: straight, fast and hard to turn, so step aside. After a charge it
-- lands and gets its breath back, and that is your chance.
--
-- Saved changes are picked up while the game runs. Everything is in metres in the beetle's
-- own frame: x right, y up, -z ahead.

local NOTICE = 25 -- it notices you within this
local GIVE_UP = 60 -- and forgets you beyond this
local ANGRY = 95 -- both, while it is angry
local TEMPER = 600 -- for this many ticks after it was hurt
local HORN = 2.2 -- the horn reaches this far ahead
local WIDE = 1.2 -- and this far to the side
local STROLL = 0.7 -- m/s, on foot
local CRUISE = 6 -- m/s, in the air
local CHARGE = 10
local STEER = 0.12 -- rad/s at most while it charges
local TURN = 2.2 -- rad/s at most
local HEIGHT = 3.5 -- it flies this high
local NEAR = 8 -- it charges from between
local FAR = 16 -- these distances
local AIM = 8 -- thoughts it aims for
local REST = 150 -- ticks it rests once it is down

local beetle = {}

local function clamp(x, lo, hi)
	return math.max(lo, math.min(hi, x))
end

local function wander(self, world)
	local m = self.memory
	if m.turn == nil or world.tick >= m.change then
		m.turn = if world.random() < 0.5 then 0 else (world.random() - 0.5) * 0.8
		m.pace = if world.random() < 0.3 then 0 else STROLL
		m.change = world.tick + 60 * (2 + 4 * world.random())
	end
	self:walk(m.pace, if m.pace == 0 then 0 else m.turn)
end

-- Keep to a height over the ground.
local function hold(self, height)
	return clamp(1.5 * (height - self:height()), -4, 4)
end

local function hunt(self, world, at)
	local m = self.memory
	local flat = math.sqrt(at.x * at.x + at.z * at.z)
	local left = math.atan2(-at.x, -at.z)

	if m.charge then
		m.charge -= 1
		if at.distance < HORN and math.abs(at.x) < WIDE then
			self:bite()
			m.charge = 0
		end
		if m.charge <= 0 or at.z > 0 then
			m.charge = nil
			m.rest = world.tick + REST
			self:walk(0, 0)
			return
		end
		-- up or down so as to meet you, and hardly round
		local climb = clamp((at.y - 0.3) * CHARGE / math.max(flat, 1), -5, 5)
		self:fly(CHARGE, clamp(left, -STEER, STEER), climb)
		return
	end

	-- on the other side of the branch, or straight below: on round it
	if at.y < -(self:height() + 1.5) and flat < -1.2 * at.y then
		m.aim = nil
		self:fly(CRUISE, 0, hold(self, HEIGHT))
		return
	end

	local turn = clamp(3 * left, -TURN, TURN)
	if flat > FAR then
		m.aim = nil
		self:fly(CRUISE * math.max(0.2, math.cos(left)), turn, hold(self, HEIGHT))
	elseif flat < NEAR then
		-- back off, still looking at you
		m.aim = nil
		self:fly(-4, turn, hold(self, HEIGHT))
		m.back = (m.back or 0) + 1
		if m.back > 25 then
			-- no room there: from here, then
			m.charge = 20
			m.back = nil
		end
	else
		m.aim = if math.abs(left) < 0.15 then (m.aim or 0) + 1 else 0
		-- keep up with whoever walks away
		self:fly(clamp(flat - 10, 0, CRUISE), turn, hold(self, HEIGHT))
		if m.aim >= AIM then
			m.aim = nil
			m.back = nil
			m.charge = 25
		end
	end
end

function beetle.think(self, world)
	local m = self.memory
	local health = self:health()
	if m.health and health < m.health then
		m.calm = world.tick + TEMPER
	end
	m.health = health
	if m.rest then
		if self:flies() then
			m.rest = world.tick + REST
		end
		if world.tick < m.rest then
			self:walk(0, 0) -- in the air this lands it
			return
		end
		m.rest = nil
	end
	local range = if self.keen then 2 else 1
	local angry = m.calm ~= nil and world.tick < m.calm
	if m.target == nil then
		for _, seen in world.nearby(range * (if angry then ANGRY else NOTICE)) do
			if seen.kind == "player" then
				m.target = seen
				break
			end
		end
	end
	local at = if m.target then self:pos_of(m.target) else nil
	if at and at.distance < range * (if angry then ANGRY else GIVE_UP) then
		hunt(self, world, at)
	else
		m.target = nil
		m.charge = nil
		wander(self, world)
	end
end

return beetle
