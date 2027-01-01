use crate::draw_returns::exercise;
use vizier_magic_wire::state::ZoneKind;

#[test]
fn individual_draws_resume_the_spell_from_both_recipient_roots() {
    exercise(
        include_str!("out_of_the_tombs.jsonl"),
        "473a7998-669d-4181-83fe-f178a2e781f0",
        ZoneKind::Battlefield,
    );
}
