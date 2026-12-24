use crate::{AbilityAst, ManaSpendRestrictionSpec, PermanentType};

pub(super) fn somberwald_sage_compiles_creature_only_restricted_mana() {
    let source = r#"{"oracle_id":"f249db15-09fa-4a1c-9461-9ae803c219b6","name":"Somberwald Sage","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Human Druid","oracle_text":"{T}: Add three mana of any one color. Spend this mana only to cast creature spells.","power":"0","toughness":"1"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("Somberwald Sage");
    let Some(AbilityAst::ActivatedEffects { activation, .. }) =
        compiled.abilities.first().map(|ability| &ability.ast)
    else {
        panic!("Sage mana ability is not an activated ability");
    };

    assert!(activation.mana_ability);
    assert_eq!(activation.mana_kind_choices.len(), 5);
    assert_eq!(
        activation.mana_spend_restrictions,
        [ManaSpendRestrictionSpec::cast_card_type(
            crate::RegionCardType::Permanent(PermanentType::Creature),
        )]
    );
    let spec_activation = compiled.abilities[0]
        .spec
        .activation
        .as_ref()
        .expect("Sage activation spec");
    assert_eq!(
        spec_activation.mana_spend_restrictions,
        activation.mana_spend_restrictions
    );
}
