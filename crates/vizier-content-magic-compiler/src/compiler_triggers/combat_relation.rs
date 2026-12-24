use crate::{
    AbilityAst, AbilityZone, CombatCountSpec, EffectDuration, EffectRecipient, EffectSpec,
    ManaColor, NumberExpr, PermanentType, SourceTapCondition, StaticControllerScope,
    StaticPermanentSelector, TargetSpecPredicate, TriggerControllerScope, TriggerSpec,
    TriggerSubject,
};

/// Construct intrinsic Rampage for Oracle and structured source adapters.
#[must_use]
pub fn rampage_keyword(amount: i64) -> Option<AbilityAst> {
    (amount > 0).then(|| AbilityAst::StaticGrantAbility {
        condition: None,
        selector: StaticPermanentSelector {
            permanent_types: vec![PermanentType::Creature],
            type_match: crate::StaticTypeMatch::Any,
            excluded_permanent_types: Vec::new(),
            subtypes: Vec::new(),
            supertype: None,
            color: None,
            color_negated: false,
            controller: StaticControllerScope::Any,
            tapped: None,
            source_tapped: None,
            object_filter: None,
            attacking: false,
            blocking: false,
            object_relation: crate::StaticObjectRelation::Source,
            predicate: None,
        },
        granted: Box::new(rampage_ability(amount)),
        granted_syntax: "trigger.rampage",
        granted_mechanic: "trigger.rampage",
        granted_ability_ordinal: 0,
    })
}

pub(crate) fn rampage_ability(amount: i64) -> AbilityAst {
    AbilityAst::TriggeredEffects {
        trigger: Box::new(TriggerSpec {
            observation_condition: None,
            event: crate::TriggerEventKind::BecomesBlocked,
            additional_events: Vec::new(),
            step: None,
            source_tap_condition: SourceTapCondition::Any,
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            intervening_condition: None,
            from_zone: None,
            to_zone: None,
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![EffectSpec::CombatCountPowerToughness {
            power: NumberExpr::Constant(amount),
            toughness: NumberExpr::Constant(amount),
            count: CombatCountSpec::BlockersBeyondFirst,
            recipient: EffectRecipient::Source,
        }],
        duration: Some(EffectDuration::UntilEndOfTurn),
    }
}

/// A single color keeps the established one-color spelling so that every
/// authored color filter has exactly one typed representation.
pub(crate) fn color_predicate(mut colors: Vec<ManaColor>) -> TargetSpecPredicate {
    if colors.len() == 1 {
        TargetSpecPredicate::PermanentColor(colors.remove(0))
    } else {
        TargetSpecPredicate::PermanentColors(colors)
    }
}

#[cfg(test)]
pub(super) fn assert_blue_black_combat_pump_contract() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c0b1","name":"Generic Color Combat Pump","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Kavu","oracle_text":"Whenever this creature blocks or becomes blocked by one or more blue and/or black creatures, this creature gets +3/+3 until end of turn.","power":"2","toughness":"2"}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let source: crate::CardSource = serde_json::from_str(source).unwrap();
    let card = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &ruleset)
        .expect("generic blue-or-black combat pump compiles");
    let linked_ruleset =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked_ruleset).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("artifact-valid combat pump");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(
        rendered.errors.is_empty(),
        "render errors: {:#?}",
        rendered.errors
    );
    assert_eq!(
        rendered.plain_text(&catalog).expect("rendered rules text"),
        "Whenever this creature blocks or becomes blocked by one or more blue and/or black creatures, this creature gets +3/+3 until end of turn."
    );
}
