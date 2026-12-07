//! Bind typed evoke costs and their conditional entry triggers.

use crate::source::NormalizedCard;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

use crate::{CardCoverage, Diagnostic, UnsupportedReason};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct EvokeSpec {
    pub(super) mana_cost: crate::ManaCostExpr,
    pub(super) exile_color: Option<vizier_content_magic::ManaColor>,
}

pub(super) fn validate_source_keyword(card: &NormalizedCard, coverage: &mut CardCoverage) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Evoke"))
        && card.faces.iter().all(|face| face.evoke_cost.is_none())
    {
        coverage.diagnostics.push(Diagnostic {
            reason: UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 5,
            detail: "Evoke requires a printed alternative cost".to_owned(),
        });
    }
}

pub(super) fn record(coverage: &mut CardCoverage) {
    coverage
        .syntax_forms
        .insert("keyword.evoke_mana".to_owned());
    coverage.mechanic_ids.insert("casting.evoke".to_owned());
}

pub(super) fn trigger_ast() -> crate::AbilityAst {
    crate::AbilityAst::TriggeredEffects {
        trigger: Box::new(crate::TriggerSpec {
            event: crate::TriggerEventKind::ZoneChange,
            step: None,
            source_tap_condition: crate::SourceTapCondition::Any,
            additional_events: Vec::new(),
            activation_cost_filter: crate::TriggerActivationCostFilter::Any,
            activation_kind_filter: crate::TriggerActivationKindFilter::Any,
            observation_condition: None,
            intervening_condition: Some(crate::TriggerConditionSpec::SourceWasEvoked),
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
        effects: vec![crate::EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
        duration: None,
    }
}

#[derive(Clone, Copy)]
pub(super) enum EvokeForm {
    Exile,
    Mana,
}
pub(super) fn registry() -> &'static vizier_content_text::syntax::SyntaxFormRegistry<EvokeForm> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<EvokeForm>> =
        std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<EvokeForm>::new(vec![
            SyntaxForm {
                id: "mtg.keyword.evoke.exile",
                mechanic: "casting.evoke",
                recognizer: EvokeForm::Exile,
                fixtures: &["fixtures/cards/registered-keyword-procedures.jsonl"],
            },
            SyntaxForm {
                id: "mtg.keyword.evoke.mana",
                mechanic: "casting.evoke",
                recognizer: EvokeForm::Mana,
                fixtures: &["fixtures/cards/registered-keyword-procedures.jsonl"],
            },
        ])
        .expect("unique Evoke registrations with fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registry())
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_evoke_costs_roundtrip_with_their_conditional_trigger() {
        let ruleset = crate::default_ruleset().unwrap();
        for cost in ["{0}", "{1}{G}", "{2}{W}{W}", "{G/U}"] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000007274","name":"Generic Evoke Subject","layout":"normal","mana_cost":"{{5}}","type_line":"Creature — Elemental","oracle_text":"Evoke {cost} (You may cast this spell for its evoke cost. If you do, it's sacrificed when it enters.)","power":"2","toughness":"2","keywords":["Evoke"]}}"#
            );
            let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
            assert_eq!(
                compiled.card.faces[0].evoke_cost,
                Some(
                    crate::catalog_builder::parse_mana_cost(
                        &crate::source::parse_mana_cost(cost).unwrap()
                    )
                    .unwrap()
                )
            );
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let pack = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&pack).unwrap();
            let face = &loaded.catalog.faces[0];
            assert_ne!(face.evoke_cost.unwrap(), face.mana_cost);
            let ability = loaded.catalog.ability(face.abilities[0]).unwrap();
            assert_eq!(
                ability.trigger.as_ref().unwrap().intervening_condition,
                Some(crate::TriggerConditionDefinition::SourceWasEvoked)
            );
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(face.card)
                    .plain_text(&loaded.catalog)
                    .unwrap();
            assert_eq!(rendered, format!("Evoke {cost}"));
        }
    }

    pub(crate) fn colored_exile_evoke_costs_compile_and_roundtrip() {
        for color in ["white", "blue", "black", "red", "green"] {
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-000000007275","name":"Generic Pitch Evoke Subject","layout":"normal","mana_cost":"{{4}}","type_line":"Creature — Elemental","oracle_text":"Evoke—Exile a {color} card from your hand.","power":"2","toughness":"2","keywords":["Evoke"]}}"#
            );
            let compiled =
                crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(loaded.catalog.faces[0].evoke_additional_costs.len(), 1);
            let rendered =
                crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
                    .render_card(loaded.catalog.cards[0].id)
                    .plain_text(&loaded.catalog)
                    .unwrap();
            assert_eq!(
                rendered,
                format!("Evoke—Exile a {color} card from your hand.")
            );
        }
    }
    pub(crate) fn evoke_metadata_requires_a_printed_cost() {
        let ruleset = crate::default_ruleset().unwrap();
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007274","name":"Generic Missing Cost","layout":"normal","mana_cost":"{5}","type_line":"Creature — Elemental","oracle_text":"","power":"2","toughness":"2","keywords":["Evoke"]}"#;
        assert!(crate::compile_json_line(source, &ruleset).is_err());
    }
}
