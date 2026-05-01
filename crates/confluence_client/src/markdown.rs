pub fn confluence_view_to_markdown(html: &str) -> String {
    html2md::parse_html(html)
}
