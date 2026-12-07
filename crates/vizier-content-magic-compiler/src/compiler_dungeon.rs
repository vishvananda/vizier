// The three venture dungeon diagrams and room instructions are transcribed from the official AFR card images:
//
// - https://media.wizards.com/2021/afr/en_yu0OoWrZHr.png
// - https://media.wizards.com/2021/afr/en_4MqeT8nWd9.png
// - https://media.wizards.com/2021/afr/en_fZkwUeSE1i.png
//
// The source identifiers are UUIDv5 of the stable image URLs. The bundled
// source uses the released Oracle Grammar wording and arrows with those IDs.
//! Compile each printed room effect through the ordinary Oracle owner.
use crate::source_dungeon::NormalizedDungeon;
use crate::{
    AbilitySpec, CardCoverage, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
};
use vizier_content_magic::dungeon::{DungeonDefinition, DungeonRoom};
use vizier_content_magic::{AbilityDefId, CardDefId, CatalogAssembler, CatalogError};
use vizier_rules::Ruleset;

pub(crate) const BUNDLED_SOURCES: &str = include_str!("../../../fixtures/cards/dungeons.jsonl");

pub(crate) fn compile_bundled_source(
    line: &str,
    rules: &Ruleset,
) -> Result<crate::CompiledCard, Box<CardCoverage>> {
    let source = serde_json::from_str(line).expect("bundled Venture source record");
    crate::CardCompilerInput::Oracle(source).compile(rules)
}

pub(crate) fn valid_room_effect(ast: &crate::AbilityAst) -> bool {
    let spec = AbilitySpec::from_ast(ast);
    spec.kind == crate::AbilityKind::Spell
        && spec.additional_costs.is_empty()
        && spec.resolution_payment.is_none()
}

pub(crate) fn room_trigger(
    room: vizier_content_magic::dungeon::DungeonRoomId,
) -> crate::TriggerSpec {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.event = TriggerEventKind::DungeonRoomEntered(room);
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Source;
    trigger
}

pub(crate) fn link(
    catalog: &mut CatalogAssembler,
    card: CardDefId,
    dungeon: &NormalizedDungeon,
    abilities: &[AbilityDefId],
) -> Result<(), CatalogError> {
    if abilities.len() != dungeon.rooms.len() {
        return Err(CatalogError::InvalidReference);
    }
    let rooms = dungeon
        .rooms
        .iter()
        .zip(abilities)
        .map(|(room, ability)| DungeonRoom {
            label: room.label.clone(),
            id: room.id,
            ability: *ability,
            exits: room.exits.clone(),
        })
        .collect();
    let definition = DungeonDefinition::new(card, dungeon.entrance, dungeon.bottom, rooms)
        .map_err(|_| CatalogError::InvalidReference)?;
    catalog.insert_dungeon(definition)
}

pub(crate) fn bind_room_context(spec: &AbilitySpec, program: &mut vizier_rules::Program) {
    if spec.kind == crate::AbilityKind::Triggered
        && spec
            .trigger
            .as_ref()
            .is_some_and(|trigger| matches!(trigger.event, TriggerEventKind::DungeonRoomEntered(_)))
        && program.kind == vizier_rules::ProgramKind::Resolution
    {
        program.kind = vizier_rules::ProgramKind::TriggerResolution;
    }
}

#[cfg(test)]
pub(crate) mod source_tests {
    //! Canonical printed sources use the same generic room compiler.

