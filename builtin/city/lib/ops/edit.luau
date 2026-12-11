-- Revising the road network: removing roads, joining two roads at an
-- intersection into one, and tidying what an edit leaves behind. Used by the
-- `road_remove`, `road_split`, `road_join` and `road_edit` ops.
--
--   local edit = require("ops/edit")
--   edit.road(id)                 the road entity, or an error
--   edit.base(id)                 `main` for `main-3`: what new pieces are named after
--   edit.legs(node)               the roads ending at an intersection: {entity, at}
--   edit.nearest_node(at)         the intersection nearest plan [x, z]
--   edit.nearest_road(at)         the road (ramps too) nearest plan [x, z]
--   edit.on_axis(id, p)           the point on road `id`'s axis nearest plan p, {x, y, z}
--   edit.join(node, opts)         joins the two roads at `node` into one; opts:
--                                 force (keep the first's profile when they differ),
--                                 tidy (only when the joined road builds as the two
--                                 did: see `alike`; no errors)
--   edit.remove(ids)              removes roads and the ramps on them; returns
--                                 the intersections they ended at
--   edit.tidy(nodes)              deletes unused intersections, joins alike pairs
local net = require("ops/net")
local presets = require("road/presets")
local network = require("road/network")
local ax = require("road/axis")
local util = require("road/util")
local v = require("@std/vec")

local M = {}

local fail = net.fail

local function is_node(id)
	local e = id and map.get(id)
	return e ~= nil and e.kind.type == "road_node"
end

function M.road(id)
	if type(id) ~= "string" then
		fail("give a road `id`")
	end
	local e = map.get(id) or fail(`no road \`{id}\``)
	if e.kind.type ~= "road" then
		fail(`\`{id}\` is not a road`)
	end
	return e
end

function M.base(id)
	return string.match(id, "^(.+)%-%d+$") or id
end

-- Every end of a road at `node`: {entity, at = "from" | "to"}. A ramp counts
-- by its `from` when that is an intersection.
function M.legs(node)
	local out = {}
	for _, e in map.list("road") do
		local k = e.kind
		if k.merge then
			if not k.merge.leaves and k.from == node then
				out[#out + 1] = { entity = e, at = "from" }
			end
		else
			if k.from == node then
				out[#out + 1] = { entity = e, at = "from" }
			end
			if k.to == node then
				out[#out + 1] = { entity = e, at = "to" }
			end
		end
	end
	return out
end

local function plan(at)
	if type(at) ~= "table" or #at < 2 then
		fail("`at` is a world [x, z]")
	end
	return { at[1], at[#at] }
end

function M.nearest_node(at)
	local p = plan(at)
	local best, nearest = nil, nil
	for _, e in map.list("road_node") do
		local t = e.transform.translation
		local d = v.length(v.sub({ t[1], t[3] }, p))
		if nearest == nil or d < nearest then
			best, nearest = e.id, d
		end
	end
	return best or fail("there are no intersections")
end

-- A road's plan line for picking: its path, or for a ramp its start, its
-- via points and where it joins.
local function line(e)
	local points = net.path(e.id)
	if points then
		return points
	end
	local k = e.kind
	if not k.merge then
		return nil
	end
	local out = {}
	local start = if k.merge.leaves then k.merge.leaves elseif is_node(k.from) then map.get(k.from).transform.translation else nil
	if start then
		out[1] = start
	end
	for _, p in k.via or {} do
		out[#out + 1] = p
	end
	out[#out + 1] = k.merge.at
	return if #out >= 2 then out else nil
end

function M.nearest_road(at)
	local p = plan(at)
	local best, nearest = nil, nil
	for _, e in map.list("road") do
		local points = line(e)
		if points then
			local d = geo.nearest(points, p)
			if nearest == nil or d < nearest then
				best, nearest = e.id, d
			end
		end
	end
	return best or fail("there are no roads")
end

function M.on_axis(id, p)
	local roads = network.new(require("ops/mapctx")()).roads
	for _, road in roads do
		if road.id == id then
			local axis = road.axis
			local x, nearest = nil, nil
			for _, st in axis.stations do
				local d = v.length(v.sub(st.p, p))
				if nearest == nil or d < nearest then
					x, nearest = st, d
				end
			end
			local s = util.clamp(x.s + v.dot(v.sub(p, x.p), x.d), 0, axis.length)
			x = ax.sample(axis, s)
			return { x.p[1], x.y, x.p[2] }
		end
	end
	-- Not drawn (it has warnings): the nearest point of its control path.
	local points = net.path(id) or fail(`\`{id}\` is not a road between intersections`)
	local _, _, q = geo.nearest(points, p)
	return q
end

-- Whether two values match, an empty table matching a missing one (Luau
-- cannot tell [] from {}) and numbers matching within rounding.
local function same(a, b)
	if type(a) == "table" and next(a) == nil then
		a = nil
	end
	if type(b) == "table" and next(b) == nil then
		b = nil
	end
	if type(a) == "number" and type(b) == "number" then
		return math.abs(a - b) <= 1e-6 * math.max(1, math.abs(a), math.abs(b))
	end
	if type(a) ~= "table" or type(b) ~= "table" then
		return a == b
	end
	for k, x in a do
		if not same(x, b[k]) then
			return false
		end
	end
	for k, x in b do
		if a[k] == nil and not same(x, nil) then
			return false
		end
	end
	return true
end
M.same = same

-- A road's full profile; `flip` reads it the other way along the road.
local function profile_of(e, flip)
	local p = presets.profile(net.copy(e.kind.profile or {}))
	if flip then
		p.lanes_forward, p.lanes_back = p.lanes_back, p.lanes_forward
	end
	return p
end

local function reversed(list)
	local out = {}
	for i = #list, 1, -1 do
		out[#out + 1] = list[i]
	end
	return out
end

-- A road's name, the default `Road` and no name read alike.
local function named(e)
	local n = e.name
	if n == nil or n == "" or n == "Road" then
		return nil
	end
	return n
end

-- The plan point of an intersection, or nil.
local function node_plan(id)
	local n = id and map.get(id)
	if not n then
		return nil
	end
	local t = n.transform.translation
	return { t[1], t[3] }
end

-- Whether the joined road (ends `from` and `to`, points `via`, the old
-- node's point at `via[mid]`) builds as the two did apart, so a tidy may
-- join them without being asked. What builds the road must agree: the full
-- profile (read the same way along the joined road), furniture, name (on
-- signs and addresses; the default `Road` and none agree), group and
-- whether it is hidden. Radius and spiral round only the via points: they
-- must agree only when the second road has via points of its own or the
-- joined road bends at the old node. IDs, `from`, `to` and `via` never
-- count.
local function alike(first, second, from, to, via, mid, flip)
	local fk, sk = first.kind, second.kind
	if not same(profile_of(first), profile_of(second, flip)) then
		return false
	end
	if not same(fk.furniture, sk.furniture) then
		return false
	end
	if named(first) ~= named(second) or first.group ~= second.group then
		return false
	end
	if (first.hidden == true) ~= (second.hidden == true) then
		return false
	end
	if same(fk.radius, sk.radius) and same(fk.spiral, sk.spiral) then
		return true
	end
	if #(sk.via or {}) > 0 then
		return false
	end
	-- The second road is straight: only a bend at the old node is rounded.
	local before = if mid > 1 then { via[mid - 1][1], via[mid - 1][3] } else node_plan(from)
	local after = if mid < #via then { via[mid + 1][1], via[mid + 1][3] } else node_plan(to)
	if not before or not after then
		return false
	end
	local here = { via[mid][1], via[mid][3] }
	local d1, d2 = v.sub(here, before), v.sub(after, here)
	local l1, l2 = v.length(d1), v.length(d2)
	if l1 < 1e-6 or l2 < 1e-6 then
		return false
	end
	-- Under half a degree off straight, and onward.
	return v.dot(d1, d2) > 0 and math.abs(v.cross(d1, d2)) / (l1 * l2) < math.sin(math.rad(0.5))
end

-- Joins the two roads at `node`. Returns the surviving road's ID, or, with
-- opts.tidy, nil when they should stay apart (see `alike`).
function M.join(node, opts)
	opts = opts or {}
	local function refuse(text)
		if opts.tidy then
			return nil
		end
		return fail(text)
	end
	if not is_node(node) then
		return refuse(`\`{tostring(node)}\` is not a road_node`)
	end
	local legs = M.legs(node)
	if #legs ~= 2 then
		return refuse(`\`{node}\` joins {#legs} road ends, not two`)
	end
	local a, b = legs[1], legs[2]
	if a.entity.id == b.entity.id then
		return refuse(`\`{a.entity.id}\` runs out and back to \`{node}\`; there is nothing to join`)
	end
	if a.entity.kind.merge or b.entity.kind.merge then
		return refuse(`a ramp ends at \`{node}\`; ramps are not joined`)
	end
	-- The first road runs into the node; else the lower ID comes first.
	if (b.at == "to" and a.at ~= "to") or (a.at == b.at and b.entity.id < a.entity.id) then
		a, b = b, a
	end
	local first, second = a.entity, b.entity
	local fk, sk = first.kind, second.kind
	local here = map.get(node).transform.translation
	local mid = { here[1], here[2], here[3] }
	local first_via = net.copy(fk.via or {})
	local second_via = net.copy(sk.via or {})
	local from, to, via, flip, at
	if a.at == "to" then
		-- first.from .. node .. second's far end
		flip = b.at == "to"
		from = fk.from
		to = if flip then sk.from else sk.to
		via = first_via
		via[#via + 1] = mid
		at = #via
		local rest = if flip then reversed(second_via) else second_via
		for _, p in rest do
			via[#via + 1] = p
		end
	else
		-- second's far end .. node .. first.to
		flip = b.at == "from"
		from = if flip then sk.to else sk.from
		to = fk.to
		via = if flip then reversed(second_via) else second_via
		via[#via + 1] = mid
		at = #via
		for _, p in first_via do
			via[#via + 1] = p
		end
	end
	if from == to then
		return refuse(`joining at \`{node}\` would make \`{first.id}\` a loop`)
	end
	if not same(profile_of(first), profile_of(second, flip)) and not opts.force then
		return refuse(`\`{first.id}\` and \`{second.id}\` have different profiles; give force to keep the first's`)
	end
	if opts.tidy and not alike(first, second, from, to, via, at, flip) then
		return nil
	end
	if #via > 200 then
		return refuse("the joined road would have more than 200 points")
	end
	local joined = net.copy(first)
	joined.kind.from = from
	joined.kind.to = to
	joined.kind.via = net.list(via)
	map.delete(second.id)
	map.delete(node)
	map.put(joined)
	net.rehost(second.id, { first.id })
	return first.id
end

-- Removes the roads `ids` and every ramp hanging off a removed road. Returns
-- the intersections they ended at, in order, to tidy.
function M.remove(ids)
	local queue = {}
	for _, id in ids do
		queue[#queue + 1] = M.road(id).id
	end
	local gone, nodes, seen = {}, {}, {}
	local i = 1
	while i <= #queue do
		local id = queue[i]
		i += 1
		if not gone[id] then
			local e = map.get(id)
			if e then
				for _, end_ in { e.kind.from, e.kind.to } do
					if is_node(end_) and not seen[end_] then
						seen[end_] = true
						nodes[#nodes + 1] = end_
					end
				end
				map.delete(id)
			end
			gone[id] = true
			for _, r in map.list("road") do
				for _, host in net.hosts(r) do
					if host == id then
						queue[#queue + 1] = r.id
					end
				end
			end
		end
	end
	return nodes
end

-- Deletes intersections in `nodes` no road uses any more, and joins the two
-- roads at any that two matching roads now meet at.
function M.tidy(nodes)
	for _, id in nodes do
		if is_node(id) then
			local legs = M.legs(id)
			if #legs == 0 then
				map.delete(id)
			elseif #legs == 2 then
				M.join(id, { tidy = true })
			end
		end
	end
end

return M
