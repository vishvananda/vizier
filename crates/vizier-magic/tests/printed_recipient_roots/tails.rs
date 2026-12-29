//! The two printed Tails activations at serialized recipient roots.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::common::{pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, PaymentSelection, PuzzleCard, PuzzleSetup, Target, TargetSelection,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TAILS: &str = "01c8d29f-4924-4d55-80bc-0c0c06bcb733";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BEETLE: &str = "3f79603a-3173-404e-8c69-b2254c1270dc";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const SOURCE: &str = include_str!("tails-sources.jsonl");

fn opponent(actor: PlayerId) -> PlayerId {
    if actor == A { B } else { A }
}

fn fixture(actor: PlayerId) -> MagicEngine {
    fixture_with_hidden(actor, SHOCK)
}

fn fixture_with_hidden(actor: PlayerId, hidden: &str) -> MagicEngine {
    fixture_with_extra(actor, hidden, false)
}

fn fixture_with_extra(actor: PlayerId, hidden: &str, permanent_spell: bool) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (TAILS, actor, ZoneKind::Battlefield),
        (BEAR, actor, ZoneKind::Battlefield),
        (BEETLE, opponent(actor), ZoneKind::Battlefield),
        (MOUNTAIN, opponent(actor), ZoneKind::Battlefield),
        (hidden, opponent(actor), ZoneKind::Hand),
    ];
    if permanent_spell {
        rows.push((FOREST, opponent(actor), ZoneKind::Battlefield));
    }
    rows.extend(std::iter::repeat_n(
        (PLAINS, actor, ZoneKind::Battlefield),
        4,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([204; 16]),
        [204; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    if actor == B && !permanent_spell {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

// Round-trip and dispatch the actual recipient capability, not just the native command.
pub(super) fn recipient_submit(
    game: &mut MagicEngine,
    id: &mut u64,
    actor: PlayerId,
    command: &MagicCommand,
) -> MagicOutcome {
    let other = opponent(actor);
    let mut projection = ViewerProjection::for_player_view(actor, 7);
    let action = game
        .player_view_action_for_command(&mut projection, actor, command)
        .expect("actor can bind issued action");
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&bytes).unwrap();
    assert_eq!(action, decoded);
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(other, 7),
            other,
            command,
        )
        .is_err()
    );
    assert!(
        game.player_view_dispatch(
            &mut ViewerProjection::for_player_view(other, 7),
            &decoded,
            ActorId(100 + u64::from(other.0)),
            ClientCommandId(*id),
        )
        .is_err()
    );
    let (meta, bound) = game
        .player_view_dispatch(
            &mut projection,
            &decoded,
            ActorId(100 + u64::from(actor.0)),
            ClientCommandId(*id),
        )
        .expect("actor dispatches its issued capability");
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
    }
    if matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::SuspendedPayment(_)
    ) && matches!(
        command,
        MagicCommand::ChooseTargets { .. } | MagicCommand::ChoosePayment { .. }
    ) {
        let mut rejected = game.clone();
        let before = rejected.state().clone();
        if let Ok((meta, command)) = rejected.player_view_dispatch(
            &mut projection,
            &decoded,
            ActorId(100 + u64::from(actor.0)),
            ClientCommandId(*id),
        ) {
            assert!(
                matches!(rejected.submit(meta, command), MagicOutcome::Rejected(_)),
                "consumed decision capability must be rejected"
            );
        }
        assert_eq!(rejected.state(), &before, "stale action changed state");
    }
    outcome
}

fn paired(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "eight-and-a-half-tails", stage);
    }
}