    #[test]
    fn ordinary_venture_adds_printed_dungeons_alongside_undercity() {
        use crate::{CatalogRulesTextPolicy, compile_catalog, default_ruleset, extend_catalog};

        let base = default_ruleset().unwrap();
        let undercity = super::compile_bundled_source(
            include_str!("../../../fixtures/cards/undercity.jsonl").trim(),
            &base,
        )
        .unwrap();
        let undercity_id = undercity.card.oracle_id.clone();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000d019",
            "name": "Generic Venture Dependency",
            "layout": "normal",
            "type_line": "Sorcery",
            "oracle_text": "Venture into the dungeon."
        });
        let venture = super::compile_bundled_source(&source.to_string(), &base).unwrap();
        let fresh = compile_catalog(
            &base,
            vec![undercity.clone(), venture.clone()],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
        let parent = compile_catalog(
            &base,
            vec![undercity],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
        assert_eq!(parent.catalog.dungeons.len(), 1);
        let extended = extend_catalog(&parent.catalog, &parent.ruleset, vec![venture]).unwrap();
        let parent_undercity = *parent.catalog.dungeons.keys().next().unwrap();
        assert_eq!(
            extended.catalog.card(parent_undercity).unwrap().oracle_id,
            undercity_id
        );
        assert!(extended.catalog.dungeons.contains_key(&parent_undercity));
        for catalog in [&fresh.catalog, &extended.catalog] {
            let ids = catalog
                .dungeons
                .keys()
                .map(|id| catalog.card(*id).unwrap().oracle_id.as_str())
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(ids.len(), 4);
            for printed in super::BUNDLED_SOURCES.lines() {
                let source: crate::CardSource = serde_json::from_str(printed).unwrap();
                assert!(ids.contains(source.oracle_id.as_str()));
            }
        }
    }

    pub(crate) fn assert_canonical_dungeon_sources() {
        assert_ordinary_room_effects();
        assert_draw_reveal_cast_ir();
        let base = crate::default_ruleset().unwrap();
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d019", "name":"Generic Venture Dependency", "layout":"normal", "type_line":"Sorcery", "oracle_text":"Venture into the dungeon."}).to_string();
        let card = super::compile_bundled_source(&source, &base).unwrap();
        let linked = crate::compile_catalog(
            &base,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
        assert_eq!(linked.catalog.dungeons.len(), 3);
        for definition in linked.catalog.dungeons.values() {
            assert!(
                crate::RulesTextRenderer::new(&linked.catalog, crate::ReminderPolicy::None)
                    .render_card(definition.card())
                    .is_complete()
            );
        }
        let immediate_exile_programs = linked
            .catalog
            .dungeons
            .values()
            .flat_map(vizier_content_magic::dungeon::DungeonDefinition::rooms)
            .filter_map(|room| linked.catalog.ability(room.ability)?.programs.resolution)
            .filter_map(|program| linked.catalog.program(program))
            .filter(|program| {
                program.operations.iter().any(|op| {
                    matches!(
                        op,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::ExileTopForPlay,
                            ..
                        }
                    )
                })
            })
            .count();
        assert_eq!(immediate_exile_programs, 1);
        for source in super::BUNDLED_SOURCES.lines() {
            let printed =
                super::compile_bundled_source(source, &base).expect("all canonical rooms compile");
            printed.validate_sources().unwrap();
            assert!(printed.card.dungeon.is_some());
            assert_eq!(crate::compile_json_line(source, &base).unwrap(), printed);
        }
    }

    fn assert_draw_reveal_cast_ir() {
        use vizier_rules::{ActionKind, Capability};
        let base = crate::default_ruleset().unwrap();
        assert!(
            base.capabilities()
                .contains(&Capability::CoreAction(ActionKind::RevealedDraw))
        );
        for (count, oracle) in [
            (
                1,
                "Draw a card and reveal it. You may cast it without paying its mana cost.",
            ),
            (
                2,
                "Draw two cards and reveal them. You may cast one of them without paying its mana cost.",
            ),
            (
                3,
                "Draw three cards and reveal them. You may cast one of them without paying its mana cost.",
            ),
        ] {
            let source = serde_json::from_value(serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000d011",
                "name": "Generic Revealed Draw", "layout": "normal", "type_line": "Sorcery",
            }))
            .unwrap();
            let (ast, _, _) = super::compiler_draw_reveal_cast::spell(count);
            let card = crate::compile_structured_card(
                source,
                &[crate::StructuredAbility {
                    face_index: 0,
                    ordinal: 0,
                    ast,
                }],
                &base,
            )
            .unwrap();
            let linked = crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{oracle}: {:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
        }
    }

    fn assert_ordinary_room_effects() {
        let ruleset = crate::default_ruleset().unwrap();
        for oracle in [
            "Target creature can't attack until your next turn.",
            "Target creature gets -4/-0 until your next turn.",
            "Put a +1/+1 counter on target creature.",
            "Each opponent loses 1 life and you gain 1 life.",
            "Each player loses 1 life.",
            "Each player loses 2 life unless they discard a card.",
            "Each player loses 2 life unless they sacrifice a creature, artifact, or land of their choice.",
            "Discard a card and sacrifice a creature, an artifact, and a land.",
            "Create Generic Horror, a legendary 4/4 black God Horror creature token with deathtouch.",
        ] {
            let source = serde_json::json!({ "oracle_id": "00000000-0000-4000-8000-00000000d010", "name": "Generic Room Effect", "layout": "normal", "type_line": "Sorcery", "oracle_text": oracle });
            let card = super::compile_bundled_source(&source.to_string(), &ruleset)
                .unwrap_or_else(|error| panic!("{oracle}: {error:?}"));
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{oracle}: {:?}", rendered.errors);
            assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
        }
    }
}

