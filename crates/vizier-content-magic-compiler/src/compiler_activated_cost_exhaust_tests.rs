use crate::{AbilityAst, AdditionalCostSpec, PermanentType, TargetSpecPredicate};

pub(crate) fn compiles_citanul_tap_cost_for_an_artifact_or_creature() {
    let source = r#"{"oracle_id":"ce291948-125d-493d-8770-8b3aac515f9b","name":"Citanul Stalwart","layout":"normal","mana_cost":"{G}","type_line":"Creature — Elf Druid Soldier","oracle_text":"{T}, Tap an untapped artifact or creature you control: Add one mana of any color.","power":"1","toughness":"1"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &crate::default_ruleset().expect("ruleset"))
            .expect("Citanul Stalwart");
    let Some(AbilityAst::ActivatedEffects {
        activation,
        additional_costs,
        ..
    }) = compiled.abilities.first().map(|ability| &ability.ast)
    else {
        panic!("Stalwart mana ability is not an activated ability");
    };

    assert!(activation.mana_ability);
    assert_eq!(activation.mana_kind_choices.len(), 5);
    assert_eq!(
        additional_costs,
        &[AdditionalCostSpec::Exhaust(
            TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                PermanentType::Artifact,
                PermanentType::Creature
            ])
        )]
    );
    assert_eq!(activation.mana_spend_restrictions, Vec::new());
    assert_eq!(
        &compiled.abilities[0].spec.additional_costs,
        additional_costs
    );
}
