//! A taxed combat declaration survives the recipient boundary and planning.
use super::*;
use crate::{decode_reference_graph, encode_reference_graph};
use std::collections::BTreeMap;
use vizier_core::ObjectId;
use vizier_magic::{
    PaymentOutcomeScope, PaymentPlanningLimits, RecipientHypothesisSource,
    SemanticCombatDeclaration, SemanticPendingSubject, SimulationError, VisibleActionKind,
    plan_recipient_payment,
};

fn pack() -> CardPack {
    CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/recipient-combat-payment.jsonl"
    )))
    .unwrap()
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    id: u64,
    command: MagicCommand,
) -> MagicOutcome {
    engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        },
        command,
    )
}

fn puzzle(cards: &[(&str, PlayerId, Option<usize>)]) -> (CardPack, MagicEngine) {
    let pack = pack();
    let engine = MagicEngine::new_puzzle(
        MatchId([199; 16]),
        [199; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: cards
                .iter()
                .map(|(name, owner, attached_to)| PuzzleCard {
                    definition: pack.id_for_name(name).unwrap(),
                    owner: *owner,
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: *attached_to,
                })
                .collect(),
        },
    )
    .unwrap();
    (pack, engine)
}

fn object(engine: &MagicEngine, name: &str) -> ObjectId {
    let definition = engine.card_pack().id_for_name(name).unwrap();
    engine
        .state()
        .active_objects()
        .find_map(|(id, object)| {
            (object.representation.card_like()?.card_definition()? == definition).then_some(id)
        })
        .unwrap()
}

fn enter_declaration(engine: &mut MagicEngine, player: PlayerId, kind: VisibleActionKind) {
    let start = if kind == VisibleActionKind::DeclareAttackers {
        1
    } else {
        201
    };
    for id in start..start + 12 {
        let current = view_for(engine, player);
        if current
            .view()
            .actions
            .iter()
            .any(|offer| offer.kind == kind)
        {
            return;
        }
        let holder = current.view().priority.holder.unwrap();
        let outcome = submit(engine, holder, id, MagicCommand::PassPriority);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("combat declaration never offered");
}

fn attack_payment() -> (CardPack, MagicEngine) {
    let (pack, mut engine) = puzzle(&[
        ("Samite Healer", PlayerId(1), None),
        ("Brainwash", PlayerId(1), Some(0)),
        ("Plains", PlayerId(1), None),
        ("Plains", PlayerId(1), None),
        ("Plains", PlayerId(1), None),
    ]);
    enter_declaration(
        &mut engine,
        PlayerId(1),
        VisibleActionKind::DeclareAttackers,
    );
    let command = MagicCommand::DeclareAttackers {
        attacker_defenders: Vec::new(),
        attackers: vec![object(&engine, "Samite Healer")],
        defender: PlayerId(2),
        bands: Vec::new(),
    };
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 100, command),
        MagicOutcome::SuspendedPayment(_)
    ));
    (pack, engine)
}

fn block_payment() -> (CardPack, MagicEngine) {
    let (pack, mut engine) = puzzle(&[
        ("Generic Power Three", PlayerId(1), None),
        ("Generic Hipparion", PlayerId(2), None),
        ("Plains", PlayerId(2), None),
    ]);
    enter_declaration(
        &mut engine,
        PlayerId(1),
        VisibleActionKind::DeclareAttackers,
    );
    let attacker = object(&engine, "Generic Power Three");
    let command = MagicCommand::DeclareAttackers {
        attacker_defenders: Vec::new(),
        attackers: vec![attacker],
        defender: PlayerId(2),
        bands: Vec::new(),
    };
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 100, command),
        MagicOutcome::Committed(_)
    ));
    enter_declaration(&mut engine, PlayerId(2), VisibleActionKind::DeclareBlockers);
    let command = MagicCommand::DeclareBlockers {
        blocks: vec![vizier_magic::BlockAssignment {
            blocker: object(&engine, "Generic Hipparion"),
            attacker,
        }],
    };
    assert!(matches!(
        submit(&mut engine, PlayerId(2), 101, command),
        MagicOutcome::SuspendedPayment(_)
    ));
    (pack, engine)
}

fn round_trip(engine: &MagicEngine, player: PlayerId) -> PlayerView {
    let original = view_for(engine, player);
    let bytes = encode_player_view(&original).unwrap();
    let restored = decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(restored, original);
    restored
}

fn decks(view: &PlayerView) -> BTreeMap<PlayerId, Vec<vizier_content_magic::CardDefId>> {
    view.recipient()
        .graph()
        .players
        .iter()
        .map(|player| {
            let cards = view
                .recipient()
                .graph()
                .battlefield
                .iter()
                .filter(|card| card.owner == player.id)
                .map(|card| card.representation.card_definition().unwrap())
                .collect();
            (player.id, cards)
        })
        .collect()
}

