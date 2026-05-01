use std::collections::HashMap;

use pmflow_jira_client::dto::FieldMeta;
use pmflow_jira_client::{
    build_discovered_map, merge_with_overrides, FIELD_EPIC_LINK, FIELD_FLAGGED,
    FIELD_ORIGINAL_ESTIMATE, FIELD_REMAINING_ESTIMATE, FIELD_SEVERITY, FIELD_SPRINT,
    FIELD_STORY_POINTS, FIELD_TIME_SPENT,
};

fn fixture_fields() -> Vec<FieldMeta> {
    serde_json::from_str(include_str!("fixtures/fields.json")).expect("fields fixture")
}

fn make_field(id: &str, name: &str, custom: bool) -> FieldMeta {
    FieldMeta {
        id: id.to_string(),
        name: name.to_string(),
        custom,
        orderable: false,
        navigable: false,
        searchable: false,
        clause_names: vec![],
        schema: None,
    }
}

#[test]
fn discovery_maps_story_points_from_fixture() {
    let fields = fixture_fields();
    let map = build_discovered_map(&fields);
    assert_eq!(map.get(FIELD_STORY_POINTS), Some("customfield_10016"));
}

#[test]
fn discovery_maps_sprint_from_fixture() {
    let fields = fixture_fields();
    let map = build_discovered_map(&fields);
    assert_eq!(map.get(FIELD_SPRINT), Some("customfield_10020"));
}

#[test]
fn discovery_maps_epic_link_from_fixture() {
    let fields = fixture_fields();
    let map = build_discovered_map(&fields);
    assert_eq!(map.get(FIELD_EPIC_LINK), Some("customfield_10021"));
}

#[test]
fn discovery_maps_severity_from_fixture() {
    let fields = fixture_fields();
    let map = build_discovered_map(&fields);
    assert_eq!(map.get(FIELD_SEVERITY), Some("customfield_10022"));
}

#[test]
fn discovery_returns_none_for_missing_field() {
    let fields = fixture_fields();
    let map = build_discovered_map(&fields);
    assert_eq!(map.get(FIELD_FLAGGED), None);
    assert_eq!(map.get(FIELD_ORIGINAL_ESTIMATE), None);
    assert_eq!(map.get(FIELD_REMAINING_ESTIMATE), None);
    assert_eq!(map.get(FIELD_TIME_SPENT), None);
}

#[test]
fn override_wins_over_discovered() {
    let fields = fixture_fields();
    let discovered = build_discovered_map(&fields);
    let overrides = HashMap::from([(
        FIELD_STORY_POINTS.to_string(),
        "customfield_99999".to_string(),
    )]);
    let effective = merge_with_overrides(discovered, &overrides);
    assert_eq!(effective.get(FIELD_STORY_POINTS), Some("customfield_99999"));
}

#[test]
fn override_does_not_affect_other_fields() {
    let fields = fixture_fields();
    let discovered = build_discovered_map(&fields);
    let overrides = HashMap::from([(
        FIELD_STORY_POINTS.to_string(),
        "customfield_99999".to_string(),
    )]);
    let effective = merge_with_overrides(discovered, &overrides);
    assert_eq!(effective.get(FIELD_SPRINT), Some("customfield_10020"));
    assert_eq!(effective.get(FIELD_EPIC_LINK), Some("customfield_10021"));
}

#[test]
fn override_can_add_field_not_in_discovery() {
    let fields = fixture_fields();
    let discovered = build_discovered_map(&fields);
    let overrides = HashMap::from([(FIELD_FLAGGED.to_string(), "customfield_10100".to_string())]);
    let effective = merge_with_overrides(discovered, &overrides);
    assert_eq!(effective.get(FIELD_FLAGGED), Some("customfield_10100"));
}

#[test]
fn empty_overrides_returns_discovered_unchanged() {
    let fields = fixture_fields();
    let discovered = build_discovered_map(&fields);
    let effective = merge_with_overrides(discovered.clone(), &HashMap::new());
    assert_eq!(discovered.as_map(), effective.as_map());
}

#[test]
fn case_insensitive_name_match_story_point_estimate() {
    let fields = vec![make_field(
        "customfield_10025",
        "Story point estimate",
        true,
    )];
    let map = build_discovered_map(&fields);
    assert_eq!(map.get(FIELD_STORY_POINTS), Some("customfield_10025"));
}

#[test]
fn case_insensitive_name_match_uppercase() {
    let fields = vec![make_field("customfield_10030", "SPRINT", true)];
    let map = build_discovered_map(&fields);
    assert_eq!(map.get(FIELD_SPRINT), Some("customfield_10030"));
}

#[test]
fn multiple_overrides_all_applied() {
    let fields = fixture_fields();
    let discovered = build_discovered_map(&fields);
    let overrides = HashMap::from([
        (
            FIELD_STORY_POINTS.to_string(),
            "customfield_11111".to_string(),
        ),
        (FIELD_SPRINT.to_string(), "customfield_22222".to_string()),
        (FIELD_EPIC_LINK.to_string(), "customfield_33333".to_string()),
    ]);
    let effective = merge_with_overrides(discovered, &overrides);
    assert_eq!(effective.get(FIELD_STORY_POINTS), Some("customfield_11111"));
    assert_eq!(effective.get(FIELD_SPRINT), Some("customfield_22222"));
    assert_eq!(effective.get(FIELD_EPIC_LINK), Some("customfield_33333"));
}
