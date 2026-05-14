use crate::models::zone_a::ZoneAModel;
use crate::models::zone_b::ZoneBModel;
use crate::models::zone_c::ZoneCModel;
use crate::plugins::contributions::RenderSpec;
use pmflow_common::config::Config;

#[derive(Debug, Clone, PartialEq)]
pub struct PluginWidget {
    pub id: String,
    pub title: String,
    pub spec: RenderSpec,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DashboardModel {
    pub version: String,
    pub project_name: String,
    pub project_current: usize,
    pub project_total: usize,
    pub sprint_name: String,
    pub sprint_day_current: u32,
    pub sprint_day_total: u32,
    pub projects: Vec<String>,
    pub active_project_idx: usize,
    pub zone_a: Option<ZoneAModel>,
    pub zone_b: Option<ZoneBModel>,
    // W3.Z verified: only references ZoneCModel by name (no per-field access);
    // no edit required for the C1-C4 redesign.
    pub zone_c: Option<ZoneCModel>,
    pub plugin_widgets: Vec<PluginWidget>,
    pub last_sync: String,
    pub active_alerts: usize,
}

impl Default for DashboardModel {
    fn default() -> Self {
        Self::from_projects(vec!["default".to_string()])
    }
}

impl DashboardModel {
    pub fn from_config(config: &Config) -> Self {
        let projects = if config.projects.include.is_empty() {
            vec!["default".to_string()]
        } else {
            config.projects.include.clone()
        };

        Self::from_projects(projects)
    }

    fn from_projects(projects: Vec<String>) -> Self {
        let project_name = projects
            .first()
            .cloned()
            .unwrap_or_else(|| "default".to_string());
        let project_total = projects.len().max(1);

        Self {
            version: env!("CARGO_PKG_VERSION").to_string(),
            project_name,
            project_current: 1,
            project_total,
            sprint_name: "Current Sprint".to_string(),
            sprint_day_current: 0,
            sprint_day_total: 0,
            projects,
            active_project_idx: 0,
            zone_a: None,
            zone_b: None,
            zone_c: None,
            plugin_widgets: Vec::new(),
            last_sync: "never".to_string(),
            active_alerts: 0,
        }
    }
}
