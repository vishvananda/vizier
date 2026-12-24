use super::stage_continuation_tests::{advance_until, answer_after_restore, pass_priority};
use super::*;
use crate::state::{EvaluationRequest, SourceChoiceInstruction};

const JADE_MONOLITH: &str = "1e105ab7-fb10-4cfd-ac2f-5e11488cf1b0";
const FORCEFIELD: &str = "bd6823fb-a696-4e6d-9c5e-3b55dfe03730";
const SURVIVOR: &str = "00000000-0000-4000-8000-000000009902";
const MANA_WELL: &str = "00000000-0000-4000-8000-000000009903";
const CHOSEN_SOURCE_CARDS: &str = r#"{"oracle_id":"1e105ab7-fb10-4cfd-ac2f-5e11488cf1b0","name":"Jade Monolith","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{1}: The next time a source of your choice would deal damage to target creature this turn, that source deals that damage to you instead."}
{"oracle_id":"bd6823fb-a696-4e6d-9c5e-3b55dfe03730","name":"Forcefield","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{1}: The next time an unblocked creature of your choice would deal combat damage to you this turn, prevent all but 1 of that damage."}
{"oracle_id":"00000000-0000-4000-8000-000000009902","name":"Generic Surviving Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"4","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009903","name":"Generic Mana Well","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}{C}{C}."}
{"oracle_id":"00000000-0000-4000-8000-000000000061","name":"Checkpoint Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: This artifact deals 1 damage to any target."}"#;

const ANTE_BIRD: &str = "00000000-0000-4000-8000-000000009911";
const ANTE_BIRD_CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009911","name":"Checkpoint Ante Bird","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\n{T}: Ante this artifact. If you do, put all other cards you own from the ante into your graveyard, then draw a card."}"#;

/// Commits a pending mana payment from the pool; the bound turns a stuck
/// payment into a failure.
fn commit_payment(
    engine: &mut MagicEngine,
    player: PlayerId,
    command: u64,
    mut outcome: MagicOutcome,
) -> MagicOutcome {
    for _ in 0..2 {
        let MagicOutcome::SuspendedPayment(payment) = &outcome else {
            break;
        };
        let commit = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        };
        outcome = engine.submit(player_meta(engine, player, command), commit);
    }
    outcome
}

