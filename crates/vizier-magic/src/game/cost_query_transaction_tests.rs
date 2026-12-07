//! Production command/preview coverage for sparse cost domains.
use super::{engine, engine_with_condition, engine_with_trigger, unknown_hand};
use crate::game::command::InitialMutation;
use crate::state::{
    CauseRef, DiscardCause, MagicEventKind, ObjectReference, RulesSource, ZoneKind,
};
use crate::{
    CommandOrigin, EngineFault, MagicCommand, MagicCommandMeta, MagicOutcome, RegionObjectKnowledge,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::{
    DefinitionCatalog, ProgramId, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};
use vizier_core::{ActorId, CheckedI64, ClientCommandId, PlayerId};
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, ProgramKind, QueryKind, Register, Ruleset,
    ValueType,
};

pub(super) fn add_hand_trigger(catalog: &mut DefinitionCatalog, rules: &Ruleset, threshold: i64) {
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let opponent = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    let minimum = Register::new(4, ValueType::Int);
    let holds = Register::new(5, ValueType::Bool);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: opponent,
                kind: QueryKind::OpponentOfPlayer,
                inputs: vec![player],
            },
            Operation::Query {
                out: count,
                kind: QueryKind::PlayerHandSize,
                inputs: vec![opponent],
            },
            Operation::ConstInt {
                out: minimum,
                value: threshold,
            },
            Operation::CompareInt {
                out: holds,
                left: count,
                right: minimum,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition: holds,
                then_operations: vec![Operation::Return],
                else_operations: vec![Operation::Fail { code: 1 }],
            },
        ],
    };
    rules.verify(&program).expect("verified hand condition");
    let id = ProgramId::from_index(u32::try_from(catalog.programs.len()).unwrap());
    catalog.programs.push(program);
    let trigger = catalog
        .abilities
        .iter_mut()
        .find_map(|ability| ability.trigger.as_mut())
        .unwrap();
    trigger.event = TriggerEventKind::PermanentTapped;
    trigger.additional_events.clear();
    trigger.step = None;
    trigger.source_tap_condition = SourceTapCondition::Any;
    trigger.controller_scope = TriggerControllerScope::Any;
    trigger.subject = TriggerSubject::Any;
    trigger.object_filter = None;
    trigger.condition_program = Some(id);
    trigger.intervening_condition = None;
}

#[test]
fn committed_taps_and_intervening_conditions_share_the_partial_hand_count() {
    for (count, triggers) in [(40, 1), (41, 0)] {
        let mut engine = engine_with_condition(Some(40));
        unknown_hand(&mut engine, count);
        let activation = engine.available_mana_abilities(PlayerId(1))[0];
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(500),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, MagicCommand::ActivateManaAbility { activation });
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let view = engine.project(PlayerId(1));
        assert_eq!(view.stack.len(), triggers);
        assert_eq!(view.players[0].mana.green, i64::from(count));
    }
}

#[test]
fn trigger_placement_never_treats_a_sparse_library_as_no_legal_targets() {
    for sparse in [false, true] {
        let mut engine = engine_with_trigger(Some(40), true);
        let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
        let hand = engine.location(ZoneKind::Hand, Some(PlayerId(2)));
        let mut regions = BTreeMap::from([(
            hand,
            RegionObjectKnowledge::partial(40, Vec::new(), BTreeMap::new()).unwrap(),
        )]);
        if sparse {
            regions.insert(
                library,
                RegionObjectKnowledge::partial(
                    40,
                    engine
                        .objects_in(library)
                        .iter()
                        .copied()
                        .map(ObjectReference::Live)
                        .collect(),
                    BTreeMap::new(),
                )
                .unwrap(),
            );
        }
        engine.install_cost_query_regions(regions).unwrap();
        let before = engine.serialization_record();
        let activation = engine.available_mana_abilities(PlayerId(1))[0];
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(501),
                actor: ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            MagicCommand::ActivateManaAbility { activation },
        );
        if sparse {
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Faulted(EngineFault::ProgramEvaluation)
                ),
                "unavailable candidates cannot remove a trigger: {outcome:?}"
            );
            let mut after = engine.serialization_record();
            let stored = after
                .idempotency
                .remove(&(ActorId(1), ClientCommandId(501)))
                .unwrap();
            assert!(matches!(
                stored.outcome,
                MagicOutcome::Faulted(EngineFault::ProgramEvaluation)
            ));
            assert_eq!(after, before, "only the idempotent fault receipt changes");
        } else {
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            assert_eq!(engine.project(PlayerId(1)).stack.len(), 1);
        }
    }
}

#[test]
fn native_draw_shuffle_and_random_discard_decline_incomplete_regions_without_mutation() {
    let mut engine = engine();
    let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
    let observed = engine
        .objects_in(library)
        .iter()
        .copied()
        .map(ObjectReference::Live)
        .collect();
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(2)));
    engine
        .install_cost_query_regions(BTreeMap::from([
            (
                library,
                RegionObjectKnowledge::partial(40, observed, BTreeMap::new()).unwrap(),
            ),
            (
                hand,
                RegionObjectKnowledge::partial(40, Vec::new(), BTreeMap::new()).unwrap(),
            ),
        ]))
        .unwrap();
    let before = engine.serialization_record();
    let operations = [
        InitialMutation::Draw(crate::state::DrawInstruction {
            player: PlayerId(1),
            count: 1,
            observation: None,
        }),
        InitialMutation::Library(crate::state::LibraryEdit::shuffle(PlayerId(1))),
        InitialMutation::RandomDiscard(crate::game::random_discard::RandomDiscardInstruction {
            player: PlayerId(2),
            count: 1,
            cause: DiscardCause::Effect,
            library_top: Vec::new(),
            selection: None,
        }),
    ];
    for operation in operations {
        let result = engine.preview_initial_mutations(
            &engine.state,
            RulesSource::Rule(crate::state::RuleTag(605)),
            CauseRef::Rule(crate::state::RuleTag(605)),
            vec![
                InitialMutation::Events(vec![MagicEventKind::LifeChanged {
                    game: engine.state.active_game_id(),
                    player: PlayerId(1),
                    before: CheckedI64::new(20),
                    after: CheckedI64::new(19),
                }]),
                operation,
            ],
        );
        assert!(matches!(result, Err(EngineFault::ProgramEvaluation)));
        assert_eq!(engine.serialization_record(), before);
    }
}
