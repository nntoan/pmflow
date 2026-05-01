use mlua::{UserData, UserDataFields, UserDataMethods};
use pmflow_domain::{Alert, Defect, Issue, Sprint};

#[derive(Debug, Clone)]
pub struct IssueProxy(pub Issue);

impl UserData for IssueProxy {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("key", |_, this| Ok(this.0.key.to_string()));
        fields.add_field_method_get("project_key", |_, this| Ok(this.0.project_key.clone()));
        fields.add_field_method_get("summary", |_, this| Ok(this.0.summary.clone()));
        fields.add_field_method_get("status", |_, this| Ok(this.0.status.to_string()));
        fields.add_field_method_get("issue_type", |_, this| Ok(this.0.issue_type.to_string()));
        fields.add_field_method_get("priority", |_, this| {
            Ok(this.0.priority.map(|value| value.to_string()))
        });
        fields.add_field_method_get("resolution", |_, this| {
            Ok(this.0.resolution.map(|value| value.to_string()))
        });
        fields.add_field_method_get("assignee", |_, this| Ok(this.0.assignee.clone()));
        fields.add_field_method_get("reporter", |_, this| Ok(this.0.reporter.clone()));
        fields.add_field_method_get("sprint_id", |_, this| Ok(this.0.sprint_id));
        fields.add_field_method_get("story_points", |_, this| Ok(this.0.story_points));
        fields.add_field_method_get("original_estimate_hours", |_, this| {
            Ok(this.0.original_estimate_hours)
        });
        fields.add_field_method_get("time_spent_hours", |_, this| Ok(this.0.time_spent_hours));
        fields.add_field_method_get("labels", |lua, this| {
            lua.create_sequence_from(this.0.labels.clone())
        });
        fields.add_field_method_get("created_at", |_, this| Ok(this.0.created_at.to_rfc3339()));
        fields.add_field_method_get("updated_at", |_, this| Ok(this.0.updated_at.to_rfc3339()));
    }

    fn add_methods<M: UserDataMethods<Self>>(_methods: &mut M) {}
}

#[derive(Debug, Clone)]
pub struct SprintProxy(pub Sprint);

impl UserData for SprintProxy {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("id", |_, this| Ok(this.0.id));
        fields.add_field_method_get("board_id", |_, this| Ok(this.0.board_id));
        fields.add_field_method_get("project_key", |_, this| Ok(this.0.project_key.clone()));
        fields.add_field_method_get("name", |_, this| Ok(this.0.name.clone()));
        fields.add_field_method_get("state", |_, this| Ok(this.0.state.to_string()));
        fields.add_field_method_get("start_date", |_, this| {
            Ok(this.0.start_date.map(|value| value.to_rfc3339()))
        });
        fields.add_field_method_get("end_date", |_, this| {
            Ok(this.0.end_date.map(|value| value.to_rfc3339()))
        });
        fields.add_field_method_get("complete_date", |_, this| {
            Ok(this.0.complete_date.map(|value| value.to_rfc3339()))
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(_methods: &mut M) {}
}

#[derive(Debug, Clone)]
pub struct AlertProxy(pub Alert);

impl UserData for AlertProxy {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("rule_id", |_, this| Ok(this.0.rule_id.to_string()));
        fields.add_field_method_get("ticket_key", |_, this| Ok(this.0.ticket_key.clone()));
        fields.add_field_method_get("severity", |_, this| Ok(this.0.severity.to_string()));
        fields.add_field_method_get("category", |_, this| Ok(this.0.category.to_string()));
        fields.add_field_method_get("state", |_, this| Ok(this.0.state.to_string()));
        fields.add_field_method_get("summary", |_, this| Ok(this.0.summary.clone()));
        fields.add_field_method_get("fired_at", |_, this| Ok(this.0.fired_at.to_rfc3339()));
        fields.add_field_method_get("project_key", |_, this| Ok(this.0.project_key.clone()));
    }

    fn add_methods<M: UserDataMethods<Self>>(_methods: &mut M) {}
}

#[derive(Debug, Clone)]
pub struct DefectProxy(pub Defect);

impl UserData for DefectProxy {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("key", |_, this| Ok(this.0.key.to_string()));
        fields.add_field_method_get("project_key", |_, this| Ok(this.0.project_key.clone()));
        fields.add_field_method_get("summary", |_, this| Ok(this.0.summary.clone()));
        fields.add_field_method_get("status", |_, this| Ok(this.0.status.to_string()));
        fields.add_field_method_get("severity", |_, this| Ok(this.0.severity.to_string()));
        fields.add_field_method_get("assignee", |_, this| Ok(this.0.assignee.clone()));
        fields.add_field_method_get("reporter", |_, this| Ok(this.0.reporter.clone()));
        fields.add_field_method_get("sprint_id", |_, this| Ok(this.0.sprint_id));
        fields.add_field_method_get("created_at", |_, this| Ok(this.0.created_at.to_rfc3339()));
        fields.add_field_method_get("updated_at", |_, this| Ok(this.0.updated_at.to_rfc3339()));
    }

    fn add_methods<M: UserDataMethods<Self>>(_methods: &mut M) {}
}