fn restore(pack: &CardPack, view: &PlayerView) -> Result<MagicEngine, SimulationError> {
    let recipient = view.recipient();
    let hypothesis = decks(view).sample_root(
        pack,
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
        [200; 32],
    )?;
    MagicEngine::from_semantic_graph(
        MatchId([200; 16]),
        [200; 32],
        pack.clone(),
        recipient.graph(),
        &hypothesis,
    )
}

fn finish(engine: &mut MagicEngine, player: PlayerId, choice: ManaPaymentChoice) -> MagicOutcome {
    let payment = engine.pending_payment().unwrap();
    let command_id = engine.pending_command_id().unwrap().0;
    submit(
        engine,
        player,
        command_id,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice,
        },
    )
}

#[test]
fn brainwash_attack_payment_round_trips_plans_and_commits() {
    let (pack, engine) = attack_payment();
    let view = round_trip(&engine, PlayerId(1));
    let pending = view.recipient().graph().pending_payment.as_ref().unwrap();
    assert_eq!(pending.subject, SemanticPendingSubject::CombatDeclaration);
    assert!(
        matches!(pending.combat_declaration, Some(SemanticCombatDeclaration::Attack { ref attackers, defender: PlayerId(2), ref bands, .. }) if attackers.len() == 1 && bands.is_empty())
    );
    assert_eq!(pending.offered_sources.len(), 3);
    let report = plan_recipient_payment(
        &pack,
        &view
            .recipient()
            .search_request(&decks(&view), &[], 1, [201; 32]),
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..PaymentPlanningLimits::default()
        },
    )
    .unwrap();
    assert!(report.plan.is_some(), "the bot can pay the declared attack");
    let mut restored = restore(&pack, &view).unwrap();
    assert!(matches!(
        finish(&mut restored, PlayerId(1), ManaPaymentChoice::auto_pay()),
        MagicOutcome::Committed(_)
    ));
    let after = round_trip(&restored, PlayerId(1));
    assert!(after.recipient().graph().pending_payment.is_none());
    assert_eq!(
        after
            .recipient()
            .graph()
            .combat
            .as_ref()
            .unwrap()
            .attackers
            .len(),
        1
    );
    assert_eq!(
        after
            .view()
            .battlefield
            .iter()
            .filter(|card| card.tapped)
            .count(),
        4
    );
}

#[test]
fn combat_payment_is_private_and_cancel_restores_declaration() {
    let (pack, engine) = attack_payment();
    let opponent = round_trip(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending_payment.is_none());
    assert!(opponent.view().payment.is_none());
    assert_eq!(opponent.decision_parent(), None);
    assert!(
        opponent
            .recipient()
            .graph()
            .combat
            .as_ref()
            .unwrap()
            .attackers
            .is_empty()
    );
    let mut restored = restore(&pack, &round_trip(&engine, PlayerId(1))).unwrap();
    assert_eq!(
        finish(&mut restored, PlayerId(1), ManaPaymentChoice::Cancel),
        MagicOutcome::DecisionAborted
    );
    let after = round_trip(&restored, PlayerId(1));
    assert!(after.recipient().graph().pending_payment.is_none());
    assert!(
        after
            .recipient()
            .graph()
            .combat
            .as_ref()
            .unwrap()
            .attackers
            .is_empty()
    );
    assert!(after.view().battlefield.iter().all(|card| !card.tapped));
    assert!(
        after
            .view()
            .actions
            .iter()
            .any(|action| action.kind == VisibleActionKind::DeclareAttackers)
    );
}

#[test]
fn hipparion_block_payment_round_trips_and_commits() {
    let (pack, engine) = block_payment();
    let view = round_trip(&engine, PlayerId(2));
    assert!(
        matches!(view.recipient().graph().pending_payment.as_ref().unwrap().combat_declaration, Some(SemanticCombatDeclaration::Block { ref blocks }) if blocks.len() == 1)
    );
    let mut restored = restore(&pack, &view).unwrap();
    assert!(matches!(
        finish(&mut restored, PlayerId(2), ManaPaymentChoice::auto_pay()),
        MagicOutcome::Committed(_)
    ));
    let after = round_trip(&restored, PlayerId(2));
    assert_eq!(
        after
            .recipient()
            .graph()
            .combat
            .as_ref()
            .unwrap()
            .blockers
            .len(),
        1
    );
    assert_eq!(
        after
            .view()
            .battlefield
            .iter()
            .filter(|card| card.tapped && card.owner == PlayerId(2))
            .count(),
        1
    );
}

