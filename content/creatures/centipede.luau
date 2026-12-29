--!strict
-- The centipede never stands still for long. It runs at you, bites as it comes past, runs
-- on and comes round again. It can't turn on the spot: its body has to follow its head.
--
-- Saved changes are picked up while the game runs. Everything is in metres in the frame of
-- its head: x right, y up, -z ahead.

local NOTICE = 30 -- it notices you within this
local GIVE_UP = 50 -- and forgets you beyond this
local ANGRY = 95 -- both, while it is angry
local TEMPER = 600 -- for this many ticks after it was hurt
local BITE = 2.1 -- it bites within this
local STROLL = 1.2 -- m/s
local CHASE = 2.2 -- faster than you walk, slower than you sprint
local TURN = 2.4 -- rad/s at most
local PAST = 26 -- it runs on for this many thoughts after a bite

local centipede = {}

local function clamp(x, lo, hi)
	return math.max(lo, math.min(hi, x))
end

local function wander(self, world)
	local m = self.memory
	if m.turn == nil or world.tick >= m.change then
		m.turn = (world.random() - 0.5) * 1.6
		m.change = world.tick + 60 * (1 + 3 * world.random())
	end
	-- it winds its way
	self:walk(STROLL, m.turn + 0.5 * math.sin(world.tick / 25))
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
			self:walk(CHASE, 1.6)
			if m.across <= 0 then
				m.across = nil
				m.nearest = at.distance
			end
		elseif at.distance > m.nearest + 0.5 then
			m.across = 10 -- a quarter turn takes this many thoughts
		else
			self:walk(CHASE, 0)
		end
		return
	end
	m.nearest = nil
	m.across = nil
	if m.past then
		m.past -= 1
		if m.past <= 0 then
			m.past = nil
		end
		self:walk(CHASE, 0.4 * math.sin(self:health()))
		return
	end
	local left = math.atan2(-at.x, -at.z)
	if math.abs(left) > 1.2 and flat < 3.5 then
		-- too close to get round to you: make room first
		self:walk(CHASE, 0)
	else
		self:walk(CHASE, clamp(4 * left, -TURN, TURN))
	end
end

function centipede.think(self, world)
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
		if at.distance < BITE and m.past == nil then
			self:bite()
			m.past = PAST
		end
		chase(self, at)
	else
		m.target = nil
		wander(self, world)
	end
end

return centipede
