use super::parse_mana_symbol;
use crate::{ManaKind, ManaSymbol};

pub(crate) fn colored_hybrid_symbols_keep_both_payment_colors() {
    assert_eq!(
        parse_mana_symbol("G/W").unwrap(),
        ManaSymbol::Hybrid(ManaKind::Green, ManaKind::White)
    );
    assert_eq!(
        parse_mana_symbol("B/R").unwrap(),
        ManaSymbol::Hybrid(ManaKind::Black, ManaKind::Red)
    );
}

pub(crate) fn two_or_color_symbols_keep_the_generic_alternative() {
    assert_eq!(
        parse_mana_symbol("2/W").unwrap(),
        ManaSymbol::GenericHybrid(2, ManaKind::White)
    );
    for invalid in ["1/W", "3/W", "2/C", "G/G", "C/W", "W/C"] {
        assert!(parse_mana_symbol(invalid).is_err(), "{invalid}");
    }
}