pub(crate) mod compiler_draw_reveal_cast {
    //! Draw/reveal/optional-cast is one bounded typed instruction.
    use crate::{AbilityAst, AbilitySpec, EffectSpec};
    use vizier_rules::{
        ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType,
    };
    pub(crate) fn spell(count: u16) -> (AbilityAst, &'static str, &'static str) {
        (
            crate::ability_spec::spell_effects(
                Vec::new(),
                vec![EffectSpec::LibraryTop(
                    crate::LibraryTopAction::RevealedDraw {
                        count,
                        disposition: vizier_rules::RevealedDrawDisposition::MayCastWithoutManaCost,
                    },
                )],
                None,
            ),
            "spell.draw_reveal_then_may_cast",
            "draw.reveal_then_may_cast",
        )
    }
    pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
        let [
            EffectSpec::LibraryTop(crate::LibraryTopAction::RevealedDraw {
                count,
                disposition: choice,
            }),
        ] = spec.effects.as_slice()
        else {
            return None;
        };
        if !spec.targets.is_empty() || !(1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(count) {
            return None;
        }
        let player = Register::new(0, ValueType::Player);
        let amount = Register::new(1, ValueType::Int);
        let disposition = Register::new(2, ValueType::Int);
        Some(Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: [
                Capability::CoreAction(ActionKind::RevealedDraw),
                Capability::DrawProposal,
                Capability::RevealProposal,
                Capability::CandidateSelection,
                Capability::PlayerDecision,
            ]
            .into_iter()
            .collect(),
            operations: vec![
                Operation::ConstInt {
                    out: amount,
                    value: i64::from(*count),
                },
                Operation::ConstInt {
                    out: disposition,
                    value: choice.operand(),
                },
                Operation::ApplyAction {
                    kind: ActionKind::RevealedDraw,
                    inputs: vec![player, amount, disposition],
                    continuation_slot: Some(0),
                    item_bound: *count,
                },
                Operation::Return,
            ],
        })
    }
}

pub(crate) mod compiler_target_rule {
    //! Temporary attack restrictions lower to the existing captured-rule action.
    pub(crate) fn target_attack_restriction(
        target: crate::TargetSpecPredicate,
        duration: crate::EffectDuration,
    ) -> (crate::AbilityAst, &'static str, &'static str) {
        (
            crate::ability_spec::spell_effects(
                vec![crate::ability_spec::one(target)],
                vec![crate::EffectSpec::CreateRuleEffect {
                    rule: vizier_rules::CapturedRuleKind::CantAttack,
                    recipient: crate::EffectRecipient::Target,
                    duration,
                }],
                None,
            ),
            "spell.target_cant_attack",
            "combat.target_cant_attack",
        )
    }
}

pub(crate) mod exile_play {
    //! Grant play permission on a bounded number of top-library cards.
    use vizier_rules::{
        ActionKind, Capability, DurationKind, Operation, Program, ProgramKind, Register, ValueType,
    };

    pub(crate) fn lower(count: u16, duration: Option<DurationKind>) -> Program {
        let kind = ActionKind::ExileTopForPlay;
        let player = Register::new(0, ValueType::Player);
        let amount = Register::new(1, ValueType::Int);
        let mut inputs = vec![player, amount];
        let mut operations = vec![Operation::ConstInt {
            out: amount,
            value: i64::from(count),
        }];
        let continuation_slot = if let Some(value) = duration {
            let out = Register::new(2, ValueType::Duration);
            operations.push(Operation::ConstDuration { out, value });
            inputs.push(out);
            None
        } else {
            Some(0)
        };
        operations.extend([
            Operation::ApplyAction {
                kind,
                inputs,
                continuation_slot,
                item_bound: count,
            },
            Operation::Return,
        ]);
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: kind
                .contract()
                .required_capabilities
                .iter()
                .copied()
                .chain([Capability::CoreAction(kind)])
                .collect(),
            operations,
        }
    }
}

