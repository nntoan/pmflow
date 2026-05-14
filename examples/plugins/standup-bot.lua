-- standup-bot.lua
-- Registers the `/standup` chat command, which produces a Markdown standup
-- summary grouped by assignee:
--   * "Yesterday: done" — issues whose status is a configured done-status and
--     whose updated_at falls within the last 24h window
--   * "Today: in progress" — issues whose status is currently a configured
--     in-progress status
--
-- Status sets default to pmflow's defaults but can be overridden via the
-- per-project YAML config:
--
--   flow:
--     in_progress_statuses: ["In Progress", "Code Review", "In Test"]
--     done_statuses:        ["Done", "Closed", "Resolved"]
--
-- Both keys are read from `ctx.config` (string→string map). Lists are encoded
-- as comma-separated strings for the Lua side, e.g.
--   flow.in_progress_statuses = "In Progress,Code Review,In Test"
-- If a key is missing, this plugin falls back to the documented defaults so it
-- works out of the box on a freshly initialised pmflow install.

local DEFAULT_IN_PROGRESS = { "In Progress", "Code Review", "In Test" }
local DEFAULT_DONE = { "Done", "Closed", "Resolved" }
local YESTERDAY_WINDOW_SECONDS = 24 * 60 * 60

local function trim(value)
  return (value:gsub("^%s+", ""):gsub("%s+$", ""))
end

local function split_csv(value)
  local out = {}
  if type(value) ~= "string" or value == "" then
    return out
  end
  for token in value:gmatch("[^,]+") do
    local cleaned = trim(token)
    if cleaned ~= "" then
      table.insert(out, cleaned)
    end
  end
  return out
end

local function status_set(config, key, fallback)
  local list = split_csv(config and config[key])
  if #list == 0 then
    list = fallback
  end
  local set = {}
  for _, status in ipairs(list) do
    set[status:lower()] = true
  end
  return set
end

local function parse_rfc3339(value)
  if type(value) ~= "string" then
    return nil
  end
  local year, month, day, hour, minute, second =
    value:match("^(%d%d%d%d)%-(%d%d)%-(%d%d)T(%d%d):(%d%d):(%d%d)")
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

local function ensure_bucket(buckets, owner)
  if not buckets[owner] then
    buckets[owner] = { done = {}, in_progress = {} }
    table.insert(buckets._order, owner)
  end
  return buckets[owner]
end

local function format_section(label, items)
  if #items == 0 then
    return "  - _none_"
  end
  table.sort(items, function(a, b) return a.key < b.key end)
  local lines = {}
  for _, item in ipairs(items) do
    table.insert(lines, string.format("  - %s — %s", item.key, item.summary))
  end
  return table.concat(lines, "\n")
end

pmflow.register_chat_command {
  name = "/standup",
  description = "Per-assignee standup summary: yesterday's done + today's in-progress",
  handler = function(args, ctx)
    local in_progress_set = status_set(ctx.config, "flow.in_progress_statuses", DEFAULT_IN_PROGRESS)
    local done_set = status_set(ctx.config, "flow.done_statuses", DEFAULT_DONE)

    local now_ts = parse_rfc3339(ctx.now) or os.time()
    local cutoff_ts = now_ts - YESTERDAY_WINDOW_SECONDS

    -- Optional: filter by assignee passed as the first argument (e.g. /standup alice).
    local assignee_filter = nil
    if args and args[1] and args[1] ~= "" then
      assignee_filter = args[1]:lower()
    end

    local buckets = { _order = {} }
    for _, issue in ipairs(ctx.issues or {}) do
      local owner = issue.assignee or "unassigned"
      if not assignee_filter or owner:lower() == assignee_filter then
        local status_lc = (issue.status or ""):lower()
        local entry = { key = issue.key, summary = issue.summary or "" }
        if in_progress_set[status_lc] then
          table.insert(ensure_bucket(buckets, owner).in_progress, entry)
        elseif done_set[status_lc] then
          local updated_ts = parse_rfc3339(issue.updated_at)
          if updated_ts and updated_ts >= cutoff_ts then
            table.insert(ensure_bucket(buckets, owner).done, entry)
          end
        end
      end
    end

    if #buckets._order == 0 then
      if assignee_filter then
        return string.format("# Standup\n\nNo activity for `%s` in the current dataset.", args[1])
      end
      return "# Standup\n\nNo standup-relevant activity found."
    end

    table.sort(buckets._order)
    local out = { "# Standup" }
    for _, owner in ipairs(buckets._order) do
      local bucket = buckets[owner]
      table.insert(out, "")
      table.insert(out, string.format("## %s", owner))
      table.insert(out, "**Yesterday (done):**")
      table.insert(out, format_section("done", bucket.done))
      table.insert(out, "**Today (in progress):**")
      table.insert(out, format_section("in_progress", bucket.in_progress))
    end
    return table.concat(out, "\n")
  end,
}
