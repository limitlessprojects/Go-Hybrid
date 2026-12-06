#[test]
fn test_census_template_exists() {
    assert!(std::path::Path::new(".github/ISSUE_TEMPLATE/census.yml").exists());
}