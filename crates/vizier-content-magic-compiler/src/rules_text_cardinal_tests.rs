#[test]
fn cardinals_share_words_and_bounded_digits() {
    assert_eq!(parse_cardinal("a"), Some(1));
    assert_eq!(parse_cardinal("seven"), Some(7));
    assert_eq!(parse_cardinal("eight"), Some(8));
    assert_eq!(parse_cardinal("9"), Some(9));
    assert_eq!(parse_cardinal("0"), None);
    let parse_unbounded = vizier_content_magic::parse_nonnegative_cardinal;
    for (source, value) in [
        ("zero", 0),
        ("one", 1),
        ("twenty", 20),
        ("a", 1),
        ("twice", 2),
        ("00", 0),
        ("+02", 2),
        ("4294967295", u32::MAX),
    ] {
        assert_eq!(parse_unbounded(source), Some(value));
        assert_eq!(
            parse_cardinal(source),
            (1..=u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
                .contains(&value)
                .then_some(value)
        );
    }
    for invalid in [
        "",
        "+",
        "-0",
        "-1",
        "One",
        " a",
        "a ",
        "1\n",
        "1.0",
        "１",
        "4294967296",
    ] {
        assert_eq!(parse_unbounded(invalid), None, "{invalid:?}");
        assert_eq!(parse_cardinal(invalid), None, "{invalid:?}");
    }
}
