use std::collections::HashSet;

use pmflow_domain::{IssueKey, Sprint};

use crate::dto::JiraIssueDto;

pub fn compute_committed_at_start(sprint: &Sprint, issues: &[JiraIssueDto]) -> HashSet<IssueKey> {
    let Some(start_date) = sprint.start_date else {
        return HashSet::new();
    };
    let sprint_id = sprint.id.to_string();

    issues
        .iter()
        .filter(|issue| sprint_present_at_or_before(issue, &sprint_id, start_date))
        .filter_map(|issue| issue.key.parse::<IssueKey>().ok())
        .collect()
}

fn sprint_present_at_or_before(
    issue: &JiraIssueDto,
    sprint_id: &str,
    start_date: chrono::DateTime<chrono::Utc>,
) -> bool {
    let Some(changelog) = &issue.changelog else {
        return false;
    };

    let mut sprint_present = false;
    let mut histories = changelog.histories.iter().collect::<Vec<_>>();
    histories.sort_by_key(|history| history.created);
    for history in histories
        .into_iter()
        .filter(|history| history.created <= start_date)
    {
        for item in history
            .items
            .iter()
            .filter(|item| item.field.eq_ignore_ascii_case("Sprint"))
        {
            if field_contains_sprint(item.to.as_deref(), sprint_id)
                || field_contains_sprint(item.to_string.as_deref(), sprint_id)
            {
                sprint_present = true;
            } else if field_contains_sprint(item.from.as_deref(), sprint_id)
                || field_contains_sprint(item.from_string.as_deref(), sprint_id)
            {
                sprint_present = false;
            }
        }
    }
    sprint_present
}

fn field_contains_sprint(value: Option<&str>, sprint_id: &str) -> bool {
    let Some(value) = value else {
        return false;
    };
    value
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .any(|token| token == sprint_id || token == format!("id={sprint_id}"))
        || value.contains(&format!("id={sprint_id}"))
}