/// Venture requires a catalog of printed dungeons, even when no deck lists one.
/// An explicitly supplied ordinary dungeon defines the caller's available pool.
pub(crate) fn with_dependencies(
    cards: Vec<crate::CompiledCard>,
    ruleset: &Ruleset,
    parent: Option<&vizier_content_magic::DefinitionCatalog>,
) -> Result<Vec<crate::CompiledCard>, crate::CatalogCompilationError> {
    let supplied_dungeons = cards
        .iter()
        .any(|card| card.card.dungeon.is_some() && !crate::compiler_initiative::is_undercity(card))
        || parent.is_some_and(has_ordinary_dungeon);
    let cards = crate::compiler_initiative::with_dependencies(cards, ruleset, parent)?;
    let mut cards = crate::compiler_emblem::with_dependencies(cards, ruleset)?;
    let venture =
        vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::VentureIntoDungeon);
    if supplied_dungeons
        || !cards.iter().any(|card| {
            card.all_abilities()
                .any(|ability| ability.program.required_capabilities.contains(&venture))
        })
    {
        return Ok(cards);
    }
    let mut dependency_rules = ruleset.to_builder();
    dependency_rules.provide_capability(vizier_rules::Capability::CoreAction(
        vizier_rules::ActionKind::RevealedDraw,
    ));
    let dependency_rules = dependency_rules
        .freeze()
        .map_err(crate::CatalogCompilationError::Ruleset)?;
    for source in BUNDLED_SOURCES
        .lines()
        .filter(|line| !line.trim().is_empty())
    {
        cards.push(
            compile_bundled_source(source, &dependency_rules)
                .map_err(crate::CatalogCompilationError::Compilation)?,
        );
    }
    Ok(cards)
}

fn has_ordinary_dungeon(catalog: &vizier_content_magic::DefinitionCatalog) -> bool {
    let undercity = catalog.registries.subtypes.id_for("Undercity");
    catalog.dungeons.keys().any(|id| {
        catalog
            .card(*id)
            .and_then(|card| catalog.face(card.default_face))
            .is_some_and(|face| {
                undercity.is_none_or(|subtype| !face.type_line.subtypes.contains(&subtype))
            })
    })
}

pub(crate) mod venture {
    //! Venture is one shared typed action, independent of the ability that causes it.

    use std::collections::BTreeSet;

    use crate::{
        AbilityAst, AbilityKind, AbilitySpec, EffectSpec, SourceTapCondition,
        TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
    };
    use vizier_rules::{
        ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType,
    };

