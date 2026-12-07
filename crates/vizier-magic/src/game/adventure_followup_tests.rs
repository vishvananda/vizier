use super::*;
use crate::{PuzzleCard, PuzzleSetup, SimulationActionKind, VisibleActionKind};
use std::collections::BTreeMap;

#[path = "adventure_bot_followup_tests.rs"]
mod bot;

#[path = "adventure_aura_followup_tests.rs"]
mod aura;

fn setup(
    board: &[(u32, &str, bool)],
    hand: &[(u32, &str)],
) -> (MagicEngine, BTreeMap<PlayerId, Vec<crate::DefinitionId>>) {
    setup_with(board, hand, |_| {})
}

fn setup_with(
    board: &[(u32, &str, bool)],
    hand: &[(u32, &str)],
    configure: impl FnOnce(&mut [PuzzleCard]),
) -> (MagicEngine, BTreeMap<PlayerId, Vec<crate::DefinitionId>>) {
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            CardPack::from_json_lines(include_str!(
                "../../../../fixtures/cards/adventure-followups.jsonl"
            ))
            .unwrap()
        })
        .clone();
    let mut cards = board
        .iter()
        .map(|(player, name, tapped)| (*player, *name, ZoneKind::Battlefield, *tapped))
        .chain(
            hand.iter()
                .map(|(player, name)| (*player, *name, ZoneKind::Hand, false)),
        )
        .map(|(player, name, zone, tapped)| PuzzleCard {
            definition: pack
                .id_for_name(name)
                .unwrap_or_else(|| panic!("missing fixture {name}")),
            owner: PlayerId(player),
            zone,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect::<Vec<_>>();
    configure(&mut cards);
    for player in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..10).map(|_| PuzzleCard {
            definition: pack.id_for_name("Island").unwrap(),
            owner: player,
            zone: ZoneKind::Library,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }));
    }
    let decks = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|player| {
            (
                player,
                cards
                    .iter()
                    .filter(|card| card.owner == player)
                    .map(|card| card.definition)
                    .collect(),
            )
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([74; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, decks)
}

fn object(engine: &MagicEngine, player: u32, zone: ZoneKind, name: &str) -> ObjectId {
    engine
        .objects_in(engine.location(
            zone,
            (zone != ZoneKind::Battlefield).then_some(PlayerId(player)),
        ))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == engine.pack.id_for_name(name)
                && (zone != ZoneKind::Battlefield
                    || engine.controller(*object) == Some(PlayerId(player)))
        })
        .unwrap()
}

fn act(engine: &mut MagicEngine, player: u32, command: MagicCommand) -> MagicOutcome {
    let id = engine
        .in_flight
        .as_ref()
        .map_or(engine.state.revision.0 + 10_000, |pending| {
            pending.meta.command_id.0
        });
    engine.submit(meta(engine, PlayerId(player), id), command)
}

