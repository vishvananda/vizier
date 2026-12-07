use crate::{EffectSpec, GrantedKeyword, ManaColor, StaticPermanentSelector, Supertype};

fn power_toughness(clause: &str) -> (i64, i64, StaticPermanentSelector, Option<GrantedKeyword>) {
    let ability =
        crate::compiler_static_power_toughness::compile_static_fixture(clause, "Enchantment").ast;
    let crate::AbilityAst::StaticEffects { effects, .. } = ability else {
        panic!("{ability:?}");
    };
    let [
        EffectSpec::StaticPowerToughness {
            power,
            toughness,
            selector,
            keyword,
        },
    ] = effects.as_slice()
    else {
        panic!("{effects:?}");
    };
    (*power, *toughness, selector.clone(), *keyword)
}

#[test]
fn the_general_form_reads_values_and_a_granted_keyword() {
    let (power, toughness, selected, keyword) =
        power_toughness("Legendary creatures you control get +1/+1 and have vigilance.");
    assert_eq!((power, toughness), (1, 1));
    assert_eq!(selected.supertype, Some(Supertype::Legendary));
    assert!(keyword.is_some());
    let (power, toughness, selected, keyword) =
        power_toughness("Other blue creatures you control get +0/+2.");
    assert_eq!((power, toughness, keyword), (0, 2, None));
    assert_eq!(selected.color, Some(ManaColor::Blue));
    selected_static_modifiers_roundtrip_qualified_subtype_subjects();
}

fn selected_static_modifiers_roundtrip_qualified_subtype_subjects() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for text in [
        "Other Vampire creatures you control get +1/+1 and have first strike.",
        "Other Knight creatures you control get +1/+1 and have indestructible.",
        "Other Soldier creatures you control get +0/+1.",
        "Other white Elf creatures your opponents control get +0/+2.",
        "Untapped legendary Elf creatures you control get +2/+3 and have vigilance.",
        "Artifacts or enchantments you control get +1/+1.",
        "All Slivers have shroud.",
        "Other Zombie creatures get +1/+1 and have swampwalk.",
        "Other Zombies get +1/+1 and have deathtouch.",
    ] {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000007031",
            "name": "Generic Qualified Subtype Modifier",
            "layout": "normal",
            "type_line": "Enchantment",
            "oracle_text": text,
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset)
            .unwrap_or_else(|error| panic!("compile {text}: {error:?}"));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rendered text");
        assert_eq!(rendered, text);
    }
}

#[test]
fn colorless_object_set_preserves_its_controller() {
    let card = crate::compiler_activated_tests::compile_activation_fixture(
        "Put a +1/+1 counter on each colorless creature you control.",
        "Sorcery",
    );
    assert!(matches!(
        card.abilities[0].spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(crate::EffectPrimitive::PlaceCountersOnSet {
            selection,
            ..
        })] if selection.selector.color == Some(vizier_content_magic::PermanentSetColor::Constant(ManaColor::Colorless))
            && selection.selector.controller == Some(crate::EffectRecipient::AbilityController)
    ));
}
