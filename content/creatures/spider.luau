--!strict
-- The spider wanders. When you come close it comes for you, round the branch if it has
-- to, stops at arm's length and bites. When you are far away it loses interest, unless
-- something has just hurt it.
--
-- Saved changes are picked up while the game runs. Everything is in metres in the
-- spider's own frame: x right, y up, -z ahead.

local NOTICE = 25 -- it notices you within this
local GIVE_UP = 40 -- and forgets you beyond this
local ANGRY = 95 -- both, while it is angry
local TEMPER = 600 -- for this many ticks after it was hurt
local ARM = 1.8 -- it stops this far from you
local BITE = 2.6 -- and bites within this
local STROLL = 0.8 -- m/s
local CHASE = 1.9 -- faster than you walk, slower than you sprint
local TURN = 2.0 -- rad/s at most

local spider = {}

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

function spider.think(self, world)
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
		if at.distance < BITE then
			self:bite()
		end
		chase(self, at)
	else
		m.target = nil
		wander(self, world)
	end
end

return spider
