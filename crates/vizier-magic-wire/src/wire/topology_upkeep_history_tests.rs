use super::*;

pub(crate) fn previous_turn_spell_counts_round_trip_independently_of_current_counts() {
    let usage = PlayerTurnUsage {
        turn: vizier_magic::state::TurnId(7),
        lands_played: 1.into(),
        cards_drawn: 2.into(),
        drew_in_draw_step: false,
        would_draw: false,
        spells_cast: 1.into(),
        previous_turn_spells_cast: 3.into(),
        nonhand_spells_cast: 1.into(),
        qualified_spells_cast: [vizier_core::CheckedI64::ZERO;
            vizier_content_magic::SpellCastQualifier::ALL.len()],
        attacks_declared: 0.into(),
    };
    assert_eq!(decode_turn_usage(encode_turn_usage(&usage)).unwrap(), usage);
}
