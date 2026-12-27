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

#[test]
fn an_attached_activation_offers_a_payment_to_copy_the_ability() {
    assert!(lowers(
        "Artifact — Equipment",
        "Whenever an ability of equipped creature is activated, if it isn't a mana ability, you \
         may pay {1}. If you do, copy that ability. You may choose new targets for the copy.",
    ));
}

#[test]
fn an_attack_on_the_player_with_the_initiative_is_a_group() {
    assert!(lowers(
        "Enchantment",
        "Whenever you attack the player who has the initiative, create a Treasure token.",
    ));
}
