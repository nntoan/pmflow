-- slack-bridge-stub.lua
-- Set WEBHOOK_URL to your Slack incoming webhook.
-- This is a stub only; keep the actual HTTP call disabled in tests.

local WEBHOOK_URL = "" -- Set WEBHOOK_URL to your Slack incoming webhook

pmflow.register_hook {
  event = "alert_fired",
  handler = function(event_data)
    if WEBHOOK_URL ~= "" then
      local payload = {
        text = "[pmflow] Alert fired: " .. tostring(event_data.data and event_data.data.summary or event_data.event),
        event = event_data.event,
      }

      -- local json = require("json")
      -- local body = json.encode(payload)
      -- local response = http.post(WEBHOOK_URL, body)
      -- return response
      local _ = payload
    end
  end,
}
