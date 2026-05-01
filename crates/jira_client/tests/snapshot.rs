use pmflow_domain::Issue;
use pmflow_jira_client::dto::JiraIssueDto;

#[test]
fn parsed_issue_matches_snapshot() {
    let dto: JiraIssueDto =
        serde_json::from_str(include_str!("fixtures/issue.json")).expect("fixture parses");
    let issue = Issue::try_from(dto).expect("domain conversion");
    insta::assert_json_snapshot!(issue);
}

#[test]
fn canonical_fixture_has_changelog() {
    let dto: JiraIssueDto =
        serde_json::from_str(include_str!("fixtures/issue.json")).expect("fixture parses");
    assert_eq!(dto.changelog.expect("changelog").histories.len(), 1);
}
