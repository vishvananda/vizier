//! Myriad is a source attack trigger, not a static keyword flag.
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectSpec, PermanentType, SourceTapCondition,
    TriggerControllerScope, TriggerStep, TriggerSubject, ZoneMoveDestination, ZoneMovePlacement,
};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn myriad() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::EndOfCombat,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = TriggerSubject::Source;
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::OfferAttackingCopiesForOtherOpponents {
                token: copy_substrate(),
            }],
        ),
        "keyword.myriad",
        "keyword.myriad",
    )
}

fn copy_substrate() -> crate::TokenSpec {
    crate::TokenSpec {
        mana_cost: None,
        transform_into: None,
        entry_mode: crate::TokenEntryMode::Standard,
        name: "Copy Token".to_owned(),
        copy_target: true,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![PermanentType::Creature],
        subtypes: Vec::new(),
        power: 0,
        toughness: 0,
        keywords: Vec::new(),
        abilities: Vec::new(),
        abilities_as_sentence: false,
        self_reference_is_creature: false,
    }
}

pub(crate) fn schedule_plan(spec: &AbilitySpec) -> Option<crate::compiler_schedule::ScheduledPlan> {
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || spec.duration.is_some()
        || !matches!(
            spec.effects.as_slice(),
            [EffectSpec::OfferAttackingCopiesForOtherOpponents { .. }]
        )
    {
        return None;
    }
    let source = Register::new(0, ValueType::Object);
    let definition = Register::new(1, ValueType::Definition);
    let ability = Register::new(2, ValueType::Ability);
    let defender = Register::new(3, ValueType::Player);
    let primary = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, definition, ability, defender],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::OfferAttackingCopiesForOtherOpponents),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::OfferAttackingCopiesForOtherOpponents,
                inputs: vec![source, definition, ability, defender],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };
    Some(crate::compiler_schedule::ScheduledPlan::new(
        primary,
        crate::compiler_schedule::DelayedTiming::Boundary(vizier_rules::ScheduleBoundaryKind::any(
            vizier_rules::ScheduleStep::EndOfCombat,
        )),
        crate::compiler_schedule::ScheduledAction::MoveCapturedObjectSet(
            ZoneMoveDestination::SharedRegion {
                region: vizier_rules::RegionKind::Exile,
                placement: ZoneMovePlacement::Top,
            },
        ),
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn oracle_myriad_lowers_to_a_source_attack_and_one_copy_instruction() {
        let ruleset = crate::default_ruleset().unwrap();
        for text in [
            "Myriad",
            "Myriad (Whenever this creature attacks, for each opponent other than defending player, you may create a token copy that's tapped and attacking that player or a planeswalker they control. Exile the tokens at end of combat.)",
            "Haste\nMyriad",
            "Myriad, myriad",
        ] {
            let source = serde_json::json!({ "oracle_id": "00000000-0000-4000-8000-00000000a116", "name": "Generic Attack Copy Subject", "layout": "normal", "type_line": "Creature", "oracle_text": text, "keywords": ["Myriad", "Haste"], "power": "2", "toughness": "3" }).to_string();
            let card = crate::compile_json_line(&source, &ruleset).unwrap();
            let primary = card
                .abilities
                .iter()
                .filter(|ability| ability.intrinsic && ability.mechanic_id == "keyword.myriad")
                .collect::<Vec<_>>();
            assert_eq!(primary.len(), if text == "Myriad, myriad" { 2 } else { 1 });
            for ability in primary {
                let trigger = ability.spec.trigger.as_ref().unwrap();
                assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
                assert_eq!(trigger.subject, TriggerSubject::Source);
                assert!(ability.spec.targets.is_empty());
                assert!(matches!(
                    ability.program.operations.as_slice(),
                    [
                        Operation::ApplyAction {
                            kind: ActionKind::OfferAttackingCopiesForOtherOpponents,
                            ..
                        },
                        Operation::Return
                    ]
                ));
            }
        }
    }
    pub(crate) fn repeated_myriad_in_one_clause_has_distinct_delayed_links() {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a118", "name":"Generic Repeated Myriad", "layout":"normal", "type_line":"Creature", "oracle_text":"Myriad, myriad", "power":"2", "toughness":"3", "keywords":["Myriad"]}).to_string();
        let base = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(&source, &base).unwrap();
        let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        crate::catalog_ability_shapes(&catalog).unwrap();
        let primary = catalog
            .abilities
            .iter()
            .filter(|ability| vizier_content_magic::is_myriad_keyword(&catalog, ability))
            .collect::<Vec<_>>();
        assert_eq!(primary.len(), 2);
        assert_ne!(
            primary[0].link.unwrap().group,
            primary[1].link.unwrap().group
        );
    }

    pub(crate) fn myriad_and_intrinsic_keywords_keep_their_printed_positions() {
        let base = crate::default_ruleset().unwrap();
        // Retain the unsorted source metadata for separate paragraphs: printed
        // positions must dominate the registry order. Inline lists keep theirs.
        for text in [
            "Flying\nMyriad",
            "Myriad\nFlying",
            "Myriad\nFlying\nMyriad",
            "Flying, myriad",
            "Myriad, flying",
            "Flying, myriad, myriad",
            "Myriad, myriad, flying",
            "Trample, myriad\nGeneric Myriad Flyer's power is equal to the number of card types among cards in all graveyards and its toughness is equal to that number plus 1.",
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a117", "name":"Generic Myriad Flyer", "layout":"normal", "type_line":"Creature", "oracle_text":text, "power":"2", "toughness":"3", "keywords": if text.starts_with("Trample") { vec!["Trample", "Myriad"] } else if text.starts_with("Flying,") { vec!["Flying", "Myriad"] } else { vec!["Myriad", "Flying"] }}).to_string();
            let compiled = crate::compile_json_line(&source, &base).unwrap();
            let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
            let face = &catalog.faces[0];
            let current = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_current(face.name, &face.abilities, &face.keywords, &[]);
            assert!(current.is_complete(), "{:?}", current.errors);
            assert_eq!(current.blocks, report.blocks);
        }
    }

    pub(crate) fn oracle_myriad_renders_decodes_and_round_trips() {
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a116", "name":"Generic Attack Copy Subject", "layout":"normal", "type_line":"Creature", "oracle_text":"Myriad", "power":"2", "toughness":"3", "keywords":["Myriad"]}).to_string();
        let base = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(&source, &base).unwrap();
        let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled)).unwrap();
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &ruleset).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        assert_eq!(loaded.catalog.canonical_hash(), catalog.canonical_hash());
        let ability = catalog
            .abilities
            .iter()
            .find(|ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == crate::TriggerEventKind::AttackersDeclared
                })
            })
            .unwrap();
        assert!(vizier_content_magic::is_myriad_keyword(&catalog, ability));
        let mut corrupt = ability.clone();
        corrupt.trigger.as_mut().unwrap().captures.clear();
        assert!(!vizier_content_magic::is_myriad_keyword(&catalog, &corrupt));
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).unwrap(), "Myriad");
    }
}
