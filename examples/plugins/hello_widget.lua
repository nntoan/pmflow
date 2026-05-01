-- hello_widget.lua
-- Minimal widget plugin example for pmflow.
-- This widget displays a count of issues assigned to the current user.

register_widget("assigned_to_me", function(context)
    local my_issues_count = 0
    local me = context.current_user or "unknown"

    for _, issue in ipairs(context.issues) do
        if issue.assignee == me then
            my_issues_count = my_issues_count + 1
        end
    end

    return {
        title = "My Workload",
        content = "Issues: " .. my_issues_count,
        color = "green"
    }
end)
