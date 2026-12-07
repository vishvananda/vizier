fn assert_sacred_boon_compiles_a_prevention_rider_and_end_step_companion() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_oracle_fixture(
        &source(
            "Sacred Boon",
            "Prevent the next 3 damage that would be dealt to target creature this turn. At the beginning of the next end step, put a +0/+1 counter on that creature for each 1 damage prevented this way.",
            "Instant",
        ),
        &ruleset,
    )
    .expect("Sacred Boon");
    assert!(matches!(
        &card.abilities[0].ast,
        crate::AbilityAst::SpellEffects(spell)
            if spell.targets[0].predicate
                == TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
                && spell.effects.as_slice()
                    == [EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
                        amount: crate::DamagePreventionAmount::Next(NumberExpr::Constant(3)),
                        subject: crate::DamagePreventionSubject::Recipient(EffectRecipient::Target),
                        source: crate::DamageSourceSpec::Any,
                        kind: crate::PreventedDamageKind::Any,
                        rider: crate::DamagePreventionRider::PutCountersEqualToPrevented {
                            counter: crate::CounterKind::PlusZeroPlusOne,
                            per: 1,
                        },
                    })]
    ));
    let shield_actions: Vec<_> = card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| match operation {
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::PreventionShieldWithCounterRider,
                inputs,
                ..
            } => Some(inputs.len()),
            _ => None,
        })
        .collect();
    assert_eq!(shield_actions, [5], "Sacred Boon must use its rider shield");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("Sacred Boon rules");
    let catalog = crate::build_catalog(vec![card], &linked).expect("Sacred Boon catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("Sacred Boon rules text"),
        "Prevent the next 3 damage that would be dealt to target creature this turn. At the beginning of the next end step, put a +0/+1 counter on that creature for each 1 damage prevented this way."
    );
    crate::compiler_ice_cumulative_tests::assert_chosen_landwalk_and_basic_land_mana_replacements_compile_typed();
    crate::compiler_ice_cumulative_tests::assert_cumulative_upkeep_land_payment_and_creature_entry_compile_typed();
}
