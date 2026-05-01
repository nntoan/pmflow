use pmflow_confluence_client::{confluence_view_to_markdown, CqlSearchResult};

#[test]
fn test_cql_search_result_deserialize_snapshot() {
    let fixture = include_str!("fixtures/cql_search_result.json");
    let result: CqlSearchResult =
        serde_json::from_str(fixture).expect("fixture should deserialize");

    insta::assert_yaml_snapshot!("cql_search_result", result);
}

#[test]
fn test_html_to_markdown_snapshot() {
    let html = include_str!("fixtures/page_view.html");
    let md = confluence_view_to_markdown(html);

    insta::assert_snapshot!("page_view_markdown", md);
}

#[test]
fn test_html_to_markdown_headings() {
    let html = "<h1>Title</h1><h2>Subtitle</h2><p>Body text.</p>";
    let md = confluence_view_to_markdown(html);
    assert!(md.contains("Title"), "should contain heading text");
    assert!(md.contains("Subtitle"), "should contain subheading text");
    assert!(md.contains("Body text"), "should contain paragraph text");
}

#[test]
fn test_html_to_markdown_code_block() {
    let html = "<pre><code>cargo build --release</code></pre>";
    let md = confluence_view_to_markdown(html);
    assert!(
        md.contains("cargo build --release"),
        "should preserve code content"
    );
}

#[test]
fn test_html_to_markdown_links() {
    let html = "<p>See <a href=\"https://example.com\">example</a>.</p>";
    let md = confluence_view_to_markdown(html);
    assert!(md.contains("example"), "should contain link text");
    assert!(
        md.contains("https://example.com"),
        "should contain link URL"
    );
}

#[test]
fn test_html_to_markdown_empty() {
    let md = confluence_view_to_markdown("");
    assert!(
        md.is_empty() || md.trim().is_empty(),
        "empty html yields empty markdown"
    );
}
