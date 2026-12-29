--!strict
-- The mayfly sits where a current goes through the bark, its head to the flow and its
-- wings up. It is shy: when you come close it flits away. Hurt it, and it flees into the
-- current and stays high up in it until it feels safe.
--
-- Everything is in metres in its own frame: x right, y up, -z ahead.

local SHY = 7 -- it flits away from whoever is within this
local HOP = 100 -- for so many ticks
local AFRAID = 420 -- it flees for so many ticks after it was hurt
local FLIT = 5 -- m/s
local FLEE = 8
local HIGH = 26 -- so high up the current it flees
local STRAY = 45 -- it walks back when it sits farther than this from the current
local TURN = 2.6 -- rad/s at most

local mayfly = {}

local function clamp(x, lo, hi)
	return math.max(lo, math.min(hi, x))
end

local function hold(self, height)
	return clamp(1.5 * (height - self:height()), -4, 6)
end

-- So far to the left it has to turn to face x, z.
local function left(x, z)
	return math.atan2(-x, -z)
end

local function flee(self, current)
	if current and current.distance > 4 and self:height() < HIGH - 4 then
		local pace = if math.abs(left(current.x, current.z)) < 1 then FLEE else 2
		self:fly(pace, clamp(3 * left(current.x, current.z), -TURN, TURN), hold(self, HIGH))
	else
		-- round and round in it
		self:fly(FLIT, 1.1, hold(self, HIGH))
	end
end

function mayfly.think(self, world)
	local m = self.memory
	local health = self:health()
	if m.health and health < m.health then
		m.afraid = world.tick + AFRAID
	end
	m.health = health
	local current = world.current()
	if m.afraid and world.tick < m.afraid then
		flee(self, current)
		return
	end
	for _, seen in world.nearby(if self.keen then SHY * 2 else SHY) do
		if seen.kind == "player" then
			m.hop = world.tick + HOP
			-- away from you, a little to one side
			m.aside = (world.random() - 0.5) * 1.2
			m.from = seen
			break
		end
	end
	if m.hop and world.tick < m.hop then
		local at = if m.from then self:pos_of(m.from) else nil
		local turn = if at then left(-at.x, -at.z) + m.aside else 0
		self:fly(FLIT, clamp(3 * turn, -TURN, TURN), hold(self, 3.5))
		return
	end
	if current == nil then
		self:walk(0, 0)
	elseif current.distance > STRAY then
		self:walk(0.7, clamp(2 * left(current.x, current.z), -1, 1))
	elseif current.flow.distance > 0.05 then
		-- its head to the flow
		local off = left(-current.flow.x, -current.flow.z)
		self:walk(0, if math.abs(off) > 0.12 then clamp(2 * off, -1, 1) else 0)
	else
		self:walk(0, 0)
	end
end

return mayfly
