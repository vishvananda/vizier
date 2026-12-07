use super::*;
use crate::state::{DamageState, PermanentState, RegionPlacement, ZoneChangeRequest};
use vizier_content_magic::{ActivationSourceDisposition, TargetChooser};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const C: PlayerId = PlayerId(3);
const AEOLIPILE: &str = "0897adea-2759-40e8-a05a-c722473e1cf3";
const SPLIT: &str = "00000000-0000-4000-8000-000000009901";
const SURVIVOR: &str = "00000000-0000-4000-8000-000000009902";
const WELL: &str = "00000000-0000-4000-8000-000000009903";
const ARTIFACT_COPY: &str = "00000000-0000-4000-8000-000000009904";
const CREATURE_COPY: &str = "00000000-0000-4000-8000-000000009905";
const RETURN: &str = "00000000-0000-4000-8000-000000009906";
const SOURCES: &str = r#"{"oracle_id":"0897adea-2759-40e8-a05a-c722473e1cf3","name":"Aeolipile","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}, Sacrifice this artifact: It deals 2 damage to any target."}
{"oracle_id":"00000000-0000-4000-8000-000000009901","name":"Generic Sacrificed Split Source","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"4","oracle_text":"{1}, {T}, Sacrifice this creature: It deals 1 damage to any target and 1 damage to any target of an opponent's choice."}
{"oracle_id":"00000000-0000-4000-8000-000000009902","name":"Generic Surviving Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"4","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009903","name":"Generic Mana Well","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}{C}{C}."}
{"oracle_id":"00000000-0000-4000-8000-000000009904","name":"Generic Artifact Copy","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"You may have this enchantment enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types."}
{"oracle_id":"00000000-0000-4000-8000-000000009905","name":"Generic Creature Copy","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"0","toughness":"0","oracle_text":"You may have this creature enter as a copy of any creature on the battlefield."}
{"oracle_id":"00000000-0000-4000-8000-000000009906","name":"Generic Return Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Return target creature to its owner's hand."}"#;

fn pack() -> CardPack {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        let bytes = crate::game::test_support::oracle_fixture_artifact(SOURCES);
        let loaded = vizier_content_magic::load_cardpack(&bytes).unwrap();
        assert_eq!(
            vizier_content_magic::encode_cardpack(&loaded).unwrap(),
            bytes
        );
        CardPack::from_artifact(&bytes).unwrap()
    })
    .clone()
}

struct Witness {
    engine: MagicEngine,
    command: u64,
}

impl Witness {
    fn new(players: usize) -> Self {
        let pack = pack();
        let mut topology = TopologyDescriptor::standard_two_player([A, B], 20_i64.into());
        topology.players = (1..=players)
            .map(|id| PlayerTopology {
                seat: SeatId(u32::try_from(id - 1).unwrap()),
                player: PlayerId(u32::try_from(id).unwrap()),
                starting_life: 20_i64.into(),
            })
            .collect();
        let mut deck = vec![pack.id_for_oracle(SURVIVOR).unwrap(); 4];
        deck.extend(pack.catalog().cards.iter().map(|card| card.id));
        let decks = topology
            .players
            .iter()
            .map(|p| (p.player, deck.clone()))
            .collect();
        let mut engine = MagicEngine::new_with_topology(
            MatchId(*b"source-damage!!!"),
            [93; 32],
            pack,
            &topology,
            decks,
            7,
        )
        .unwrap();
        engine.set_execution_mode(ExecutionMode::Production);
        Self { engine, command: 1 }
    }

    // Setup also uses the reducer and stays in the full replay history.
    fn permanent(&mut self, owner: PlayerId, oracle: &str) -> ObjectId {
        let card = object_in(&self.engine, Some(owner), ZoneKind::Hand, oracle);
        let timestamp = self.engine.state.next_timestamp;
        let batch = self
            .engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                card,
                self.engine.state.active_game_id(),
                self.engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                ObjectRole::Permanent(PermanentState {
                    base_controller: owner,
                    controlled_since: Timestamp(0),
                    tapped: false,
                    tap_state_epoch: timestamp,
                    phased_out: false,
                    damage: DamageState {
                        marked: 0_i64.into(),
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: timestamp,
                    last_declared_attacker_turn: None,
                }),
            )])
            .unwrap();
        let object = batch.transitions[0].successors[0].object.id;
        committed(&self.engine.commit(
            meta(&self.engine, A, self.command),
            RulesSource::Rule(RuleTag(997)),
            vec![MagicEventKind::ZoneChanged(batch)],
        ));
        self.command += 1;
        object
    }

    fn act(&mut self, player: PlayerId, command: MagicCommand) -> MagicOutcome {
        let id = self.command;
        self.command += 1;
        self.run(player, id, command)
    }

    /// Answers the decision in flight, and pays a payment it opens with the
    /// floating mana, as the tests float mana first.
    fn answer(&mut self, player: PlayerId, command: MagicCommand) -> MagicOutcome {
        let mut outcome = self.run(player, self.engine.pending_command_id().unwrap().0, command);
        while let MagicOutcome::SuspendedPayment(pending) = &outcome {
            let Some(step) = crate::game::test_support::floating_step(&self.engine, pending) else {
                break;
            };
            let paying = pending.player;
            outcome = self.run(paying, self.engine.pending_command_id().unwrap().0, step);
        }
        outcome
    }

    fn run(&mut self, player: PlayerId, id: u64, command: MagicCommand) -> MagicOutcome {
        let checkpoint = self.engine.state.clone();
        let start = self.engine.batches().len();
        let mut restored = MagicEngine::from_serialization_record(
            self.engine.pack.clone(),
            self.engine.serialization_record(),
        )
        .unwrap();
        restored.set_execution_mode(ExecutionMode::Production);
        assert_eq!(restored.state, self.engine.state);
        assert_eq!(
            restored.pending_target_decision(),
            self.engine.pending_target_decision()
        );
        assert_eq!(
            restored.pending_object_choice_decision(),
            self.engine.pending_object_choice_decision()
        );
        let mut checked = self.engine.clone();
        checked.set_execution_mode(ExecutionMode::Checked);
        let metadata = meta(&self.engine, player, id);
        let outcome = self.engine.submit(metadata, command.clone());
        assert_eq!(outcome, restored.submit(metadata, command.clone()));
        assert_eq!(outcome, checked.submit(metadata, command.clone()));
        for other in [&restored, &checked] {
            assert_eq!(self.engine.state, other.state);
            assert_eq!(self.engine.batches(), other.batches());
            assert_eq!(
                self.engine.state.canonical_hash(),
                other.state.canonical_hash()
            );
        }
        assert_eq!(
            MagicEngine::production_replay(checkpoint, &self.engine.batches()[start..]).unwrap(),
            self.engine.state
        );
        self.replay();
        let state = self.engine.state.clone();
        let batches = self.engine.batches().to_vec();
        assert_eq!(
            self.engine.submit(metadata, command),
            outcome,
            "exact retry"
        );
        assert_eq!(self.engine.state, state);
        assert_eq!(self.engine.batches(), batches);
        outcome
    }

    fn replay(&self) {
        let replayed = MagicEngine::production_replay(
            self.engine.initial_state().clone(),
            self.engine.batches(),
        )
        .unwrap();
        assert_eq!(
            replayed.canonical_hash(),
            self.engine.state.canonical_hash()
        );
        assert_eq!(replayed, self.engine.state);
    }

    fn resolve_top(&mut self) -> MagicOutcome {
        let count = self.engine.stack_objects().len();
        assert!(count > 0);
        for _ in 0..8 {
            let player = self.engine.priority_holder().unwrap();
            let outcome = self.act(player, MagicCommand::PassPriority);
            if !matches!(outcome, MagicOutcome::Committed(_))
                || self.engine.stack_objects().len() < count
            {
                return outcome;
            }
        }
        panic!("stack did not resolve");
    }

    fn mana(&mut self, well: ObjectId) {
        committed(&self.act(
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: well,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        ));
    }

    fn targets(&mut self, source: ObjectId, first: Target, second: Option<Target>) -> MagicOutcome {
        let outcome = self.act(A, activate(source));
        let MagicOutcome::Suspended(choice) = outcome else {
            panic!("first target: {outcome:?}");
        };
        assert_eq!(choice.player, A);
        assert_eq!(choice.groups[0].id, 1);
        let outcome = self.answer(A, choice.choose_single(first).unwrap());
        let Some(second) = second else {
            return outcome;
        };
        let MagicOutcome::Suspended(mut choice) = outcome else {
            panic!("opponent target");
        };
        if choice.groups[0].id == 0 {
            assert_eq!(choice.player, A);
            let MagicOutcome::Suspended(next) =
                self.answer(A, choice.choose_single(Target::Player(B)).unwrap())
            else {
                panic!("selected opponent");
            };
            choice = next;
        }
        assert_eq!(choice.player, B);
        assert_eq!(choice.groups[0].id, 2);
        assert_eq!(choice.groups[0].minimum, 1);
        assert_eq!(choice.groups[0].maximum, 1);
        assert!(!choice.groups[0].allow_repeated);
        // Distinctness applies within each target occurrence, not between them.
        assert!(choice.choose_single(first).is_some());
        let answer = choice.choose_single(second).unwrap();
        let before = self.engine.state.clone();
        assert!(matches!(
            self.answer(A, answer.clone()),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(
            self.engine.state, before,
            "wrong player cannot pay costs or choose"
        );
        self.answer(B, answer)
    }
}

fn activate(source: ObjectId) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: crate::AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    }
}

