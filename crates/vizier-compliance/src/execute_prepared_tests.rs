//! Exercise prepared cleanup through the compliance command and replay path.
pub(super) fn assert_cleanup_fixture() {
    for (source, category) in [
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/prepared-zone-cleanup.mtg"
            ),
            crate::CaseCategory::Illegal,
        ),
        (
            include_str!("../../../compliance/cases/foundation/05-effects/prepared-entry.mtg"),
            crate::CaseCategory::Legal,
        ),
    ] {
        assert_fixture(source, category);
    }
}

fn assert_fixture(source: &str, category: crate::CaseCategory) {
    let parsed = crate::parse_input(source, "prepared-lifecycle.mtg").unwrap();
    let pack = crate::compile_fixture_pack(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    vizier_magic::fault_capture::arm();
    let executed = crate::execute_fixture(fixture, &input).unwrap_or_else(|error| {
        panic!(
            "prepared cleanup: {error:?}, {:?}",
            vizier_magic::fault_capture::notes()
        )
    });
    vizier_magic::fault_capture::disarm();
    assert_eq!(executed.report.category, category);
}
