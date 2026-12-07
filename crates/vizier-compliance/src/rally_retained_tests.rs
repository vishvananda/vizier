//! Exact hypothetical Rally selectors retained beside printed corpus cases.
#[test]
fn nonally_source_and_asymmetric_pump_agree_through_both_boundaries() {
    use crate::ExecutionPath;
    let mut session = crate::adapter::fixture_session_with_path();
    for (name, source, check) in [
        (
            "nonally-source",
            include_bytes!("testdata/rally-nonally-source-original.mtg").as_slice(),
            include_str!("testdata/rally-nonally-source-original.check"),
        ),
        (
            "asymmetric-pump",
            include_bytes!("testdata/rally-asymmetric-pump-original.mtg").as_slice(),
            include_str!("testdata/rally-asymmetric-pump-original.check"),
        ),
        (
            "ally-counter-printed-variants",
            include_bytes!("testdata/ally-counter-printed-variants-original.mtg").as_slice(),
            include_str!("testdata/ally-counter-printed-variants-original.check"),
        ),
        (
            "rally-unlabelled-subtype-entry",
            include_bytes!("testdata/rally-unlabelled-subtype-entry-original.mtg").as_slice(),
            include_str!("testdata/rally-unlabelled-subtype-entry-original.check"),
        ),
    ] {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = session(source, name, path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, 0, "{name} {path:?}: {output}");
            for fact in check.lines().filter(|line| !line.is_empty()) {
                if let Some(field) = fact.strip_suffix(" = absent;") {
                    let prefix = format!("{field} = ");
                    assert!(
                        !output.lines().any(|line| line.starts_with(&prefix)),
                        "{name} {path:?}: expected {fact}\n{output}"
                    );
                } else {
                    assert!(
                        output.lines().any(|line| line == fact),
                        "{name} {path:?}: missing {fact}\n{output}"
                    );
                }
            }
        }
    }
}
