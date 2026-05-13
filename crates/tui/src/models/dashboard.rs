use crate::models::zone_a::ZoneAModel;
use crate::models::zone_b::ZoneBModel;
use crate::models::zone_c::ZoneCModel;
use crate::plugins::contributions::RenderSpec;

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
