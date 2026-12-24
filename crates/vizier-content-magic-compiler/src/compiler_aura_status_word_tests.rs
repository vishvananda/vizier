#[test]
fn a_subtype_anthem_preserves_its_subtype() {
    let compiled = crate::compiler_static_power_toughness::compile_static_fixture(
        "Other Griffin creatures get +1/+1.",
        "Enchantment",
    );
    let selector = compiled.static_selector.expect("static selector");
    assert_eq!(selector.subtypes, ["Griffin"]);
}

#[test]
fn no_status_anthem_reads_its_word_as_a_subtype() {
    for (clause, attacking, blocking, tapped) in [
        ("Attacking creatures get -1/-0.", true, false, None),
        ("Blocking creatures get +0/+1.", false, true, None),
        ("Tapped creatures get -1/-1.", false, false, Some(true)),
        ("Untapped creatures get +0/+2.", false, false, Some(false)),
    ] {
        let compiled =
            crate::compiler_static_power_toughness::compile_static_fixture(clause, "Enchantment");
        let selector = compiled
            .static_selector
            .expect("static power/toughness selector");
        let found = &selector.subtypes;
        assert_eq!(
            (selector.attacking, selector.blocking, selector.tapped),
            (attacking, blocking, tapped),
            "{clause}"
        );
        assert!(
            found
                .iter()
                .all(|subtype| !super::STATUS_WORDS.contains(&subtype.as_str())),
            "{clause} read as subtypes {found:?}"
        );
    }
}
