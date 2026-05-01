use std::collections::HashMap;

use pmflow_cache::dao::custom_fields::get_custom_field;
use pmflow_cache::Cache;
use pmflow_jira_client::discover_custom_fields;
use pmflow_jira_client::dto::FieldMeta;

#[tokio::test]
async fn custom_field_map_discovers_well_known_names() {
    let cache = Cache::open(":memory:").await.expect("cache");
    let fields: Vec<FieldMeta> =
        serde_json::from_str(include_str!("fixtures/fields.json")).expect("fields");
    let map = discover_custom_fields("PROJ", &fields, &HashMap::new(), cache.pool())
        .await
        .expect("discover");
    assert_eq!(map.get("story_points"), Some("customfield_10016"));
    assert_eq!(map.get("sprint"), Some("customfield_10020"));
}

#[tokio::test]
async fn custom_field_map_yaml_overrides_win_and_persist() {
    let cache = Cache::open(":memory:").await.expect("cache");
    let fields: Vec<FieldMeta> =
        serde_json::from_str(include_str!("fixtures/fields.json")).expect("fields");
    let overrides = HashMap::from([("story_points".to_string(), "customfield_99999".to_string())]);
    let map = discover_custom_fields("PROJ", &fields, &overrides, cache.pool())
        .await
        .expect("discover");
    assert_eq!(map.get("story_points"), Some("customfield_99999"));
    let row = get_custom_field(cache.pool(), "PROJ", "story_points")
        .await
        .expect("row")
        .expect("persisted");
    assert_eq!(row.jira_field_id, "customfield_99999");
}
