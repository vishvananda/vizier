//! Cascade lowers to a source-spell cast trigger and one typed procedure.
use crate::{AbilityAst, AbilityZone, EffectSpec, TriggerEventKind, TriggerSubject};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind};

pub(super) fn cascade() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    trigger.event = TriggerEventKind::SpellCast;
    trigger.step = None;
    trigger.subject = TriggerSubject::Source;
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![AbilityZone::Stack],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Cascade],
            duration: None,
        },
        "keyword.cascade",
        "casting.cascade",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    matches!(effect, EffectSpec::Cascade).then(|| Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::RevealProposal,
            Capability::CoreAction(ActionKind::Cascade),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::Cascade,
                inputs: Vec::new(),
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) use tests::cascade_compiles_and_roundtrips_without_card_identity;

#[cfg(test)]
mod tests {
    pub(crate) fn cascade_compiles_and_roundtrips_without_card_identity() {
        let base = crate::default_ruleset().unwrap();
        for (kind, text, expected) in [
            ("Creature — Bear", "Cascade", "Cascade"),
            (
                "Sorcery",
                "Cascade\nTarget player draws a card.",
                "Cascade\nTarget player draws a card.",
            ),
            ("Creature — Bear", "Cascade\nCascade", "Cascade\nCascade"),
            ("Creature — Bear", "Cascade, cascade", "Cascade, cascade"),
            (
                "Creature — Bear",
                "Cascade, cascade, cascade",
                "Cascade, cascade, cascade",
            ),
            (
                "Creature — Bear",
                "Flying\nCascade, cascade",
                "Flying\nCascade, cascade",
            ),
            (
                "Creature — Bear",
                "Cascade, cascade, cascade, cascade",
                "Cascade, cascade, cascade, cascade",
            ),
        ] {
            let keywords = if text.starts_with("Flying") {
                vec!["Flying", "Cascade"]
            } else {
                vec!["Cascade"]
            };
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000000c85",
                "name":"Generic Cascading Subject", "layout":"normal", "mana_cost":"{4}",
                "type_line":kind, "oracle_text":text, "keywords":keywords,
                "power":"3", "toughness":"3"})
            .to_string();
            let card = crate::compile_json_line(&source, &base).unwrap();
            let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &ruleset).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            assert_eq!(rendered, expected);
            let face = &catalog.faces[0];
            for ability in &catalog.abilities {
                if catalog
                    .registries
                    .mechanics
                    .get(ability.mechanic)
                    .unwrap()
                    .external_id
                    != "casting.cascade"
                {
                    continue;
                }
                let current = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                    .render_current(face.name, &[ability.id], &[], &[]);
                assert!(current.errors.is_empty());
                assert_eq!(current.blocks.len(), 1);
                assert_eq!(current.blocks[0].plain_text(&catalog).unwrap(), "Cascade");
            }
            let compiled = crate::compile_json_line(&source, &base).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let decoded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(decoded.catalog, catalog);
        }
    }
}