fn pay(engine: &mut MagicEngine) {
    let payment = engine.pending_payment().expect("payment");
    let actor = engine.semantic_actor();
    committed(&act(
        engine,
        actor.0,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
}

fn tick(engine: &mut MagicEngine) {
    let domain = engine.semantic_legal_actions(1024).unwrap();
    let action = domain
        .actions
        .iter()
        .find(|action| matches!(action.kind, SimulationActionKind::Pass))
        .or_else(|| {
            domain.actions.iter().find(|action| {
                matches!(&action.kind,
            SimulationActionKind::Attack { attackers, .. } if attackers.is_empty())
            })
        })
        .or_else(|| {
            domain.actions.iter().find(|action| {
                matches!(&action.kind,
            SimulationActionKind::Block(blocks) if blocks.is_empty())
            })
        })
        .unwrap_or_else(|| panic!("expected a pass or empty combat: {:?}", domain.actions));
    let (meta, command) = engine
        .semantic_dispatch(
            action,
            ActorId(u64::from(action.player.0)),
            ClientCommandId(engine.state.revision.0 + 20_000),
        )
        .unwrap();
    committed(&engine.submit(meta, command));
}

fn until(engine: &mut MagicEngine, done: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..80 {
        if done(engine) {
            return;
        }
        tick(engine);
    }
    panic!("turn did not advance");
}

fn can_activate(engine: &MagicEngine, player: u32, source: ObjectId) -> bool {
    let mut projection = ViewerProjection::new(PlayerId(player), 1);
    let view = engine.project_with(&mut projection);
    view.actions.iter().any(|action| {
        action.kind == VisibleActionKind::ActivateAbility
            && action.source.and_then(|handle| projection.resolve(handle)) == Some(source)
    })
}

#[test]
fn prodigal_remains_summoning_sick_through_the_opponents_turn() {
    let (mut engine, _) = setup(&[(1, "Island", false); 3], &[(1, "Prodigal Sorcerer")]);
    let card = object(&engine, 1, ZoneKind::Hand, "Prodigal Sorcerer");
    assert!(matches!(
        act(&mut engine, 1, MagicCommand::CastSpell { object: card }),
        MagicOutcome::SuspendedPayment(_)
    ));
    pay(&mut engine);
    until(&mut engine, |engine| engine.stack_objects().is_empty());
    let creature = object(&engine, 1, ZoneKind::Battlefield, "Prodigal Sorcerer");
    assert!(!can_activate(&engine, 1, creature));
    until(&mut engine, |engine| {
        engine.active_player() == Some(PlayerId(2)) && engine.semantic_actor() == PlayerId(1)
    });
    assert!(
        !can_activate(&engine, 1, creature),
        "the opponent's untap did not mature the creature"
    );
    let before = engine.state.canonical_hash();
    assert!(matches!(
        act(
            &mut engine,
            1,
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: creature,
                    ability_ordinal: 0
                },
            }
        ),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(engine.state.canonical_hash(), before);
    let view = engine.project(PlayerId(1));
    assert!(
        view.permanent_details
            .iter()
            .any(|detail| detail.summoning_sick)
    );
    let restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap();
    assert!(!can_activate(&restored, 1, creature));
    until(&mut engine, |engine| {
        engine.active_player() == Some(PlayerId(1)) && engine.semantic_actor() == PlayerId(1)
    });
    assert!(can_activate(&engine, 1, creature));
    assert!(
        !engine
            .project(PlayerId(1))
            .permanent_details
            .iter()
            .any(|detail| detail.summoning_sick)
    );
}

#[test]
fn uncastable_growth_has_no_useful_cast_offer() {
    let (engine, _) = setup(&[(1, "Forest", false)], &[(1, "Giant Growth")]);
    assert!(
        !engine
            .project(PlayerId(1))
            .actions
            .iter()
            .any(|action| action.kind == VisibleActionKind::CastSpell)
    );
    assert_impossible_additional_cost_has_no_cast_offer();
}

fn assert_impossible_additional_cost_has_no_cast_offer() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let spell = pack.id_for_name("Sacrifice").expect("Sacrifice");
    let creature = pack.id_for_name("Grizzly Bears").expect("Grizzly Bears");
    let player = PlayerId(1);
    for (candidate, offered) in [
        (None, false),
        (Some((player, ZoneKind::Battlefield)), true),
        (Some((PlayerId(2), ZoneKind::Battlefield)), false),
        (Some((player, ZoneKind::Graveyard)), false),
    ] {
        let mut cards = vec![PuzzleCard {
            definition: spell,
            owner: player,
            zone: ZoneKind::Hand,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }];
        if let Some((owner, zone)) = candidate {
            cards.push(PuzzleCard {
                definition: creature,
                owner,
                zone,
                // Sacrifice does not require an untapped or mature creature.
                tapped: zone == ZoneKind::Battlefield,
                plus_one_counters: 0,
                attached_to: None,
            });
        }
        let mut engine = MagicEngine::new_puzzle(
            MatchId(*b"add-cost-offer01"),
            [19; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .expect("additional-cost fixture");
        engine
            .state
            .instances
            .get_mut(engine.state.root_game)
            .expect("root game")
            .players
            .get_mut(&player)
            .expect("player")
            .unlimited_mana = true;
        let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[0];
        assert_eq!(
            engine.can_offer_cast(player, spell),
            offered,
            "{candidate:?}"
        );
        assert_eq!(
            engine
                .project(player)
                .actions
                .iter()
                .any(|offer| { offer.kind == VisibleActionKind::CastSpell }),
            offered,
            "only a creature on the caster's battlefield can pay: {candidate:?}"
        );
        let outcome = act(
            &mut engine,
            player.0,
            MagicCommand::CastSpell { object: spell },
        );
        if offered {
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::SuspendedObjectChoice(_)
                        | MagicOutcome::SuspendedObjectGroup(_)
                        | MagicOutcome::SuspendedPayment(_)
                ),
                "payable sacrifice cost opens its continuation: {outcome:?}"
            );
        } else {
            assert!(matches!(
                outcome,
                MagicOutcome::Rejected(CommandRejection::CannotPay)
            ));
        }
    }
}

#[test]
fn drain_power_keeps_responses_then_offers_basic_land_order() {
    let (mut engine, _) = setup(
        &[
            (1, "Island", false),
            (1, "Island", false),
            (2, "Mountain", false),
            (2, "Forest", false),
        ],
        &[(1, "Drain Power")],
    );
    let spell = object(&engine, 1, ZoneKind::Hand, "Drain Power");
    let MagicOutcome::Suspended(target) =
        act(&mut engine, 1, MagicCommand::CastSpell { object: spell })
    else {
        panic!("Drain Power target");
    };
    assert!(matches!(
        act(
            &mut engine,
            1,
            target.choose_single(Target::Player(PlayerId(2))).unwrap()
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    pay(&mut engine);
    tick(&mut engine);
    assert_eq!(
        engine.semantic_actor(),
        PlayerId(2),
        "opponent receives response priority"
    );
    assert!(engine.project(PlayerId(2)).mana_ability.is_none());
    let MagicOutcome::SuspendedManaAbility(first) = act(&mut engine, 2, MagicCommand::PassPriority)
    else {
        panic!("choose which basic land to activate first");
    };
    assert_eq!(first.sources.len(), 2);
    assert_ne!(first.sources[0].source, first.sources[1].source);
    choose_first_forced_mana(&mut engine);
    let final_choice =
        crate::game::forced_mana_transfer::pending(&engine).expect("one remaining basic land");
    assert_eq!(final_choice.sources, [first.sources[1]]);
    committed(&act(
        &mut engine,
        2,
        MagicCommand::ChooseManaAbility {
            decision_id: final_choice.id,
            decision_revision: final_choice.expected_revision,
            activation: final_choice.sources[0],
        },
    ));
    assert!(engine.stack_objects().is_empty());
    assert!(
        engine.project(PlayerId(2)).mana_ability.is_none(),
        "all mandatory activations have been chosen"
    );
    assert!(
        engine
            .project(PlayerId(2))
            .battlefield
            .iter()
            .filter(|card| card.controller == PlayerId(2))
            .all(|card| card.tapped)
    );
    assert_eq!(engine.player(PlayerId(1)).unwrap().mana.len(), 2);
}

#[test]
fn drain_power_retains_a_real_dual_land_color_choice() {
    let engine = suspended_drain_power();
    assert_eq!(
        engine
            .project(PlayerId(2))
            .mana_ability
            .unwrap()
            .sources
            .len(),
        2
    );
}

pub(in crate::game) fn suspended_drain_power() -> MagicEngine {
    suspended_drain_power_with_lands(1)
}

pub(in crate::game) fn suspended_drain_power_with_lands(dual_lands: usize) -> MagicEngine {
    let mut board = vec![(1, "Island", false), (1, "Island", false)];
    board.extend((0..dual_lands).map(|_| (2, "Tropical Island", false)));
    let (mut engine, _) = setup(&board, &[(1, "Drain Power")]);
    let spell = object(&engine, 1, ZoneKind::Hand, "Drain Power");
    let MagicOutcome::Suspended(target) =
        act(&mut engine, 1, MagicCommand::CastSpell { object: spell })
    else {
        panic!("Drain Power target");
    };
    assert!(matches!(
        act(
            &mut engine,
            1,
            target.choose_single(Target::Player(PlayerId(2))).unwrap()
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    pay(&mut engine);
    tick(&mut engine);
    assert!(matches!(
        act(&mut engine, 2, MagicCommand::PassPriority),
        MagicOutcome::SuspendedManaAbility(_)
    ));
    engine
}

pub(in crate::game) fn choose_first_forced_mana(engine: &mut MagicEngine) {
    let first = crate::game::forced_mana_transfer::pending(engine).expect("first choice");
    assert!(matches!(
        act(
            engine,
            first.player.0,
            MagicCommand::ChooseManaAbility {
                decision_id: first.id,
                decision_revision: first.expected_revision,
                activation: first.sources[0],
            }
        ),
        MagicOutcome::SuspendedManaAbility(_)
    ));
}

#[test]
fn warriors_evasion_indicator_appears_on_resolution_and_expires() {
    let (mut engine, _) = setup(
        &[(1, "Dwarven Warriors", false), (1, "Grizzly Bears", false)],
        &[],
    );
    let source = object(&engine, 1, ZoneKind::Battlefield, "Dwarven Warriors");
    let bear = object(&engine, 1, ZoneKind::Battlefield, "Grizzly Bears");
    let MagicOutcome::Suspended(target) = act(
        &mut engine,
        1,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("Warriors target");
    };
    committed(&act(
        &mut engine,
        1,
        target.choose_single(Target::Object(bear)).unwrap(),
    ));
    until(&mut engine, |engine| engine.stack_objects().is_empty());
    assert_eq!(
        engine
            .project(PlayerId(1))
            .permanent_details
            .iter()
            .filter(|detail| detail.cant_be_blocked)
            .count(),
        1
    );
    until(&mut engine, |engine| engine.active_flow().turn.ordinal == 2);
    assert!(
        !engine
            .project(PlayerId(1))
            .permanent_details
            .iter()
            .any(|detail| detail.cant_be_blocked)
    );
}

fn checkpoint_for(engine: &MagicEngine, player: PlayerId) -> crate::RecipientCheckpoint {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: player,
            rules: engine.pack.ruleset().hash(),
            content: engine.pack.canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap();
    engine
        .recipient_checkpoint(player, cursor, |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap()
}

fn checkpoint(engine: &MagicEngine) -> crate::RecipientCheckpoint {
    checkpoint_for(engine, PlayerId(1))
}

#[test]
fn kird_ape_client_plan_uses_only_the_mountain() {
    let (engine, decks) = setup(
        &[
            (1, "Mountain", false),
            (1, "Forest", false),
            (1, "Forest", false),
        ],
        &[(1, "Kird Ape"), (1, "Giant Growth"), (1, "Lightning Bolt")],
    );
    let card = object(&engine, 1, ZoneKind::Hand, "Kird Ape");
    let cast = engine
        .semantic_action_for_command(PlayerId(1), &MagicCommand::CastSpell { object: card })
        .unwrap();
    let checkpoint = checkpoint(&engine);
    let report = crate::plan_recipient_payment(
        &engine.pack,
        &checkpoint.search_request(&decks, &[cast], 1, [8; 32]),
        crate::PaymentPlanningLimits::default(),
    )
    .unwrap();
    let plan = report.plan.unwrap();
    assert_eq!(plan.decision.steps.len(), 1, "one whole payment");
    let sources = engine
        .semantic_payment_sources(PlayerId(1), &plan.decision.steps)
        .unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(
        sources[0].source,
        object(&engine, 1, ZoneKind::Battlefield, "Mountain")
    );
}

#[test]
fn lightning_bolt_drag_preview_uses_the_client_plan_before_target_selection() {
    let (mut engine, decks) = setup(
        &[
            (1, "Mountain", false),
            (1, "Forest", false),
            (1, "Forest", false),
        ],
        &[(1, "Lightning Bolt")],
    );
    let spell = object(&engine, 1, ZoneKind::Hand, "Lightning Bolt");
    let cast = engine
        .semantic_action_for_command(PlayerId(1), &MagicCommand::CastSpell { object: spell })
        .unwrap();
    let checkpoint = checkpoint(&engine);
    let before = engine.state.canonical_hash();
    let preview = crate::preview_recipient_payment(
        &engine.pack,
        &checkpoint.search_request(&decks, std::slice::from_ref(&cast), 1, [8; 32]),
        crate::PaymentPlanningLimits::default(),
    )
    .unwrap()
    .plan
    .unwrap();
    assert_eq!(engine.state.canonical_hash(), before);
    let sources = engine
        .semantic_payment_sources(PlayerId(1), &preview.decision.steps)
        .unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(
        sources[0].source,
        object(&engine, 1, ZoneKind::Battlefield, "Mountain")
    );
    let MagicOutcome::Suspended(targets) =
        act(&mut engine, 1, MagicCommand::CastSpell { object: spell })
    else {
        panic!("target");
    };
    let command = targets.choose_single(Target::Player(PlayerId(2))).unwrap();
    let target = engine
        .semantic_action_for_command(PlayerId(1), &command)
        .unwrap();
    let plan = crate::plan_recipient_payment(
        &engine.pack,
        &checkpoint.search_request(&decks, &[cast, target], 1, [8; 32]),
        crate::PaymentPlanningLimits::default(),
    )
    .unwrap()
    .plan
    .unwrap();
    assert_eq!(
        engine
            .semantic_payment_sources(PlayerId(1), &plan.decision.steps)
            .unwrap(),
        sources
    );
    assert!(!plan.changed_from_announcement);
}