    pub(crate) fn event_ast(event: TriggerEventKind, subject: TriggerSubject) -> AbilityAst {
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event,
                subject,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::VentureIntoDungeon],
        )
    }

    pub(crate) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
        if !matches!(spec.effects.as_slice(), [EffectSpec::VentureIntoDungeon]) {
            return None;
        }
        let kind = match spec.kind {
            AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Static => return None,
        };
        let player = Register::new(0, ValueType::Player);
        let action = ActionKind::VentureIntoDungeon;
        let mut capabilities: BTreeSet<_> = action
            .contract()
            .required_capabilities
            .iter()
            .copied()
            .collect();
        capabilities.insert(Capability::CoreAction(action));
        Some(Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind,
            parameters: vec![player],
            captures: Vec::new(),
            required_capabilities: capabilities,
            operations: vec![
                Operation::ApplyAction {
                    kind: action,
                    inputs: vec![player],
                    continuation_slot: Some(0),
                    item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Return,
            ],
        })
    }

    pub(crate) fn hash_effect(
        hash: &mut vizier_core::CanonicalHasher,
        effect: &EffectSpec,
    ) -> bool {
        if !matches!(effect, EffectSpec::VentureIntoDungeon) {
            return false;
        }
        crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_VENTURE_INTO_DUNGEON,
        );
        true
    }

    #[cfg(test)]
    pub(crate) mod tests {
        use super::*;
        use crate::AbilityZone;

        fn venture_requires_an_explicit_runtime_capability() {
            let oracle = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d002",
            "name":"Generic Venture Source", "layout":"normal", "type_line":"Creature — Bear",
            "power":"2", "toughness":"2", "oracle_text":"When this creature enters, venture into the dungeon.",
            "keywords":["Venture into the dungeon"]}).to_string();
            let mut builder = vizier_rules::RulesetBuilder::default();
            for capability in crate::default_ruleset().unwrap().capabilities() {
                if *capability != Capability::CoreAction(ActionKind::VentureIntoDungeon) {
                    builder.provide_capability(*capability);
                }
            }
            let ruleset = builder.clone().freeze().unwrap();
            assert!(crate::compile_json_line(&oracle, &ruleset).is_err());
            builder.provide_capability(Capability::CoreAction(ActionKind::VentureIntoDungeon));
            assert!(crate::compile_json_line(&oracle, &builder.freeze().unwrap()).is_ok());
        }

        fn venture_rules_text_roundtrips_spell_activation_and_all_exemplar_triggers() {
            let mut builder = crate::default_ruleset().unwrap().to_builder();
            builder.provide_capability(Capability::CoreAction(ActionKind::VentureIntoDungeon));
            let ruleset = builder.freeze().unwrap();
            for (type_line, oracle, expected_event) in [
                ("Sorcery", "Venture into the dungeon.", None),
                ("Artifact", "{2}: Venture into the dungeon.", None),
                (
                    "Creature — Bear",
                    "When this creature enters, venture into the dungeon.",
                    Some(TriggerEventKind::ZoneChange),
                ),
                (
                    "Creature — Bear",
                    "When this creature dies, venture into the dungeon.",
                    Some(TriggerEventKind::ZoneChange),
                ),
                (
                    "Creature — Bear",
                    "Whenever this creature attacks, venture into the dungeon.",
                    Some(TriggerEventKind::AttackersDeclared),
                ),
                (
                    "Creature — Bear",
                    "Whenever this creature is dealt damage, venture into the dungeon.",
                    Some(TriggerEventKind::Damage),
                ),
                (
                    "Creature — Bear",
                    "Whenever Generic Venture Source, Test Figure is dealt damage, venture into the dungeon.",
                    Some(TriggerEventKind::Damage),
                ),
                (
                    "Creature — Bear",
                    "Whenever Generic Venture Source is dealt damage, venture into the dungeon.",
                    Some(TriggerEventKind::Damage),
                ),
            ] {
                let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d003",
                "name":"Generic Venture Source, Test Figure", "layout":"normal", "type_line":type_line,
                "power":"2", "toughness":"2", "oracle_text":oracle,
                "keywords":["Venture into the dungeon"]})
            .to_string();
                let card = crate::compile_json_line(&source, &ruleset)
                    .unwrap_or_else(|error| panic!("{oracle}: {error:?}"));
                let ability = &card.abilities[0];
                assert_eq!(ability.spec.effects, [EffectSpec::VentureIntoDungeon]);
                assert!(ability.program.operations.iter().any(|operation| matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::VentureIntoDungeon,
                        continuation_slot: Some(0),
                        ..
                    }
                )));
                if let Some(event) = expected_event {
                    let trigger = ability.spec.trigger.as_ref().expect("Venture trigger");
                    assert_eq!(trigger.event, event);
                    assert_eq!(
                        trigger.subject,
                        if event == TriggerEventKind::Damage {
                            TriggerSubject::DamageRecipientSource
                        } else {
                            TriggerSubject::Source
                        }
                    );
                    if event == TriggerEventKind::ZoneChange {
                        let (from, to) = if oracle.contains(" dies,") {
                            (Some(AbilityZone::Battlefield), AbilityZone::Graveyard)
                        } else {
                            (None, AbilityZone::Battlefield)
                        };
                        assert_eq!((trigger.from_zone, trigger.to_zone), (from, Some(to)));
                    }
                    assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
                } else {
                    assert_eq!(ability.program.kind, ProgramKind::Resolution);
                }
                let linked =
                    crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
                let catalog = crate::build_catalog(vec![card], &linked).unwrap();
                let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                    .render_card(catalog.cards[0].id);
                assert!(rendered.is_complete(), "{oracle}: {:?}", rendered.errors);
                assert_eq!(rendered.plain_text(&catalog).unwrap(), oracle);
            }
        }

        pub(crate) fn assert_dungeon_contract() {
            venture_requires_an_explicit_runtime_capability();
            venture_rules_text_roundtrips_spell_activation_and_all_exemplar_triggers();
        }
    }
}

pub mod source_geometry {
    //! Dungeon diagram input supplements Oracle effects; it never supplies effects.
    //!
    //! `dungeon_geometry` is a typed source sidecar. Each room refers to one Oracle
    //! line by zero-based index and supplies only the printed identifier and arrows.
    //! Room names before the em dash are flavor text and are discarded.

    use std::collections::BTreeSet;

    use serde::{Deserialize, Serialize};
    use serde_json::Value;
    use vizier_content_magic::{
        AbilityDefId, CardDefId,
        dungeon::{DungeonDefinition, DungeonRoom, DungeonRoomId},
    };

    use crate::source::NormalizedFace;