fn tap_for_mana(engine: &mut MagicEngine, next: &mut u64, player: PlayerId, source: ObjectId) {
    commit_test_command(
        engine,
        next,
        player,
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
}

/// Casts a spell, pays from the pool if asked, and lets both players pass.
fn cast_and_resolve(engine: &mut MagicEngine, next: &mut u64, player: PlayerId, object: ObjectId) {
    let outcome = engine.submit(
        player_meta(engine, player, *next),
        MagicCommand::CastSpell { object },
    );
    let outcome = commit_payment(engine, player, *next, outcome);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    *next += 1;
    pass_priority(engine, next, 2);
}

/// Activates the first ability, optionally targeting, and pays from the pool.
fn activate(
    engine: &mut MagicEngine,
    next: &mut u64,
    player: PlayerId,
    source: ObjectId,
    target: Option<Target>,
) {
    let command = MagicCommand::ActivateAbility {
        activation: crate::AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let mut outcome = engine.submit(player_meta(engine, player, *next), command);
    if let Some(target) = target {
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("activation target: {outcome:?}");
        };
        let answer = targets.choose_single(target).expect("legal target");
        outcome = engine.submit(player_meta(engine, player, *next), answer);
    }
    let outcome = commit_payment(engine, player, *next, outcome);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    *next += 1;
}

fn pending_source_choice(engine: &MagicEngine) -> Option<SourceChoiceInstruction> {
    let in_flight = engine.serialization_record().in_flight?;
    match in_flight.evaluation?.requests.front()? {
        EvaluationRequest::SourceChoice(choice) => Some(*choice),
        _ => None,
    }
}

#[test]
fn redirection_source_choice_resumes_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(CHOSEN_SOURCE_CARDS).expect("chosen-source pack");
    let monolith = pack.id_for_oracle(JADE_MONOLITH).expect("jade monolith");
    let survivor = pack.id_for_oracle(SURVIVOR).expect("survivor");
    let well = pack.id_for_oracle(MANA_WELL).expect("mana well");
    let device = pack.id_for_oracle(PINGER).expect("device");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut first = vec![survivor; 5];
    first.extend([device, well, well, monolith, survivor]);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [53; 32],
        pack.clone(),
        [(p1, first), (p2, vec![survivor; 8])],
        5,
    )
    .expect("engine");
    let mut next = 1;
    for definition in [survivor, device, well, well] {
        let card = object(&engine, definition, ZoneKind::Hand);
        cast_and_resolve(&mut engine, &mut next, p1, card);
    }
    let wells: Vec<_> = engine
        .state()
        .objects()
        .iter()
        .filter(|(_, value)| {
            value
                .representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)
                == Some(well)
        })
        .map(|(id, _)| id)
        .collect();
    for source in wells {
        tap_for_mana(&mut engine, &mut next, p1, source);
    }
    let card = object(&engine, monolith, ZoneKind::Hand);
    cast_and_resolve(&mut engine, &mut next, p1, card);
    let creature = object(&engine, survivor, ZoneKind::Battlefield);
    let source = object(&engine, monolith, ZoneKind::Battlefield);
    activate(
        &mut engine,
        &mut next,
        p1,
        source,
        Some(Target::Object(creature)),
    );
    pass_priority(&mut engine, &mut next, 1);
    // Resolution commits its start, then suspends for the ability's controller.
    commit_test_command(&mut engine, &mut next, p2, MagicCommand::PassPriority);
    let decision = engine
        .pending_object_choice_decision()
        .expect("chosen-source decision");
    assert!(matches!(
        pending_source_choice(&engine),
        Some(SourceChoiceInstruction::Bind(
            crate::state::ChosenSourceFilter::Any
        ))
    ));

    let pinger = object(&engine, device, ZoneKind::Battlefield);
    let answer = decision.choose(pinger).expect("device is a legal source");
    let (outcome, mut restored) = answer_after_restore(&mut engine, pack, decision.player, answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");

    // The chosen device's damage to the creature is redirected identically.
    let mut restored_next = next;
    for (engine, next) in [
        (&mut engine, &mut next),
        (&mut restored, &mut restored_next),
    ] {
        activate(engine, next, p1, pinger, Some(Target::Object(creature)));
        pass_priority(engine, next, 2);
    }
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
}

#[test]
fn unblocked_combat_source_choice_resumes_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(CHOSEN_SOURCE_CARDS).expect("chosen-source pack");
    let forcefield = pack.id_for_oracle(FORCEFIELD).expect("forcefield");
    let survivor = pack.id_for_oracle(SURVIVOR).expect("survivor");
    let well = pack.id_for_oracle(MANA_WELL).expect("mana well");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut first = vec![survivor; 7];
    first.extend([well, well, forcefield]);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [59; 32],
        pack.clone(),
        [(p1, first), (p2, vec![survivor; 10])],
        3,
    )
    .expect("engine");
    let mut next = 1;
    for _ in 0..2 {
        let card = object(&engine, well, ZoneKind::Hand);
        cast_and_resolve(&mut engine, &mut next, p1, card);
    }
    let reserved = object(&engine, well, ZoneKind::Battlefield);
    let spent = engine
        .state()
        .objects()
        .iter()
        .find(|(id, value)| {
            *id != reserved
                && value
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    == Some(well)
        })
        .map(|(id, _)| id)
        .expect("second well");
    tap_for_mana(&mut engine, &mut next, p1, spent);
    let card = object(&engine, forcefield, ZoneKind::Hand);
    cast_and_resolve(&mut engine, &mut next, p1, card);

    let second_turn = engine.project(p1).turn.ordinal + 1;
    advance_until(&mut engine, &mut next, 2, |turn, holder| {
        turn.ordinal == second_turn && turn.step.is_none() && holder == Some(p2)
    });
    let card = object(&engine, survivor, ZoneKind::Hand);
    cast_and_resolve(&mut engine, &mut next, p2, card);
    let attacker = object(&engine, survivor, ZoneKind::Battlefield);
    let attack_turn = second_turn + 2;
    advance_until(&mut engine, &mut next, 2, |turn, holder| {
        turn.ordinal == attack_turn
            && turn.step == Some(StepKind::DeclareAttackers)
            && holder.is_none()
    });
    commit_test_command(
        &mut engine,
        &mut next,
        p2,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: p1,
            bands: Vec::new(),
        },
    );
    advance_until(&mut engine, &mut next, 2, |turn, holder| {
        turn.step == Some(StepKind::DeclareBlockers) && holder == Some(p1)
    });
    tap_for_mana(&mut engine, &mut next, p1, reserved);
    let source = object(&engine, forcefield, ZoneKind::Battlefield);
    activate(&mut engine, &mut next, p1, source, None);
    pass_priority(&mut engine, &mut next, 1);
    // Resolution commits its start, then suspends for the ability's controller.
    commit_test_command(&mut engine, &mut next, p2, MagicCommand::PassPriority);
    let decision = engine
        .pending_object_choice_decision()
        .expect("unblocked-creature decision");
    assert_eq!(
        pending_source_choice(&engine),
        Some(SourceChoiceInstruction::UnblockedCombat { unprevented: 1 })
    );

    let answer = decision.choose(attacker).expect("unblocked attacker");
    let (outcome, mut restored) = answer_after_restore(&mut engine, pack, decision.player, answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");

    // Combat damage applies the shield identically in both engines.
    let mut restored_next = next;
    pass_priority(&mut engine, &mut next, 2);
    pass_priority(&mut restored, &mut restored_next, 2);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
}

