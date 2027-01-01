use crate::draw_returns::exercise;
use vizier_magic_wire::state::ZoneKind;

#[test]
fn individual_draws_resume_the_spell_from_both_recipient_roots() {
    exercise(
        include_str!("forbidden_crypt.jsonl"),
        "8b34b211-985b-4934-bb3b-8e6672685ac2",
        ZoneKind::Hand,
    );
}
