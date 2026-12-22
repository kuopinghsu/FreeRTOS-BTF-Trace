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
fn jump_tokens() {
    assert_eq!(format_jump_time_token(1205000.0), "1205000");
    assert_eq!(format_jump_time_token(1205000.5), "1205000.5");
}
