use super::*;

pub(crate) fn nonhand_usage_round_trips() {
    let mut usage = PlayerTurnUsage {
        turn: vizier_magic::state::TurnId(7),
        lands_played: 0.into(),
        cards_drawn: 1.into(),
        drew_in_draw_step: false,
        would_draw: false,
        spells_cast: 4.into(),
        previous_turn_spells_cast: 8.into(),
        nonhand_spells_cast: 3.into(),
        qualified_spells_cast: [vizier_core::CheckedI64::ZERO;
            vizier_content_magic::SpellCastQualifier::ALL.len()],
        attacks_declared: 0.into(),
    };
    let x = vizier_content_magic::SpellCastQualifier::ManaCostContainsX;
    usage.qualified_spells_cast[x.index()] = 1.into();
    let encoded = encode_turn_usage(&usage);
    assert_eq!(decode_turn_usage(encoded.clone()).unwrap(), usage);
    let mut unknown = encoded.clone();
    unknown.qualified_spells_cast[0].qualifier = 255;
    assert!(decode_turn_usage(unknown).is_err());
    let mut duplicate = encoded;
    duplicate
        .qualified_spells_cast
        .push(duplicate.qualified_spells_cast[0]);
    assert!(decode_turn_usage(duplicate).is_err());
    let mut reset = usage.clone();
    reset.nonhand_spells_cast = 0.into();
    assert_ne!(encode_turn_usage(&usage), encode_turn_usage(&reset));
}
