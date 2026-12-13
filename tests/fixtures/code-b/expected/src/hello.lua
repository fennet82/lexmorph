local helloLib = require("bla.core")

-- hello helpers
local function helloSum(helloA, helloB)
  return helloA + helloB
end

return { helloSum = helloSum }
