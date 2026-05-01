-- hello_alert.lua
-- Minimal alert rule plugin example for pmflow.
-- This plugin triggers a warning if any "In Progress" ticket has not been updated in 3 days.

register_alert_rule("stale_in_progress", function(context)
    local alerts = {}
    local STALE_DAYS = 3

    -- context.issues is a list of tables representing JIRA issues
    for _, issue in ipairs(context.issues) do
        if issue.status == "In Progress" then
            if issue.updated_days_ago > STALE_DAYS then
                table.insert(alerts, {
                    level = "warning",
                    message = "Ticket " .. issue.key .. " is stale (" .. issue.updated_days_ago .. " days)",
                    issue_key = issue.key
                })
            end
        end
    end

    return alerts
end)