fn damage(engine: &MagicEngine, object: ObjectId) -> i64 {
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(object).unwrap().role else {
        panic!("permanent");
    };
    permanent.damage.marked.get()
}

fn pool(engine: &MagicEngine) -> i64 {
    engine
        .player(A)
        .unwrap()
        .mana
        .iter()
        .map(|unit| unit.amount.get())
        .sum()
}

fn assert_departed(w: &mut Witness, source: ObjectId, oracle: &str) {
    assert!(w.engine.state.objects().get(source).is_none());
    let graveyard = object_in(&w.engine, Some(A), ZoneKind::Graveyard, oracle);
    assert_ne!(
        source, graveyard,
        "sacrifice changes the object incarnation"
    );
    assert!(matches!(
        w.act(A, activate(source)),
        MagicOutcome::Rejected(_)
    ));
    assert!(matches!(
        w.act(A, activate(graveyard)),
        MagicOutcome::Rejected(_)
    ));
}

fn assert_tapped_before_sacrifice(engine: &MagicEngine, source: ObjectId) {
    let events = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .collect::<Vec<_>>();
    let tap = events.iter().position(|event| matches!(&event.kind, MagicEventKind::PermanentChanged { object, before, after, .. } if *object == source && !before.tapped && after.tapped)).expect("tap cost event");
    let sacrifice = events.iter().position(|event| matches!(&event.kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.iter().any(|transition| transition.old_object == source))).expect("sacrifice event");
    assert!(tap < sacrifice);
}

