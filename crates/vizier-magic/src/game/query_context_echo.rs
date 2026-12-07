use vizier_core::{ObjectId, PlayerId};

use super::RulesQuery;
use crate::state::{StepKind, Timestamp, derive_controller_since};

impl RulesQuery<'_> {
    pub(in crate::game) fn echo_due(&self, source: ObjectId, trigger_controller: PlayerId) -> bool {
        let Ok((Some(controller), Some(controlled_since))) = derive_controller_since(
            self.state,
            self.pack.catalog(),
            self.characteristic_rules,
            source,
        ) else {
            return false;
        };
        controller == trigger_controller
            && due_since(controlled_since, self.previous_upkeep_start(controller))
    }

    fn previous_upkeep_start(&self, controller: PlayerId) -> Option<Timestamp> {
        previous_upkeep_start(&self.active_flow().turn, controller)
    }
}

fn previous_upkeep_start(
    turn: &crate::state::TurnMachineState,
    controller: PlayerId,
) -> Option<Timestamp> {
    let starts = if turn.step == Some(StepKind::Upkeep) && turn.player.id() == controller {
        &turn.previous_player_upkeep_starts
    } else {
        &turn.player_upkeep_starts
    };
    starts.get(&controller).copied()
}

fn due_since(controlled_since: Timestamp, previous_upkeep: Option<Timestamp>) -> bool {
    previous_upkeep.is_none_or(|previous| controlled_since > previous)
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;

    pub(in crate::game) fn echo_is_due_only_after_the_previous_upkeep_boundary() {
        assert!(due_since(Timestamp(1), None));
        assert!(!due_since(Timestamp(7), Some(Timestamp(7))));
        assert!(!due_since(Timestamp(6), Some(Timestamp(7))));
        assert!(due_since(Timestamp(8), Some(Timestamp(7))));
    }

    #[test]
    fn upkeep_clocks_distinguish_current_previous_extra_and_skipped_steps() {
        use vizier_core::{DeterministicRng, MatchId};
        let id = MatchId([85; 16]);
        let state = crate::state::MagicState::new_two_player(
            id,
            [PlayerId(1), PlayerId(2)],
            DeterministicRng::new(id, [85; 32], 0).snapshot(),
        )
        .unwrap();
        let mut turn = state.active_flow_context().unwrap().flow().turn.clone();
        turn.player = crate::state::TurnPlayer::Active(PlayerId(1));
        turn.step = Some(StepKind::Upkeep);
        turn.record_upkeep_start(Timestamp(7));
        assert_eq!(previous_upkeep_start(&turn, PlayerId(1)), None);
        turn.step = Some(StepKind::Draw);
        assert_eq!(
            previous_upkeep_start(&turn, PlayerId(1)),
            Some(Timestamp(7))
        );
        let first_upkeep = turn.clone();
        // Another actual upkeep in the same turn advances the pair. A skipped
        // upkeep does not call the transition owner and changes no boundary.
        turn.step = Some(StepKind::Upkeep);
        turn.record_upkeep_start(Timestamp(9));
        assert_eq!(
            previous_upkeep_start(&turn, PlayerId(1)),
            Some(Timestamp(7))
        );
        assert!(due_since(
            Timestamp(8),
            previous_upkeep_start(&turn, PlayerId(1))
        ));
        assert!(!due_since(
            Timestamp(7),
            previous_upkeep_start(&turn, PlayerId(1))
        ));
        let second_upkeep = turn.clone();
        turn.player = crate::state::TurnPlayer::Active(PlayerId(2));
        turn.record_upkeep_start(Timestamp(12));
        assert_eq!(
            previous_upkeep_start(&turn, PlayerId(1)),
            Some(Timestamp(9))
        );
        assert_eq!(previous_upkeep_start(&turn, PlayerId(2)), None);
        assert_eq!(turn.previous_player_upkeep_starts.len(), 1);
        // Retained snapshots keep the history they had when they were taken.
        assert_eq!(
            previous_upkeep_start(&first_upkeep, PlayerId(1)),
            Some(Timestamp(7))
        );
        assert!(first_upkeep.previous_player_upkeep_starts.is_empty());
        assert!(!first_upkeep.player_upkeep_starts.contains_key(&PlayerId(2)));
        assert_eq!(
            previous_upkeep_start(&second_upkeep, PlayerId(1)),
            Some(Timestamp(7))
        );
        assert_eq!(
            second_upkeep.player_upkeep_starts[&PlayerId(1)],
            Timestamp(9)
        );
        assert!(
            !second_upkeep
                .player_upkeep_starts
                .contains_key(&PlayerId(2))
        );
        assert!(
            state
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .player_upkeep_starts
                .is_empty()
        );
    }

    #[test]
    fn echo_rechecks_original_controller_and_exact_source_with_concurrent_triggers() {
        use crate::game::test_support::{CARDS, move_to_zone, setup_battlefield};
        use crate::game::{MagicCommandMeta, MagicOutcome};
        use crate::state::{
            MagicEventKind, ObjectReference, ObjectRole, RuleTag, RulesSource, ZoneKind,
        };
        use vizier_core::{ActorId, ClientCommandId, MatchId};
        const ECHO: &str = "00000000-0000-4000-8000-00000000e301";
        let cards = format!(
            "{CARDS}\n{}",
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/echo-foundation.jsonl"
            ))
        );
        let a = PlayerId(1);
        let b = PlayerId(2);
        let (mut engine, _, mut driver, _, sources) =
            setup_battlefield(MatchId(*b"echo-control-001"), &cards, &[], &[ECHO, ECHO]);
        driver.enter_main(&mut engine);
        driver.finish_turn(&mut engine);
        if let Some(pending) = engine.pending_trigger_order_decision() {
            driver.commit(
                &mut engine,
                pending.player,
                pending.choose(pending.candidates.clone()).expect("order"),
            );
        }
        let stack = engine.stack_objects();
        assert_eq!(stack.len(), 2);
        let restored = crate::MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(restored.state, engine.state);
        for source in &sources {
            assert_eq!(
                restored.rules_query().echo_due(*source, b),
                engine.rules_query().echo_due(*source, b)
            );
        }
        let abilities = stack
            .iter()
            .map(|object| {
                let ObjectRole::StackAbility(ability) =
                    &engine.state.active_object(*object).expect("trigger").role
                else {
                    panic!("ability")
                };
                ability.clone()
            })
            .collect::<Vec<_>>();
        let first = abilities
            .iter()
            .find(|ability| ability.source == ObjectReference::Live(sources[0]))
            .expect("first");
        let other = abilities
            .iter()
            .find(|ability| ability.source == ObjectReference::Live(sources[1]))
            .expect("other");
        let trigger = engine
            .pack
            .catalog()
            .ability(first.definition)
            .expect("definition")
            .trigger
            .clone()
            .expect("trigger");
        assert!(crate::game::trigger_condition::resolution_holds(
            engine.rules_query(),
            first,
            &trigger
        ));
        let ObjectRole::Permanent(before) = engine
            .state
            .active_object(sources[0])
            .expect("source")
            .role
            .clone()
        else {
            panic!("permanent")
        };
        let mut after = before.clone();
        after.base_controller = a;
        after.controlled_since = engine.state.next_timestamp;
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(900),
            actor: ActorId(1),
            player: b,
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        };
        assert!(matches!(
            engine.commit(
                meta,
                RulesSource::Rule(RuleTag(997)),
                vec![MagicEventKind::PermanentChanged {
                    object: sources[0],
                    before,
                    after: after.clone(),
                    tapped_by: None,
                }]
            ),
            MagicOutcome::Committed(_)
        ));
        assert!(engine.rules_query().echo_due(sources[0], a));
        assert!(!engine.rules_query().echo_due(sources[0], b));
        assert!(!crate::game::trigger_condition::resolution_holds(
            engine.rules_query(),
            first,
            &trigger
        ));
        assert!(crate::game::trigger_condition::resolution_holds(
            engine.rules_query(),
            other,
            &trigger
        ));
        move_to_zone(
            &mut engine,
            sources[0],
            ZoneKind::Hand,
            Some(b),
            ObjectRole::ZoneCard,
            901,
        );
        let returned = ObjectId::from_parts(sources[0].slot, sources[0].generation + 1);
        after.base_controller = b;
        after.controlled_since = engine.state.next_timestamp;
        move_to_zone(
            &mut engine,
            returned,
            ZoneKind::Battlefield,
            None,
            ObjectRole::Permanent(after),
            902,
        );
        let reentered = ObjectId::from_parts(returned.slot, returned.generation + 1);
        assert!(engine.rules_query().echo_due(reentered, b));
        assert!(!engine.rules_query().echo_due(sources[0], b));
        assert!(!crate::game::trigger_condition::resolution_holds(
            engine.rules_query(),
            first,
            &trigger
        ));
        assert!(crate::game::trigger_condition::resolution_holds(
            engine.rules_query(),
            other,
            &trigger
        ));
    }
}
