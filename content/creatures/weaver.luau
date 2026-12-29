--!strict
-- The weaver hunts. It comes for you round the branch, throws silk that binds you when you
-- are a few steps away, and bites. It never leaves its silk for long.
--
-- Everything is in metres in its own frame: x right, y up, -z ahead.

local NOTICE = 22 -- it notices you within this
local GIVE_UP = 40 -- and forgets you beyond this
local ANGRY = 95 -- both, while it is angry
local TEMPER = 600 -- for this many ticks after it was hurt
local ARM = 2.4 -- it stops this far from you
local BITE = 3.4 -- and bites within this
local STROLL = 0.6 -- m/s
local THROW = 12 -- and throws silk within this
local CHASE = 1.8 -- faster than you walk, slower than you sprint
local TURN = 2.0 -- rad/s at most

local weaver = {}

local function clamp(x, lo, hi)
	return math.max(lo, math.min(hi, x))
end

local function wander(self, world)
	local m = self.memory
	if m.turn == nil or world.tick >= m.change then
		-- a while straight on, a while in a bend, now and then a rest
		m.turn = if world.random() < 0.4 then 0 else (world.random() - 0.5) * 1.2
		m.pace = if world.random() < 0.15 then 0 else STROLL
		m.change = world.tick + 60 * (2 + 4 * world.random())
	end
	self:walk(m.pace, if m.pace == 0 then 0 else m.turn)
end

local function chase(self, at)
	local m = self.memory
	local flat = math.sqrt(at.x * at.x + at.z * at.z)
	if at.y < -1 and flat < -0.8 * at.y then
		-- You are on the other side of the branch. Any way round will do, but not along
		-- it: if a way leads away from you, try the one across it.
		if m.nearest == nil or at.distance < m.nearest then
			m.nearest = at.distance
		end
		if m.across then
			m.across -= 1
			self:walk(0.3, TURN)
			if m.across <= 0 then
				m.across = nil
				m.nearest = at.distance
			end
		elseif at.distance > m.nearest + 0.5 then
			m.across = 8 -- a quarter turn takes this many thoughts
		else
			self:walk(CHASE, 0)
		end
		return
	end
	m.nearest = nil
	m.across = nil
	local left = math.atan2(-at.x, -at.z)
	local turn = clamp(3 * left, -TURN, TURN)
	if at.distance < ARM then
		self:walk(0, turn)
	else
		-- turn first, then run
		self:walk(CHASE * math.max(0.1, math.cos(left)), turn)
	end
end

function weaver.think(self, world)
	local m = self.memory
	local health = self:health()
	if m.health and health < m.health then
		m.calm = world.tick + TEMPER
	end
	m.health = health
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
		local left = math.abs(math.atan2(-at.x, -at.z))
		if at.distance < BITE or (at.distance < THROW and left < 0.4) then
			self:bite()
		end
		chase(self, at)
	else
		m.target = nil
		wander(self, world)
	end
end

return weaver