#[test]
fn combat_payment_rejects_missing_or_foreign_declarations() {
    let (pack, engine) = attack_payment();
    let view = round_trip(&engine, PlayerId(1));
    let mut missing = view.recipient().graph().clone();
    missing.pending_payment.as_mut().unwrap().combat_declaration = None;
    assert!(encode_reference_graph(&missing).is_err());
    for corrupt in 0..3 {
        let mut graph = view.recipient().graph().clone();
        let pending = graph.pending_payment.as_mut().unwrap();
        if let Some(SemanticCombatDeclaration::Attack {
            attackers,
            defender,
            ..
        }) = &mut pending.combat_declaration
        {
            match corrupt {
                0 => attackers[0] = vizier_magic::AnalysisHandle(u64::MAX),
                1 => *defender = PlayerId(1),
                _ => pending.command_player = PlayerId(2),
            }
        }
        let hypothesis = decks(&view)
            .sample_root(
                &pack,
                &graph,
                view.recipient().knowledge(),
                view.recipient().rights(),
                [200; 32],
            )
            .unwrap();
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([200; 16]),
                [200; 32],
                pack.clone(),
                &graph,
                &hypothesis
            )
            .is_err()
        );
    }
}

#[test]
fn combat_manual_payment_picks_retain_the_declaration_and_host() {
    let (pack, engine) = attack_payment();
    let view = round_trip(&engine, PlayerId(1));
    let before = engine.state().canonical_hash();
    let selected = view.view().payment.as_ref().unwrap().sources[0].id;
    let report = vizier_magic::plan_recipient_payment_with_picks(
        &pack,
        &view
            .recipient()
            .search_request(&decks(&view), &[], 1, [201; 32]),
        view.view(),
        &[selected],
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..PaymentPlanningLimits::default()
        },
    )
    .unwrap();
    let plan = report.plan.unwrap();
    assert!(
        matches!(plan.decision.steps.as_slice(), [step] if matches!(&step.kind, SimulationActionKind::Pay(selection) if selection.sources.len() == 3))
    );
    assert_eq!(engine.state().canonical_hash(), before);
    assert_eq!(round_trip(&engine, PlayerId(1)), view);
}

#[test]
fn combat_payment_codec_rejects_invalid_subjects_and_previous_schema() {
    use vizier_protocol::vizier::recipient::v1 as recipient;
    let (pack, engine) = attack_payment();
    let view = round_trip(&engine, PlayerId(1));
    let bytes = encode_reference_graph(view.recipient().graph()).unwrap();
    let original = recipient::ReferenceGraph::decode(bytes.as_slice()).unwrap();
    assert_eq!(
        original.graph_schema,
        vizier_magic::SemanticReferenceGraph::SCHEMA_VERSION
    );
    let pending = original.pending_payment.as_ref().unwrap();
    assert_eq!((pending.subject, pending.subject_kind), (0, 8));
    let mut wrong_family = original.clone();
    wrong_family.pending_payment = None;
    wrong_family.pending_variables = Some(recipient::PendingVariables {
        entry_values: Vec::new(),
        effect_entry: false,
        entry_integers: Vec::new(),
        prior: Vec::new(),
        cast_face: None,
        subject: 0,
        subject_kind: 8,
        command_player: 1,
        decision_player: 1,
        variables: Vec::new(),
        announcement: pending.announcement.clone(),
        ability_ordinal: None,
        mana_ability: None,
    });
    assert!(decode_reference_graph(&wrong_family.encode_to_vec(), &pack).is_err());
    for corrupt in 0..10 {
        let mut message = original.clone();
        let pending = message.pending_payment.as_mut().unwrap();
        match corrupt {
            0 => message.graph_schema = 106,
            1 => pending.combat_declaration = None,
            2 => pending.subject = original.battlefield[0].handle,
            3 => pending.subject_kind = 99,
            4 => pending.ability_ordinal = Some(0),
            8 => pending.cast_face = Some(0),
            9 => message.graph_schema = 107,
            _ => {
                use recipient::pending_combat_declaration::Declaration;
                let Some(Declaration::Attack(attack)) = pending
                    .combat_declaration
                    .as_mut()
                    .unwrap()
                    .declaration
                    .as_mut()
                else {
                    panic!("attack");
                };
                match corrupt {
                    5 => attack.attackers[0] = 0,
                    6 => attack.attackers.resize(
                        vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES + 1,
                        attack.attackers[0],
                    ),
                    _ => {
                        attack.bands = vec![recipient::PendingAttackBand {
                            attackers: vec![
                                attack.attackers[0];
                                vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES + 1
                            ],
                        }];
                    }
                }
            }
        }
        assert!(
            decode_reference_graph(&message.encode_to_vec(), &pack).is_err(),
            "case {corrupt}"
        );
    }
}
