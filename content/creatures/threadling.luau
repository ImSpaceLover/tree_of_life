--!strict
-- The threadling keeps its distance. It backs away from you with its needle raised, stops,
-- and shoots. Come close and it runs. Corner it and it stings.
--
-- Everything is in metres in its own frame: x right, y up, -z ahead.

local NOTICE = 16 -- it notices you within this
local GIVE_UP = 30 -- and forgets you beyond this
local ANGRY = 40 -- both, while it is angry
local TEMPER = 600 -- for this many ticks after it was hurt
local NEAR = 6 -- closer than this it backs away
local FAR = 11 -- farther than this it comes after you
local STING = 1.5
local STROLL = 0.7 -- m/s
local RUN = 1.7
local TURN = 3.0 -- rad/s at most

local threadling = {}

local function clamp(x, lo, hi)
	return math.max(lo, math.min(hi, x))
end

local function wander(self, world)
	local m = self.memory
	if m.turn == nil or world.tick >= m.change then
		-- short runs and long waits
		m.turn = (world.random() - 0.5) * 2
		m.pace = if world.random() < 0.6 then 0 else STROLL
		m.change = world.tick + 60 * (1 + 3 * world.random())
	end
	self:walk(m.pace, if m.pace == 0 then 0 else m.turn)
end

function threadling.think(self, world)
	local m = self.memory
	local health = self:health()
	if m.health and health < m.health then
		m.calm = world.tick + TEMPER
	end
	m.health = health
	local angry = m.calm ~= nil and world.tick < m.calm
	if m.target == nil then
		for _, seen in world.nearby(if angry then ANGRY else NOTICE) do
			if seen.kind == "player" then
				m.target = seen
				break
			end
		end
	end
	local at = if m.target then self:pos_of(m.target) else nil
	if not at or at.distance > (if angry then ANGRY else GIVE_UP) then
		m.target = nil
		wander(self, world)
		return
	end
	local left = math.atan2(-at.x, -at.z)
	local turn = clamp(4 * left, -TURN, TURN)
	if at.distance < STING then
		self:bite()
	end
	if at.distance < NEAR then
		-- backwards, still looking at you
		self:walk(-RUN * math.max(0.2, math.cos(left)), turn)
	elseif at.distance > FAR then
		self:walk(RUN * math.max(0.1, math.cos(left)), turn)
	else
		-- sidle round you, and shoot when you are straight ahead
		if m.side == nil or world.tick >= m.change then
			m.side = if world.random() < 0.5 then -1 else 1
			m.change = world.tick + 90
		end
		self:walk(0, turn)
	end
	if math.abs(left) < 0.35 and at.distance > STING then
		self:bite()
	end
end

return threadling
