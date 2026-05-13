-- ticket-aging-widget.lua
-- Widget example that renders the top 5 aging tickets in Zone C / AgingWip shape.

local function parse_rfc3339(value)
  if type(value) ~= "string" then
    return nil
  end

  local year, month, day, hour, minute, second = value:match("^(%d%d%d%d)%-(%d%d)%-(%d%d)T(%d%d):(%d%d):(%d%d)")
  if not year then
    return nil
  end

  return os.time({
    year = tonumber(year),
    month = tonumber(month),
    day = tonumber(day),
    hour = tonumber(hour),
    min = tonumber(minute),
    sec = tonumber(second),
  })
end

pmflow.register_widget {
  id = "ticket_aging_widget",
  zone = "custom",
  title = "Top Aging Tickets",
  render = function(ctx)
    local now_ts = parse_rfc3339(ctx.now) or os.time()
    local rows = {}

    for _, issue in ipairs(ctx.issues or {}) do
      local updated_ts = parse_rfc3339(issue.updated_at)
      if updated_ts then
        local days = math.floor((now_ts - updated_ts) / 86400)
        table.insert(rows, {
          key = issue.key,
          status = issue.status,
          days = days,
          assignee = issue.assignee or "unassigned",
        })
      end
    end

    table.sort(rows, function(a, b)
      if a.days == b.days then
        return a.key < b.key
      end

      return a.days > b.days
    end)

    local top = {}
    for idx = 1, math.min(5, #rows) do
      local item = rows[idx]
      top[#top + 1] = {
        item.key,
        item.status,
        tostring(item.days),
        item.assignee,
      }
    end

    return {
      kind = "Table",
      data = {
        headers = { "Key", "Status", "Days", "Assignee" },
        rows = top,
      },
    }
  end,
}