fn priority_for(game: &mut MagicEngine, id: &mut u64, actor: PlayerId) {
    let PriorityState::Window { holder, .. } =
        game.state().active_flow_context().unwrap().flow().priority
    else {
        panic!("priority window");
    };
    if holder != actor {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
}

fn activate(
    game: &mut MagicEngine,
    id: &mut u64,
    actor: PlayerId,
    ordinal: u32,
    target: &str,
    target_zone: ZoneKind,
    forbidden: Option<&str>,
) -> MagicEngine {
    priority_for(game, id, actor);
    let source = object_in(game, None, ZoneKind::Battlefield, TAILS);
    let outcome = recipient_submit(
        game,
        id,
        actor,
        &MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::Suspended(_)),
        "target choice: {outcome:?}"
    );
    paired(game, "target decision");
    let mut branch = root(game, actor).expect("decision authority reconstructs decoded root");
    let target = object_in(&branch, None, target_zone, target);
    let pending = branch
        .pending_target_decision()
        .expect("issued target decision");
    if let Some(forbidden) = forbidden {
        let object = object_in(&branch, None, ZoneKind::Battlefield, forbidden);
        assert!(pending.choose_single(Target::Object(object)).is_none());
        let forged = MagicCommand::ChooseTargets {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            groups: vec![TargetSelection {
                group_id: pending.groups[0].id,
                targets: vec![Target::Object(object)],
                divisions: Vec::new(),
            }],
        };
        // Binding translates visible handles; legality may be decided only
        // when the resulting command is submitted to the pending decision.
        let mut projection = ViewerProjection::for_player_view(actor, 7);
        let action = branch
            .player_view_action_for_command(&mut projection, actor, &forged)
            .expect("visible forged target binds before legality is checked");
        let action = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&action),
        )
        .unwrap();
        let mut rejected = branch.clone();
        let before = rejected.state().clone();
        let (meta, bound) = rejected
            .player_view_dispatch(
                &mut projection,
                &action,
                ActorId(100 + u64::from(actor.0)),
                rejected.pending_command_id().unwrap(),
            )
            .expect("forged visible target dispatches to the rules check");
        assert_eq!(bound, forged);
        assert!(matches!(
            rejected.submit(meta, bound),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(rejected.state(), &before, "forged action changed state");
        let mut rejected = branch.clone();
        let before = rejected.state().clone();
        let mut rejected_id = rejected.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut rejected, &mut rejected_id, actor, forged),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(rejected.state(), &before);
    }
    assert!(
        pending
            .choose_single(Target::Player(opponent(actor)))
            .is_none()
    );
    let command = pending
        .choose_single(Target::Object(target))
        .expect("legal target offered");
    *id = branch.pending_command_id().unwrap().0;
    let outcome = recipient_submit(&mut branch, id, actor, &command);
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(_) => {
            paired(&branch, "payment decision");
            branch = root(&branch, actor).expect("payment authority reconstructs decoded root");
            let payment = branch.pending_payment().expect("issued payment decision");
            *id = branch.pending_command_id().unwrap().0;
            let command = MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    floating: match ordinal {
                        0 => vec![0, 1],
                        1 => vec![0],
                        _ => panic!("unexpected printed ability ordinal {ordinal}"),
                    },
                    ..Default::default()
                }),
            };
            let outcome = recipient_submit(&mut branch, id, actor, &command);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "payment: {outcome:?}"
            );
        }
        other @ (MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::Rejected(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::SuspendedModes(_)
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedObjectChoice(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::SuspendedComponent(_)
        | MagicOutcome::SuspendedDiscardPlacement(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::WorkYield(_)
        | MagicOutcome::Faulted(_)) => panic!("activation continuation: {other:?}"),
    }
    paired(&branch, "activation on stack");
    resolve(&mut branch, id);
    paired(&branch, "activation resolved");
    branch
}

fn colors(game: &MagicEngine, oracle: &str) -> u8 {
    let object: ObjectId = object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(object).unwrap().colors.bits()
}

#[test]
fn tails_printed_activations_and_recipient_decisions_for_both_players() {
    for actor in [A, B] {
        let game = fixture(actor);
        paired(&game, "initial");
        for viewer in [A, B] {
            let mut branch = root_with_graph(&game, viewer, |graph| {
                assert!(
                    graph.visible_other_hands.is_empty(),
                    "opposing hand stays private"
                );
            })
            .expect("initial recipient root");
            let mut id = 4000 + u64::from(viewer.0) * 100 + u64::from(actor.0) * 10;
            tap_mana(&mut branch, &mut id, actor, PLAINS, 4);
            // Generic cost is paid from a deliberately floated source; the enemy
            // permanent is legal for color but illegal for the protection ability.
            let mut branch = activate(
                &mut branch,
                &mut id,
                actor,
                1,
                BEETLE,
                ZoneKind::Battlefield,
                None,
            );
            assert_eq!(colors(&branch, BEETLE), 1, "black is replaced by white");
            assert_eq!(colors(&branch, BEAR), 16);
            let mut branch = activate(
                &mut branch,
                &mut id,
                actor,
                0,
                BEAR,
                ZoneKind::Battlefield,
                Some(BEETLE),
            );
            assert_eq!(colors(&branch, BEETLE), 1);
            // Tails is white, so its color ability cannot target the protected bear.
            priority_for(&mut branch, &mut id, actor);
            let source = object_in(&branch, None, ZoneKind::Battlefield, TAILS);
            let out = submit(
                &mut branch,
                &mut id,
                actor,
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source,
                        ability_ordinal: 1,
                    },
                },
            );
            let MagicOutcome::Suspended(choice) = out else {
                panic!("color targets: {out:?}");
            };
            let bear = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
            assert!(choice.choose_single(Target::Object(bear)).is_none());
        }
    }
}

