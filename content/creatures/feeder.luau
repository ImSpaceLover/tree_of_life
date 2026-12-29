--!strict
-- The filter feeder stands in the light and sifts what the currents carry. It means no
-- harm: when something comes close it turns away and creeps off.
--
-- Everything is in metres in its own frame: x right, y up, -z ahead.

local SHY = 7 -- it notices whoever is within this
local CREEP = 0.45 -- m/s
local TURN = 0.9 -- rad/s at most

local feeder = {}

function feeder.think(self, world)
	local m = self.memory
	for _, seen in world.nearby(if self.keen then SHY * 2 else SHY) do
		if seen.kind == "player" then
			local at = self:pos_of(seen)
			if at then
				local away = math.atan2(at.x, at.z)
				self:walk(CREEP, math.max(-TURN, math.min(TURN, 2 * away)))
				return
			end
		end
	end
	-- its combs across the flow, where there is any
	local current = world.current()
	if current and current.flow.distance > 0.05 then
		local off = math.atan2(current.flow.x, current.flow.z)
		self:walk(0, if math.abs(off) > 0.12 then math.max(-0.5, math.min(0.5, off)) else 0)
		return
	end
	if m.change == nil or world.tick >= m.change then
		m.turn = if world.random() < 0.7 then 0 else (world.random() - 0.5) * 0.4
		m.change = world.tick + 60 * (3 + 6 * world.random())
	end
	self:walk(0, m.turn)
end

return feeder