fn assert_damage_source(engine: &MagicEngine, source: ObjectId) {
    assert!(
        engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .any(|event| {
                let MagicEventKind::DamageDealt(damage) = &event.kind else {
                    return false;
                };
                damage.assignments.iter().any(|assignment| {
                    let ObjectReference::LastKnown(id) = assignment.source else {
                        return false;
                    };
                    engine
                        .state
                        .last_known
                        .get(id)
                        .is_some_and(|lki| lki.object.id == source)
                        && !assignment.recipients.is_empty()
                })
            }),
        "damage uses the sacrificed object's LKI"
    );
}

#[test]
fn aeolipile_costs_and_departed_source_replay() {
    for creature_target in [false, true] {
        let mut w = Witness::new(2);
        let source = w.permanent(A, AEOLIPILE);
        let survivor = w.permanent(B, SURVIVOR);
        let target = if creature_target {
            Target::Object(survivor)
        } else {
            Target::Player(B)
        };
        // No automatic mana source exists yet: the full activation must fail.
        let rejected = w.act(A, activate(source));
        assert!(
            matches!(
                rejected,
                MagicOutcome::Rejected(CommandRejection::CannotPay)
            ),
            "{rejected:?}"
        );
        assert!(w.engine.state.objects().get(source).is_some());
        assert_eq!(w.engine.player(B).unwrap().life.get(), 20);
        assert_eq!(damage(&w.engine, survivor), 0);
        let well = w.permanent(A, WELL);
        w.mana(well);
        assert_eq!(pool(&w.engine), 3);
        committed(&w.targets(source, target, None));
        assert_eq!(pool(&w.engine), 2);
        assert_tapped_before_sacrifice(&w.engine, source);
        assert_departed(&mut w, source, AEOLIPILE);
        committed(&w.resolve_top());
        assert_damage_source(&w.engine, source);
        assert_eq!(
            w.engine.player(B).unwrap().life.get(),
            if creature_target { 20 } else { 18 }
        );
        assert_eq!(
            damage(&w.engine, survivor),
            if creature_target { 2 } else { 0 }
        );
        assert!(w.engine.stack_objects().is_empty());
        w.replay();
    }
}

