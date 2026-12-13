local blaLib = require("bla.core")

-- bla helpers
local function blaSum(blaA, blaB)
  return blaA + blaB
end

return { blaSum = blaSum }
