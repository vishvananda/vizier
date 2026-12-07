use super::{ToolError, run};
use std::ffi::OsString;
#[test]
fn game_selection_admits_only_magic() {
    for arguments in [
        vec!["compiler-hash", "--game", "unknown"],
        vec!["compiler-hash", "--game"],
    ] {
        assert!(matches!(
            run(arguments.into_iter().map(OsString::from)),
            Err(ToolError::Usage)
        ));
    }
    for arguments in [
        vec!["compiler-hash"],
        vec!["compiler-hash", "--game", "magic"],
        vec!["compiler-hash", "--game", "mtg"],
    ] {
        run(arguments.into_iter().map(OsString::from)).unwrap();
    }
}