    #[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    pub struct DungeonGeometrySource {
        pub entrance: u16,
        pub bottom: u16,
        pub rooms: Vec<DungeonRoomSource>,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    pub struct DungeonRoomSource {
        pub id: u16,
        pub oracle_line: u16,
        pub exits: Vec<u16>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct NormalizedDungeon {
        pub entrance: DungeonRoomId,
        pub bottom: DungeonRoomId,
        pub rooms: Vec<NormalizedDungeonRoom>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct NormalizedDungeonRoom {
        pub label: String,
        pub oracle_line: u16,
        pub id: DungeonRoomId,
        /// Parsed by the ordinary effect compiler, never used as runtime dispatch.
        pub oracle_effect: String,
        pub exits: Vec<DungeonRoomId>,
    }

    pub(crate) fn hash_geometry(
        hash: &mut vizier_core::CanonicalHasher,
        dungeon: &NormalizedDungeon,
    ) {
        hash.bytes(b"dungeon-geometry-v1");
        hash.u32(u32::from(dungeon.entrance.0));
        hash.u32(u32::from(dungeon.bottom.0));
        hash.u64(dungeon.rooms.len() as u64);
        let mut rooms: Vec<_> = dungeon.rooms.iter().collect();
        rooms.sort_by_key(|room| room.oracle_line);
        for room in rooms {
            hash.u32(u32::from(room.id.0));
            hash.bytes(room.oracle_effect.as_bytes());
            hash.u64(room.exits.len() as u64);
            for to in &room.exits {
                hash.u32(u32::from(to.0));
            }
        }
    }

    pub(crate) fn normalize(
        geometry: Option<Value>,
        faces: &[NormalizedFace],
    ) -> Result<Option<NormalizedDungeon>, String> {
        let is_dungeon = faces.iter().any(|face| {
            face.type_line
                .card_types
                .iter()
                .any(|name| name == "Dungeon")
        });
        let Some(geometry) = geometry else {
            return if is_dungeon {
                Err("Dungeon requires printed room geometry; Oracle text omits its arrows".into())
            } else {
                Ok(None)
            };
        };
        let [face] = faces else {
            return Err("Dungeon geometry requires exactly one face".into());
        };
        if !is_dungeon || face.type_line.card_types != ["Dungeon"] {
            return Err(
                "Dungeon geometry requires the nonpermanent Dungeon card type alone".into(),
            );
        }
        let geometry: DungeonGeometrySource = serde_json::from_value(geometry)
            .map_err(|error| format!("Invalid dungeon geometry: {error}"))?;
        let restriction = "You can't enter this dungeon unless you \"venture into Undercity.\"";
        let oracle = if face.type_line.subtypes.iter().any(|s| s == "Undercity") {
            face.oracle_text
                .split_once('\n')
                .filter(|(line, _)| *line == restriction)
                .map(|(_, rooms)| rooms)
                .ok_or_else(|| "Undercity requires its entrance restriction".to_owned())?
        } else {
            &face.oracle_text
        };
        let mut geometry = geometry;
        if face.type_line.subtypes.iter().any(|s| s == "Undercity") {
            for room in &mut geometry.rooms {
                room.oracle_line = room
                    .oracle_line
                    .checked_sub(1)
                    .ok_or_else(|| "Restriction is not a room".to_owned())?;
            }
        }
        normalize_rooms(&geometry, oracle).map(Some)
    }

    fn normalize_rooms(
        geometry: &DungeonGeometrySource,
        oracle: &str,
    ) -> Result<NormalizedDungeon, String> {
        let lines: Vec<_> = oracle.lines().collect();
        let mut consumed = BTreeSet::new();
        let mut rooms = Vec::with_capacity(geometry.rooms.len());
        for room in &geometry.rooms {
            if !consumed.insert(room.oracle_line) {
                return Err(format!(
                    "Oracle room line {} is referenced twice",
                    room.oracle_line
                ));
            }
            let line = lines
                .get(usize::from(room.oracle_line))
                .ok_or_else(|| format!("Missing Oracle room line {}", room.oracle_line))?;
            let (name, effect) = line.split_once(" — ").ok_or_else(|| {
                format!("Oracle room line {} lacks a room label", room.oracle_line)
            })?;
            if name.trim().is_empty() || effect.trim().is_empty() {
                return Err(format!(
                    "Oracle room line {} has an empty label or effect",
                    room.oracle_line
                ));
            }
            rooms.push(NormalizedDungeonRoom {
                label: name.to_owned(),
                oracle_line: room.oracle_line,
                id: DungeonRoomId(room.id),
                oracle_effect: effect.trim().to_owned(),
                exits: room.exits.iter().copied().map(DungeonRoomId).collect(),
            });
        }
        if consumed.len() != lines.len() {
            return Err("Dungeon geometry must account for every Oracle line".into());
        }
        rooms.sort_by_key(|room| room.oracle_line);
        // Reuse the runtime owner's validation; no compiler-specific graph rules.
        DungeonDefinition::new(
            CardDefId::from_index(0),
            DungeonRoomId(geometry.entrance),
            DungeonRoomId(geometry.bottom),
            rooms
                .iter()
                .map(|room| DungeonRoom {
                    label: room.label.clone(),
                    id: room.id,
                    ability: AbilityDefId::from_index(u32::from(room.id.0)),
                    exits: room.exits.clone(),
                })
                .collect(),
        )
        .map_err(|error| format!("Invalid dungeon arrows: {error:?}"))?;
        Ok(NormalizedDungeon {
            entrance: DungeonRoomId(geometry.entrance),
            bottom: DungeonRoomId(geometry.bottom),
            rooms,
        })
    }

    #[cfg(test)]
    pub(crate) mod tests {
        use super::*;
        use crate::{CardSource, NormalizeErrorKind};

        fn source(oracle: &str, geometry: Option<Value>) -> CardSource {
            let mut json = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000d001", "name": "Generic Dungeon",
                "layout": "normal", "type_line": "Dungeon", "oracle_text": oracle,
            });
            if let Some(geometry) = geometry {
                json["dungeon_geometry"] = geometry;
            }
            serde_json::from_value(json).unwrap()
        }

        fn geometry() -> Value {
            serde_json::json!({"entrance": 8, "bottom": 1, "rooms": [
                {"id": 8, "oracle_line": 0, "exits": [1]},
                {"id": 1, "oracle_line": 1, "exits": []}
            ]})
        }

        fn arrows_are_typed_input_and_room_effects_come_only_from_oracle() {
            for name in ["Hall", "Entirely Different Flavor Text"] {
                let oracle = format!("{name} — Scry 1.\nBottom — Draw a card.");
                let normalized = crate::normalize(source(&oracle, Some(geometry()))).unwrap();
                assert!(normalized.unconsumed_source_keys.is_empty());
                let dungeon = normalized.dungeon.unwrap();
                assert_eq!(dungeon.entrance, DungeonRoomId(8));
                assert_eq!(dungeon.bottom, DungeonRoomId(1));
                assert_eq!(
                    dungeon
                        .rooms
                        .iter()
                        .find(|room| room.id == DungeonRoomId(8))
                        .unwrap()
                        .oracle_effect,
                    "Scry 1."
                );
                assert_eq!(
                    dungeon
                        .rooms
                        .iter()
                        .find(|room| room.id == DungeonRoomId(1))
                        .unwrap()
                        .oracle_effect,
                    "Draw a card."
                );
                assert_eq!(
                    dungeon
                        .rooms
                        .iter()
                        .find(|room| room.id == DungeonRoomId(8))
                        .unwrap()
                        .exits,
                    [DungeonRoomId(1)]
                );
            }
        }

        fn source_cannot_inject_a_room_effect_or_discard_an_oracle_clause() {
            let oracle = "Hall — Scry 1.\nBottom — Draw a card.";
            let mut injected = geometry();
            injected["rooms"][0]["effect"] = Value::String("You win the game.".into());
            let mut omitted = geometry();
            omitted["rooms"] = serde_json::json!([{"id": 8, "oracle_line": 0, "exits": []}]);
            omitted["bottom"] = serde_json::json!(8);
            let mut duplicate = geometry();
            duplicate["rooms"][1]["oracle_line"] = serde_json::json!(0);
            let mut nonexistent = geometry();
            nonexistent["rooms"][1]["oracle_line"] = serde_json::json!(20);
            for input in [injected, omitted, duplicate, nonexistent] {
                let error = crate::normalize(source(oracle, Some(input))).unwrap_err();
                assert_eq!(error.kind, NormalizeErrorKind::InvalidDungeonGeometry);
            }
        }

        fn dungeon_sources_require_geometry_and_other_card_types_cannot_use_it() {
            let oracle = "Hall — Scry 1.\nBottom — Draw a card.";
            let error = crate::normalize(source(oracle, None)).unwrap_err();
            assert_eq!(error.kind, NormalizeErrorKind::InvalidDungeonGeometry);
            let mut creature = source(oracle, Some(geometry()));
            creature.type_line = Some("Creature — Bear".into());
            let error = crate::normalize(creature).unwrap_err();
            assert_eq!(error.kind, NormalizeErrorKind::InvalidDungeonGeometry);
            let mut ordinary = source("", None);
            ordinary.type_line = Some("Artifact".into());
            assert!(crate::normalize(ordinary).unwrap().dungeon.is_none());
        }

        fn cyclic_arrows_and_blank_effects_are_rejected_by_normalization() {
            let mut cyclic = geometry();
            cyclic["rooms"][0]["exits"] = serde_json::json!([8, 1]);
            for (oracle, input) in [
                ("Hall — Scry 1.\nBottom — Draw a card.", cyclic),
                ("Hall — \nBottom — Draw a card.", geometry()),
                ("Scry 1.\nBottom — Draw a card.", geometry()),
                (
                    "Hall — Scry 1.\nBottom — Draw a card.\nYou can't venture into this dungeon.",
                    geometry(),
                ),
            ] {
                assert_eq!(
                    crate::normalize(source(oracle, Some(input)))
                        .unwrap_err()
                        .kind,
                    NormalizeErrorKind::InvalidDungeonGeometry
                );
            }
        }

        fn geometry_evidence_commits_arrows_and_the_effect_in_each_room() {
            let dungeon = crate::normalize(source(
                "Hall — Scry 1.\nBottom — Draw a card.",
                Some(geometry()),
            ))
            .unwrap()
            .dungeon
            .unwrap();
            let fingerprint = |value: &NormalizedDungeon| {
                let mut hash = vizier_core::CanonicalHasher::new(b"dungeon-geometry-test");
                hash_geometry(&mut hash, value);
                hash.finish()
            };
            let original = fingerprint(&dungeon);
            let mut reordered = dungeon.clone();
            reordered.rooms.reverse();
            assert_eq!(fingerprint(&reordered), original);
            let mut changed = dungeon.clone();
            changed.rooms[0].exits.clear();
            assert_ne!(fingerprint(&changed), original);
            let mut changed = dungeon.clone();
            changed.rooms[0].oracle_effect = "Draw a card.".into();
            changed.rooms[1].oracle_effect = "Scry 1.".into();
            assert_ne!(fingerprint(&changed), original);
        }

        pub(crate) fn assert_dungeon_contract() {
            room_effects_compile_link_and_render_without_source_text();
            arrows_are_typed_input_and_room_effects_come_only_from_oracle();
            source_cannot_inject_a_room_effect_or_discard_an_oracle_clause();
            dungeon_sources_require_geometry_and_other_card_types_cannot_use_it();
            cyclic_arrows_and_blank_effects_are_rejected_by_normalization();
            geometry_evidence_commits_arrows_and_the_effect_in_each_room();
        }

        fn room_effects_compile_link_and_render_without_source_text() {
            let oracle = "Hall — Scry 1.\nBottom — Draw a card.";
            let ruleset = crate::default_ruleset().unwrap();
            let card = crate::CardCompilerInput::Oracle(source(oracle, Some(geometry())))
                .compile(&ruleset)
                .unwrap();
            assert_eq!(card.abilities.len(), 2);
            for (ability, room) in card.abilities.iter().zip([8, 1]) {
                assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Command]);
                assert_eq!(
                    ability.spec.trigger.as_ref().unwrap().event,
                    crate::TriggerEventKind::DungeonRoomEntered(DungeonRoomId(room))
                );
                assert_eq!(
                    ability.program.kind,
                    vizier_rules::ProgramKind::TriggerResolution
                );
            }
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let dungeon = catalog.dungeons.values().next().unwrap();
            assert_eq!(
                dungeon.room(DungeonRoomId(8)).unwrap().exits,
                [DungeonRoomId(1)]
            );
            let report = vizier_content_magic::RulesTextRenderer::new(
                &catalog,
                vizier_content_magic::ReminderPolicy::None,
            )
            .render_card(dungeon.card());
            assert!(report.is_complete(), "{report:?}");
            assert_eq!(report.plain_text(&catalog).unwrap(), oracle);
            let mut reordered = geometry();
            reordered["rooms"].as_array_mut().unwrap().reverse();
            let other = crate::CardCompilerInput::Oracle(source(oracle, Some(reordered)))
                .compile(&ruleset)
                .unwrap();
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&other)).unwrap();
            let other = crate::build_catalog(vec![other], &linked).unwrap();
            assert_eq!(catalog.canonical_hash(), other.canonical_hash());
        }
    }
}