fn count_in(engine: &MagicEngine, zone: ZoneKind) -> usize {
    let state = engine.state();
    state
        .objects()
        .iter()
        .filter(|(_, value)| {
            state
                .root_instance()
                .regions
                .get(value.location.region)
                .is_some_and(|region| region.kind == zone)
        })
        .count()
}

/// Only the ante template lowers to a zone-move-then block, and it needs no
/// resumable interpreter action, so it resolves in one step even with a
/// one-iteration budget. Content that routes such a block through the
/// resumable interpreter must add a byte continuation here instead.
#[test]
fn ante_zone_move_then_resolves_without_persisting_a_group() {
    let pack = CardPack::from_json_lines(ANTE_BIRD_CARD).expect("ante pack");
    let bird = pack.id_for_oracle(ANTE_BIRD).expect("ante bird");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = MagicEngine::new_shuffled_ante_match(
        MatchId([6; 16]),
        [61; 32],
        pack.clone(),
        [(p1, vec![bird; 10]), (p2, vec![bird; 10])],
        3,
    )
    .expect("ante match");
    let mut next = 1;
    for player in [p1, p2] {
        commit_test_command(
            &mut engine,
            &mut next,
            player,
            MagicCommand::KeepOpeningHand,
        );
    }
    advance_until(&mut engine, &mut next, 2, |turn, holder| {
        turn.phase == crate::state::PhaseKind::PrecombatMain
            && turn.step.is_none()
            && holder == Some(p1)
    });
    let card = object(&engine, bird, ZoneKind::Hand);
    cast_and_resolve(&mut engine, &mut next, p1, card);
    let source = object(&engine, bird, ZoneKind::Battlefield);
    // The deck restriction precedes the tap ability, so look up its ordinal.
    let ability_ordinal = pack.activated_ability_definitions(bird)[0].ordinal;
    commit_test_command(
        &mut engine,
        &mut next,
        p1,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal,
            },
        },
    );
    pass_priority(&mut engine, &mut next, 1);
    let graveyard_before = count_in(&engine, ZoneKind::Graveyard);

    engine.set_work_budget(1).expect("one iteration per slice");
    let outcome = engine
        .submit_tracked(player_meta(&engine, p2, next), MagicCommand::PassPriority)
        .outcome;
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let record = engine.serialization_record();
    assert!(record.boundary_work.is_none() && record.in_flight.is_none());
    // The deferred block ran: the source is anted and the old ante card is gone.
    assert!(count_in(&engine, ZoneKind::Graveyard) > graveyard_before);
}
