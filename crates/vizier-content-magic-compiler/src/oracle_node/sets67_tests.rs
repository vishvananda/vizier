//! Tests of operands and filters: the attachments of a target that earlier
//! instructions did not move.

fn lowers(type_line: &str, text: &str) -> bool {
    super::tests::audit(type_line, text)
        .iter()
        .all(|ability| ability.refusals.is_empty())
}

#[test]
fn a_nested_instruction_reads_the_attachments_of_a_target_that_stayed() {
    assert!(lowers(
        "Sorcery",
        "Gain control of target creature until end of turn. Untap that creature. It gains haste \
         until end of turn. If it's equipped, you may destroy all Equipment attached to that \
         creature.",
    ));
}