#[test]
fn source_sacrificing_opponent_targets_restore_and_replay() {
    crate::game::loyalty_activation::tests::loyalty_costs_pay_on_announcement_and_share_a_permanent_turn_limit();
    crate::game::loyalty_activation::tests::variable_loyalty_is_bounded_and_spending_the_last_counter_keeps_the_ability();
    crate::game::analysis::simulation_attack_defenders::tests::independent_defenders_include_mixed_attacks_and_respect_the_limit();

    super::super::planeswalker_damage_tests::planeswalker_damage_reduces_persistent_loyalty_and_zero_loyalty_moves_it_to_graveyard();
    for all_illegal in [false, true] {
        let mut w = Witness::new(3);
        let source = w.permanent(A, SPLIT);
        let target = w.permanent(B, SURVIVOR);
        let well = w.permanent(A, WELL);
        w.mana(well);
        committed(&w.targets(
            source,
            Target::Object(target),
            Some(Target::Player(if all_illegal { B } else { A })),
        ));
        assert_eq!(pool(&w.engine), 2);
        assert_tapped_before_sacrifice(&w.engine, source);
        assert_departed(&mut w, source, SPLIT);
        committed(&w.act(B, MagicCommand::Concede));
        assert!(w.engine.state.objects().get(target).is_none());
        assert!(
            w.engine.priority_holder().is_some(),
            "departure is nonterminal"
        );
        committed(&w.resolve_top());
        assert_eq!(
            w.engine.player(A).unwrap().life.get(),
            if all_illegal { 20 } else { 19 }
        );
        if !all_illegal {
            assert_damage_source(&w.engine, source);
        }
        assert_eq!(w.engine.player(C).unwrap().life.get(), 20);
        assert!(w.engine.stack_objects().is_empty());
        w.replay();
    }
    stale_target_generation();
}

fn stale_target_generation() {
    let mut w = Witness::new(2);
    let source = w.permanent(A, SPLIT);
    let target = w.permanent(A, SURVIVOR);
    let second_source = w.permanent(A, AEOLIPILE);
    let well = w.permanent(A, WELL);
    w.mana(well);
    committed(&w.targets(source, Target::Object(target), Some(Target::Player(B))));
    let spell = object_in(&w.engine, Some(A), ZoneKind::Hand, RETURN);
    let MagicOutcome::Suspended(choice) = w.act(A, MagicCommand::CastSpell { object: spell })
    else {
        panic!("return target");
    };
    committed(&w.answer(A, choice.choose_single(Target::Object(target)).unwrap()));
    committed(&w.resolve_top());
    let successor = object_in(&w.engine, Some(A), ZoneKind::Hand, SURVIVOR);
    assert_ne!(successor, target);
    assert!(w.engine.state.objects().get(target).is_none());
    committed(&w.resolve_top());
    assert_eq!(w.engine.player(B).unwrap().life.get(), 19);
    assert!(w.engine.stack_objects().is_empty());
    committed(&w.act(A, MagicCommand::CastSpell { object: successor }));
    committed(&w.resolve_top());
    let returned = object_in(&w.engine, None, ZoneKind::Battlefield, SURVIVOR);
    assert_ne!(returned, target);
    assert_eq!(damage(&w.engine, returned), 0);
    let MagicOutcome::Suspended(choice) = w.act(A, activate(second_source)) else {
        panic!("new target choice");
    };
    assert!(choice.choose_single(Target::Object(target)).is_none());
    committed(&w.answer(A, choice.choose_single(Target::Object(returned)).unwrap()));
    committed(&w.resolve_top());
    assert_eq!(damage(&w.engine, returned), 2);
    w.replay();
}

