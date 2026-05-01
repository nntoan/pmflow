use pmflow_bitbucket_client::BbPullRequest;

#[test]
fn snapshot_pull_request_parse() {
    let fixture = include_str!("fixtures/pull_request_42.json");
    let pr: BbPullRequest = serde_json::from_str(fixture).expect("fixture should parse");
    insta::assert_yaml_snapshot!("pull_request_42", pr);
}
