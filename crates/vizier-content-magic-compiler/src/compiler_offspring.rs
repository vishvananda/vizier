//! CR 702.175: a printed additional casting cost and its conditional entry copy.
use crate::{AbilityAst, CardCoverage, EffectPrimitive, EffectRecipient, EffectSpec, ManaCostExpr};

pub(super) fn offspring(cost: ManaCostExpr) -> AbilityAst {
    let mut ast = AbilityAst::TriggeredEffects {
        trigger: Box::new(crate::TriggerSpec {
            event: crate::TriggerEventKind::ZoneChange,
            step: None,
            source_tap_condition: crate::SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: None,
            from_zone: None,
            to_zone: Some(crate::AbilityZone::Battlefield),
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            object_filter: None,
            controller_scope: crate::TriggerControllerScope::Any,
            exclude_source: false,
            subject: crate::TriggerSubject::Source,
            resolution_payment: None,
            resolution_sacrifice: None,
        }),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets: Vec::new(),
        mode_choice: None,
        effects: Vec::new(),
        duration: None,
    };
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &mut ast
    else {
        unreachable!()
    };
    trigger.intervening_condition = Some(crate::TriggerConditionSpec::SourceOffspringPaid(cost));
    *effects = vec![EffectSpec::Primitive(EffectPrimitive::Copy {
        subject: EffectRecipient::Source,
        copy: crate::compiler_copy_token::CopyTokenSpec {
            exception: crate::compiler_copy_token::CopyTokenException::BaseStats {
                power: 1,
                toughness: 1,
            },
            token: crate::TokenSpec {
                mana_cost: None,
                name: "Copy Token".to_owned(),
                transform_into: None,
                entry_mode: crate::TokenEntryMode::Standard,
                copy_target: true,
                colors: Vec::new(),
                supertypes: Vec::new(),
                permanent_types: vec![crate::PermanentType::Creature],
                subtypes: Vec::new(),
                power: 1,
                toughness: 1,
                keywords: Vec::new(),
                abilities: Vec::new(),
                abilities_as_sentence: false,
                self_reference_is_creature: false,
            },
        },
    })];
    ast
}

pub(super) fn finish(card: &mut crate::source::NormalizedCard, coverage: &mut CardCoverage) {
    if coverage.mechanic_ids.contains("offspring") {
        card.keywords.retain(|keyword| keyword != "Offspring");
    } else if card.keywords.iter().any(|keyword| keyword == "Offspring") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 9,
            detail: "Offspring requires its printed additional cost".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_cost_copy_and_catalog_roundtrip() {
        let source = include_str!("../../../fixtures/cards/offspring.jsonl");
        let rules = crate::default_ruleset().unwrap();
        let card = crate::compile_json_line(source.trim(), &rules).unwrap();
        assert!(
            card.coverage.diagnostics.is_empty(),
            "{:?}",
            card.coverage.diagnostics
        );
        let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        let artifact = crate::compile_cardpack_artifact(source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&artifact).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
        let mut catalog = loaded.catalog;
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), "Offspring {2}");
        let program = catalog.abilities[0].programs.resolution.unwrap();
        let vizier_rules::Operation::ConstInt { value, .. } =
            &mut catalog.programs[usize::try_from(program.index()).unwrap()].operations[0]
        else {
            panic!("copy power");
        };
        *value = 2;
        assert!(
            !crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id)
                .is_complete()
        );
    }
}
