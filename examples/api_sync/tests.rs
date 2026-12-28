use super::*;
#[test]
fn accepts_only_hevy_documents() {
    validate(&std::fs::read_to_string(capture_path()).unwrap()).unwrap();
    for invalid in ["<html>", "{}", r#"{"openapi":"3.0","paths":{}}"#] {
        assert!(validate(invalid).is_err());
    }
}