#[test]
fn tails_makes_a_spell_white_before_it_resolves_from_both_roots() {
    for actor in [A, B] {
        let original = fixture(actor);
        for viewer in [A, B] {
            let mut game = root(&original, viewer).expect("initial decoded recipient root");
            let mut id = 6000 + u64::from(actor.0) * 100 + u64::from(viewer.0) * 10;
            tap_mana(&mut game, &mut id, actor, PLAINS, 3);
            let mut game = activate(
                &mut game,
                &mut id,
                actor,
                0,
                BEAR,
                ZoneKind::Battlefield,
                Some(BEETLE),
            );
            let caster = opponent(actor);
            priority_for(&mut game, &mut id, caster);
            tap_mana(&mut game, &mut id, caster, MOUNTAIN, 1);
            let shock = object_in(&game, Some(caster), ZoneKind::Hand, SHOCK);
            let outcome = recipient_submit(
                &mut game,
                &mut id,
                caster,
                &MagicCommand::CastSpell { object: shock },
            );
            assert!(
                matches!(outcome, MagicOutcome::Suspended(_)),
                "Shock target: {outcome:?}"
            );
            paired(&game, "Shock target decision");
            let mut game = root(&game, caster).expect("caster's decoded pending target");
            let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
            let choice = game
                .pending_target_decision()
                .unwrap()
                .choose_single(Target::Object(bear))
                .expect("red Shock can target the protected bear");
            id = game.pending_command_id().unwrap().0;
            let outcome = recipient_submit(&mut game, &mut id, caster, &choice);
            match outcome {
                MagicOutcome::Committed(_) => {}
                MagicOutcome::SuspendedPayment(_) => {
                    paired(&game, "Shock payment");
                    game = root(&game, caster).expect("caster's decoded payment root");
                    let payment = game.pending_payment().expect("issued Shock payment");
                    id = game.pending_command_id().unwrap().0;
                    let command = MagicCommand::ChoosePayment {
                        decision_id: payment.id,
                        decision_revision: payment.expected_revision,
                        choice: ManaPaymentChoice::Pay(PaymentSelection {
                            floating: vec![0],
                            ..Default::default()
                        }),
                    };
                    let out = recipient_submit(&mut game, &mut id, caster, &command);
                    assert!(
                        matches!(out, MagicOutcome::Committed(_)),
                        "Shock payment: {out:?}"
                    );
                }
                other @ (MagicOutcome::SuspendedValueChoice(_)
                | MagicOutcome::Rejected(_)
                | MagicOutcome::SuspendedVariables(_)
                | MagicOutcome::SuspendedModes(_)
                | MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedTapState(_)
                | MagicOutcome::SuspendedBasicLandType(_)
                | MagicOutcome::SuspendedTextWord(_)
                | MagicOutcome::SuspendedManaAbility(_)
                | MagicOutcome::SuspendedDamageOrder(_)
                | MagicOutcome::SuspendedReplacement(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedProliferate(_)
                | MagicOutcome::SuspendedVenture(_)
                | MagicOutcome::SuspendedComponent(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
                | MagicOutcome::DecisionAborted
                | MagicOutcome::WorkYield(_)
                | MagicOutcome::Faulted(_)) => panic!("Shock continuation: {other:?}"),
            }
            paired(&game, "red Shock on stack");
            let mut game = activate(&mut game, &mut id, actor, 1, SHOCK, ZoneKind::Stack, None);
            paired(&game, "white Shock on stack");
            resolve(&mut game, &mut id);
            object_in(&game, None, ZoneKind::Battlefield, BEAR);
            object_in(&game, Some(caster), ZoneKind::Graveyard, SHOCK);
            paired(&game, "Shock resolved with illegal target");
        }
    }
}

#[test]
fn tails_permanent_spell_color_follows_the_resolving_spell_from_both_roots() {
    // A casts the green permanent; B activates the real printed ability.
    let original = fixture_with_extra(B, BEAR, true);
    paired(&original, "permanent spell initial");
    for viewer in [A, B] {
        let mut game = root(&original, viewer).expect("initial recipient root");
        let mut id = 9000 + u64::from(viewer.0) * 100;
        tap_mana(&mut game, &mut id, A, FOREST, 1);
        tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
        let card = object_in(&game, Some(A), ZoneKind::Hand, BEAR);
        let outcome = recipient_submit(
            &mut game,
            &mut id,
            A,
            &MagicCommand::CastSpell { object: card },
        );
        match outcome {
            MagicOutcome::Committed(_) => {}
            MagicOutcome::SuspendedPayment(_) => {
                paired(&game, "permanent spell payment");
                game = root(&game, A).expect("caster's decoded payment root");
                let payment = game.pending_payment().expect("issued creature payment");
                id = game.pending_command_id().unwrap().0;
                let command = MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Pay(PaymentSelection {
                        floating: vec![0, 1],
                        ..Default::default()
                    }),
                };
                assert!(matches!(
                    recipient_submit(&mut game, &mut id, A, &command),
                    MagicOutcome::Committed(_)
                ));
            }
            other @ (MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::Rejected(_)
            | MagicOutcome::SuspendedVariables(_)
            | MagicOutcome::SuspendedModes(_)
            | MagicOutcome::Suspended(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedTextWord(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedObjectGroup(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::Faulted(_)) => panic!("permanent spell cast: {other:?}"),
        }
        let spell = object_in(&game, None, ZoneKind::Stack, BEAR);
        assert_eq!(
            game.current_characteristics(spell).unwrap().colors.bits(),
            16
        );
        paired(&game, "green permanent spell");
        priority_for(&mut game, &mut id, B);
        tap_mana(&mut game, &mut id, B, PLAINS, 1);
        let mut game = activate(&mut game, &mut id, B, 1, BEAR, ZoneKind::Stack, None);
        let spell = object_in(&game, None, ZoneKind::Stack, BEAR);
        assert_eq!(
            game.current_characteristics(spell).unwrap().colors.bits(),
            1
        );
        resolve(&mut game, &mut id);
        paired(&game, "white permanent entered");
        for recipient in [A, B] {
            let branch = root(&game, recipient).expect("recipient root after entry");
            let flow = branch.state().active_flow_context().unwrap();
            let definition = branch.card_pack().id_for_oracle(BEAR).unwrap();
            let mut seen = 0;
            for (object, state) in flow.objects() {
                let ObjectRole::Permanent(permanent) = &state.role else {
                    continue;
                };
                if state
                    .representation
                    .card_like()
                    .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                    != Some(definition)
                {
                    continue;
                }
                let expected = if permanent.base_controller == A {
                    1
                } else {
                    16
                };
                assert_eq!(
                    branch
                        .current_characteristics(object)
                        .unwrap()
                        .colors
                        .bits(),
                    expected
                );
                seen += 1;
            }
            assert_eq!(seen, 2, "both the successor and unrelated bear are present");
        }
    }
}

#[test]
fn tails_recipient_continuation_does_not_disclose_hidden_hand_twin() {
    let mut first = fixture_with_hidden(A, SHOCK);
    let mut second = fixture_with_hidden(A, BEETLE);
    let mut first_id = 8000;
    let mut second_id = 8000;
    tap_mana(&mut first, &mut first_id, A, PLAINS, 1);
    tap_mana(&mut second, &mut second_id, A, PLAINS, 1);
    let first = activate(
        &mut first,
        &mut first_id,
        A,
        1,
        BEETLE,
        ZoneKind::Battlefield,
        None,
    );
    let second = activate(
        &mut second,
        &mut second_id,
        A,
        1,
        BEETLE,
        ZoneKind::Battlefield,
        None,
    );
    let mut first_graph = None;
    let mut second_graph = None;
    let first_root = root_with_graph(&first, A, |graph| first_graph = Some(graph.clone()))
        .expect("first serialized private-twin root");
    let second_root = root_with_graph(&second, A, |graph| second_graph = Some(graph.clone()))
        .expect("second serialized private-twin root");
    assert_eq!(
        first_graph, second_graph,
        "opponent's hidden card stays private"
    );
    assert_eq!(colors(&first_root, BEETLE), 1);
    assert_eq!(colors(&second_root, BEETLE), 1);
}
