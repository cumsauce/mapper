-- The World tab: the map's background, atmosphere and sun, described with the
-- same elements plugins use (types/ui.d.luau). Values come from `ctx.world`,
-- where a preset the map has not changed is filled in; edits go to
-- `world.<path>` binds, and the editor's actions are `world:*` and `toggle:*`.

local PLANETS = {
  { "earth", "Earth", "sphere" },
  { "hazy_earth", "Hazy Earth", "sphere" },
  { "mars", "Mars", "circle_dot" },
  { "venus", "Venus", "circle_dot" },
  { "titan", "Titan", "circle_dot" },
  { "custom", "Custom", "plus" },
}

local function number(label: string, bind: string, value: number, min: number?, max: number?): Element
  return ui.number { label = label, bind = "world." .. bind, value = value, min = min, max = max, commit = "enter" }
end

local function color(label: string, bind: string, value: { number }): Element
  return ui.color { label = label, bind = "world." .. bind, value = value }
end

-- Degrees above the horizon; negative once the sun has set.
local function elevation(sun): number
  local r = math.rad
  local declination = math.asin(math.sin(r(sun.axial_tilt_deg)) * math.sin(r(sun.orbit_deg)))
  local latitude = r(sun.latitude_deg)
  local up = math.sin(latitude) * math.sin(declination)
    + math.cos(latitude) * math.cos(declination) * math.cos(r(sun.rotation_deg))
  return math.deg(math.asin(math.clamp(up, -1, 1)))
end

local function from_noon(degrees: number): string
  if degrees == 0 then
    return "Noon"
  end
  return string.format("%+d° from noon", math.round(degrees))
end

local function sun(ctx: UiCtx, path): Children
  if not ctx.sunlit then
    return { ui.button { label = "Add sun", icon = "sun", action = "world:sun" } }
  end
  local angle = math.round(elevation(path))
  local side = if angle > 0 then "above" else "below"
  local locating = ctx.flags.locating == true
  return {
    ui.slider {
      label = "Rotation", bind = "world.atmosphere.sun.rotation_deg",
      value = path.rotation_deg, min = -180, max = 180, readout = from_noon(path.rotation_deg),
    },
    ui.slider {
      label = "Orbit", bind = "world.atmosphere.sun.orbit_deg",
      value = path.orbit_deg, min = 0, max = 360, readout = string.format("%d°", math.round(path.orbit_deg)),
    },
    ui.note { text = string.format("Sun %d° %s the horizon", math.abs(angle), side) },
    ui.button {
      label = "Location", icon = if locating then "chevron" else "chevron_right",
      action = "toggle:locating", on = locating,
    },
    locating and {
      number("Latitude (°)", "atmosphere.sun.latitude_deg", path.latitude_deg, -90, 90),
      number("Axial tilt (°)", "atmosphere.sun.axial_tilt_deg", path.axial_tilt_deg, 0, 180),
      number("North (°)", "atmosphere.sun.north_deg", path.north_deg, -180, 180),
      number("Sun size (°)", "atmosphere.sun.size_deg", path.size_deg, 0, 180),
      number("Sunlight (lx)", "atmosphere.sun.illuminance_lx", path.illuminance_lx, 0),
    },
  }
end

local function atmosphere(ctx: UiCtx): Children
  local air = ctx.world.atmosphere
  if not air then
    local planets = {}
    for _, p in PLANETS do
      table.insert(planets, ui.button { label = p[2], icon = p[3], action = "world:atmosphere:" .. p[1], variant = "menu" })
    end
    return { ui.section { title = "Atmosphere", ui.button { label = "Add atmosphere", icon = "plus", menu = true, planets } } }
  end
  local own = air.air
  return {
    ui.section {
      title = "Atmosphere",
      ui.button { label = "Remove atmosphere", icon = "x", action = "world:no_atmosphere" },
    },
    ui.section { title = "Sun", sun(ctx, air.sun) },
    ui.section {
      title = "Body",
      number("Radius (km)", "atmosphere.radius_km", air.radius_km, 0),
      number("Height (km)", "atmosphere.height_km", air.height_km, 0),
      color("Ground albedo", "atmosphere.ground_albedo", air.ground_albedo),
      number("Sky light", "atmosphere.sky_light", air.sky_light, 0),
    },
    ui.section {
      title = "Gas",
      color("Color", "atmosphere.air.gas_color", own.gas_color),
      number("Thickness", "atmosphere.air.gas_thickness", own.gas_thickness, 0),
      number("Scale height (km)", "atmosphere.air.gas_scale_height_km", own.gas_scale_height_km, 0),
    },
    ui.section {
      title = "Dust and haze",
      color("Color", "atmosphere.air.dust_color", own.dust_color),
      number("Thickness", "atmosphere.air.dust_thickness", own.dust_thickness, 0),
      number("Scale height (km)", "atmosphere.air.dust_scale_height_km", own.dust_scale_height_km, 0),
      number("Forward scatter", "atmosphere.air.dust_forward", own.dust_forward, -1, 1),
    },
    ui.section {
      title = "Absorption",
      color("Color", "atmosphere.air.absorber_color", own.absorber_color),
      number("Thickness", "atmosphere.air.absorber_thickness", own.absorber_thickness, 0),
    },
    ui.section {
      title = "Rendering",
      ui.choice {
        label = "Rendering", bind = "world.atmosphere.rendering", value = air.rendering,
        options = { "lookup", "raymarched" }, labels = { "Lookup", "Ray marched" },
      },
      number("Haze (km)", "atmosphere.haze_km", air.haze_km, 0),
      number("Sky samples", "atmosphere.sky_samples", air.sky_samples, 0),
      ui.note { text = "Shown in Lit shading." },
    },
  }
end

-- The sections, with a rule between each.
local function ruled(sections: { Element }): { Element }
  local out = {}
  for i, section in sections do
    if i > 1 then
      table.insert(out, ui.divider {})
    end
    table.insert(out, section)
  end
  return out
end

local places: UiScript = {
  world = function(ctx)
    local sections = { ui.section { title = "Background", color("Clear color", "clear_color", ctx.world.clear_color) } }
    for _, section in atmosphere(ctx) :: { Element } do
      table.insert(sections, section)
    end
    return ruled(sections)
  end,
}

return places
