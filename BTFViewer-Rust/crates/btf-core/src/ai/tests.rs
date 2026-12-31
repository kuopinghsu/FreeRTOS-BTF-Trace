use super::prompt::*;
use super::*;

#[test]
fn spec_loads() {
    assert_eq!(templates().len(), 20);
    assert!(spec()["tool_catalog"].as_array().unwrap().len() >= 50);
    assert_eq!(normalize_context_mode("Full-Evidence"), MODE_FULL);
    assert_eq!(max_tool_rounds("auto_investigate"), 8);
}

#[test]
fn compare_tools_say_which_tab_is_the_baseline() {
    for name in ["compare_performance", "regression_explain"] {
        let catalog = spec()["tool_catalog"].as_array().unwrap();
        let tool = catalog.iter().find(|t| t["function"]["name"] == name).unwrap();
        let tabs = &tool["function"]["parameters"]["properties"];
        assert!(tabs["tab_a"]["description"].as_str().unwrap().starts_with("Baseline A tab"), "{name}");
        assert!(tabs["tab_b"]["description"].as_str().unwrap().starts_with("Candidate B tab"), "{name}");
    }
}

#[test]
fn jump_tokens() {
    assert_eq!(format_jump_time_token(1205000.0), "1205000");
    assert_eq!(format_jump_time_token(1205000.5), "1205000.5");
}
