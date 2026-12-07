use crate::cardinal::{CardinalVocabulary, DecimalSyntax, parse_decimal};

#[test]
fn decimal_syntax_preserves_lexical_policy_and_caller_numeric_domain() {
    use DecimalSyntax::{Canonical, LeadingPlusAndZeros};
    for value in [
        0_u64,
        1,
        9,
        10,
        255,
        256,
        65535,
        65536,
        u64::from(u32::MAX),
        u64::MAX,
    ] {
        let canonical = value.to_string();
        for syntax in [Canonical, LeadingPlusAndZeros] {
            assert_eq!(parse_decimal::<u64>(&canonical, syntax), Some(value));
            assert_eq!(
                parse_decimal::<u8>(&canonical, syntax),
                u8::try_from(value).ok()
            );
            assert_eq!(
                parse_decimal::<u16>(&canonical, syntax),
                u16::try_from(value).ok()
            );
            assert_eq!(
                parse_decimal::<i32>(&canonical, syntax),
                i32::try_from(value).ok()
            );
        }
        for padded in [
            format!("0{value}"),
            format!("+{value}"),
            format!("+00{value}"),
        ] {
            assert_eq!(parse_decimal::<u64>(&padded, Canonical), None);
            assert_eq!(
                parse_decimal::<u64>(&padded, LeadingPlusAndZeros),
                Some(value)
            );
        }
    }
    for invalid in [
        "",
        "+",
        "-0",
        "-1",
        "++1",
        "+-1",
        " 1",
        "1 ",
        "1\n",
        "١",
        "１",
        "1.0",
        "1e2",
        "1_000",
        "18446744073709551616",
    ] {
        for syntax in [Canonical, LeadingPlusAndZeros] {
            assert_eq!(parse_decimal::<u64>(invalid, syntax), None, "{invalid:?}");
        }
    }
    assert_eq!(parse_decimal::<i64>("-1", LeadingPlusAndZeros), None);
}

#[test]
fn sparse_cardinal_words_round_trip_without_inventing_aliases_or_bounds() {
    const WORDS: CardinalVocabulary = CardinalVocabulary::new(&[
        (17, "seventeen things"),
        (0, "none"),
        (u32::MAX, "all"),
        (1, "a thing"),
    ]);
    for (value, word) in [
        (0, "none"),
        (1, "a thing"),
        (17, "seventeen things"),
        (u32::MAX, "all"),
    ] {
        assert_eq!(WORDS.word(value), Some(word));
        assert_eq!(WORDS.parse_word(word), Some(value));
        for syntax in [DecimalSyntax::Canonical, DecimalSyntax::LeadingPlusAndZeros] {
            assert_eq!(WORDS.parse(word, syntax), Some(value));
        }
    }
    assert_eq!(WORDS.word(2), None);
    assert_eq!(WORDS.parse("2", DecimalSyntax::Canonical), Some(2));
    assert_eq!(WORDS.parse("02", DecimalSyntax::Canonical), None);
    assert_eq!(
        WORDS.parse("+02", DecimalSyntax::LeadingPlusAndZeros),
        Some(2)
    );
    for unknown in [
        "one",
        "a",
        "None",
        " none",
        "none ",
        "a things",
        "4294967296",
    ] {
        assert_eq!(
            WORDS.parse(unknown, DecimalSyntax::LeadingPlusAndZeros),
            None
        );
    }
}
