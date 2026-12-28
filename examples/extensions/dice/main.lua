-- vrcosc calls update() again and again, as often as "every" in extension.json says.
-- Return a value for each variable in extension.json.
function update()
  local sides = math.tointeger(tonumber(settings.sides)) or 6
  return { Dice = math.random(math.max(sides, 1)) }
end