fn next_controller_turn(w: &mut Witness) {
    let turn = w.engine.active_flow().turn.ordinal;
    for _ in 0..100 {
        if w.engine.active_flow().turn.ordinal > turn
            && w.engine.active_player() == Some(A)
            && w.engine.priority_holder() == Some(A)
        {
            return;
        }
        let command = if w.engine.priority_holder().is_some() {
            MagicCommand::PassPriority
        } else {
            match w.engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: w.engine.next_player(w.engine.active_player().unwrap()),
                    bands: Vec::new(),
                },
                Some(StepKind::DeclareBlockers) => {
                    MagicCommand::DeclareBlockers { blocks: Vec::new() }
                }
                other => panic!("unexpected step {other:?}"),
            }
        };
        let player = w.engine.priority_holder().unwrap_or_else(|| {
            if w.engine.active_flow().turn.step == Some(StepKind::DeclareBlockers) {
                w.engine.next_player(w.engine.active_player().unwrap())
            } else {
                w.engine.active_player().unwrap()
            }
        });
        // Ordinary turn advancement is setup for readiness. Keep every batch
        // for full replay; compare restore/checked execution at the next action.
        let id = w.command;
        w.command += 1;
        let outcome = w.engine.submit(meta(&w.engine, player, id), command);
        if let MagicOutcome::SuspendedObjectGroup(choice) = outcome {
            let objects = choice.candidates[..usize::try_from(choice.minimum).unwrap()].to_vec();
            committed(&w.engine.submit(
                meta(&w.engine, choice.player, id),
                MagicCommand::ChooseObjectGroup {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    objects,
                },
            ));
        } else {
            committed(&outcome);
        }
    }
    panic!("next controller turn");
}

#[test]
fn source_sacrificing_copies_bind_their_own_source() {
    for (oracle, copy_oracle, split) in [
        (AEOLIPILE, ARTIFACT_COPY, false),
        (SPLIT, CREATURE_COPY, true),
    ] {
        let mut w = Witness::new(2);
        let original = w.permanent(A, oracle);
        let well = w.permanent(A, WELL);
        let expected = w
            .engine
            .effective_activated_ability_definition(original, 0)
            .unwrap()
            .clone();
        let spell = object_in(&w.engine, Some(A), ZoneKind::Hand, copy_oracle);
        committed(&w.act(A, MagicCommand::CastSpell { object: spell }));
        let MagicOutcome::SuspendedObjectChoice(choice) = w.resolve_top() else {
            panic!("copy choice");
        };
        committed(&w.answer(A, choice.choose(original).unwrap()));
        let copy = object_in(&w.engine, None, ZoneKind::Battlefield, copy_oracle);
        let copied = w
            .engine
            .effective_activated_ability_definition(copy, 0)
            .unwrap();
        assert_eq!(copied.activation, expected.activation);
        assert_eq!(copied.targets, expected.targets);
        assert_eq!(copied.primary_program(), expected.primary_program());
        let cost = copied.activation.as_ref().unwrap();
        assert!(cost.taps_source);
        assert_eq!(
            cost.source_disposition,
            ActivationSourceDisposition::Sacrifice
        );
        assert_eq!(cost.source_counter_cost, None);
        assert!(copied.additional_costs.is_empty());
        assert_eq!(copied.targets[0].chooser, TargetChooser::AbilityController);
        if split {
            assert_eq!(
                copied.targets[1].chooser,
                TargetChooser::OpponentChosenByAbilityController
            );
        }
        if split {
            next_controller_turn(&mut w);
        }
        w.mana(well);
        let second = split.then_some(Target::Player(A));
        committed(&w.targets(original, Target::Player(B), second));
        assert_departed(&mut w, original, oracle);
        committed(&w.resolve_top());
        assert_damage_source(&w.engine, original);
        assert!(w.engine.state.objects().get(copy).is_some());
        assert_eq!(
            w.engine
                .effective_activated_ability_definition(copy, 0)
                .unwrap()
                .activation,
            expected.activation
        );
        committed(&w.targets(copy, Target::Player(B), second));
        assert_eq!(pool(&w.engine), 1, "both activations pay mana");
        assert_tapped_before_sacrifice(&w.engine, copy);
        assert_departed(&mut w, copy, copy_oracle);
        committed(&w.resolve_top());
        assert_damage_source(&w.engine, copy);
        assert_eq!(
            w.engine.player(B).unwrap().life.get(),
            if split { 18 } else { 16 }
        );
        assert_eq!(
            w.engine.player(A).unwrap().life.get(),
            if split { 18 } else { 20 }
        );
        assert!(w.engine.stack_objects().is_empty());
        w.replay();
    }
}
