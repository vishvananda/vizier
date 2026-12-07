use crate::{AbilityAst, EffectSpec};

fn subtypes(ast: AbilityAst) -> Option<Vec<String>> {
    let AbilityAst::StaticEffects { effects, .. } = ast else {
        return None;
    };
    effects.into_iter().find_map(|effect| match effect {
        EffectSpec::StaticPowerToughness { selector, .. } => Some(selector.subtypes),
        _ => None,
    })
}

#[test]
fn a_status_word_is_never_a_subtype_name() {
    super::assert_packet_contracts();
    for word in super::STATUS_WORDS {
        assert!(!super::is_subtype_name(word), "{word}");
        assert!(
            !super::is_subtype_name(&format!("{word} Goblin")),
            "{word} Goblin"
        );
    }
    assert!(super::is_subtype_name("Goblin"));
    assert!(super::is_subtype_name("Cat Warrior"));
}

#[test]
fn a_subtype_anthem_preserves_its_subtype() {
    let compiled = crate::compiler_static_power_toughness::compile_static_fixture(
        "Other Griffin creatures get +1/+1.",
        "Enchantment",
    );
    assert_eq!(subtypes(compiled.ast), Some(vec!["Griffin".to_owned()]));
}

#[test]
fn no_status_anthem_reads_its_word_as_a_subtype() {
    for clause in [
        "Attacking creatures get -1/-0.",
        "Blocking creatures get +0/+1.",
        "Tapped creatures get -1/-1.",
        "Untapped creatures get +0/+2.",
    ] {
        let compiled =
            crate::compiler_static_power_toughness::compile_static_fixture(clause, "Enchantment");
        let found = subtypes(compiled.ast).expect("static power/toughness selector");
        assert!(
            found
                .iter()
                .all(|subtype| !super::STATUS_WORDS.contains(&subtype.as_str())),
            "{clause} read as subtypes {found:?}"
        );
    }
}
