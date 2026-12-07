use super::super::{decode_checkpoint_bytes, encode_checkpoint_bytes};
use super::{object, player_meta};
use crate::state::{DecisionValue, ZoneKind};
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000097001","name":"Name Examiner","layout":"normal","type_line":"Artifact","mana_cost":"{0}","oracle_text":"{0}, {T}: Target player chooses a card name, then reveals the top card of their library. If that card has the chosen name, that player puts it into their hand. Otherwise, they put it into their graveyard and this artifact deals 2 damage to them."}
{"oracle_id":"00000000-0000-4000-8000-000000097002","name":"Known Card","layout":"normal","type_line":"Creature","power":"1","toughness":"1","mana_cost":"{0}","oracle_text":""}"#;

fn pass(engine: &mut MagicEngine, command: &mut u64) -> MagicOutcome {
    let player = engine.project(A).priority.holder.expect("priority");
    *command += 1;
    engine.submit(
        player_meta(engine, player, *command),
        MagicCommand::PassPriority,
    )
}

fn pending(empty_library: bool) -> (MagicEngine, CardPack, crate::PendingValueDecision) {
    let pack = CardPack::from_json_lines(CARDS).expect("typed name program");
    let examiner = pack.id_for_name("Name Examiner").unwrap();
    let known = pack.id_for_name("Known Card").unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [32; 32],
        pack.clone(),
        [
            (A, vec![known, examiner]),
            (B, vec![known; if empty_library { 1 } else { 2 }]),
        ],
        1,
    )
    .unwrap();
    let source = object(&engine, examiner, ZoneKind::Hand);
    let mut command = 1;
    assert!(matches!(
        engine.submit(
            player_meta(&engine, A, command),
            MagicCommand::CastSpell { object: source }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut engine, &mut command),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut engine, &mut command),
        MagicOutcome::Committed(_)
    ));
    let source = object(&engine, examiner, ZoneKind::Battlefield);
    command += 1;
    let outcome = engine.submit(
        player_meta(&engine, A, command),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("targets: {outcome:?}")
    };
    let mut outcome = engine.submit(
        player_meta(&engine, A, command),
        targets.choose_single(Target::Player(B)).unwrap(),
    );
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        outcome = engine.submit(
            player_meta(&engine, A, command),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection::default()),
            },
        );
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(matches!(
        pass(&mut engine, &mut command),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut engine, &mut command);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "{outcome:?}"
    );
    let pending = engine.pending_value_decision().expect("name decision");
    (engine, pack, pending)
}

#[test]
fn card_name_choice_restores_resumes_and_handles_empty_library() {
    super::creature_type_bonus_tests::chosen_type_choice_checkpoint_preserves_domain_authority_and_resumes_bonus();
    crate::wire::decision_value::tests::creature_type_values_round_trip_without_losing_their_domain(
    );
    for (empty, name, expected_life) in [
        (false, "Known Card", 20),
        (false, "Name Examiner", 18),
        (true, "Known Card", 20),
    ] {
        let (mut engine, pack, pending) = pending(empty);
        assert_eq!(pending.player, B);
        assert!(engine.project(A).value_choice.is_none());
        assert!(engine.project(B).value_choice.is_some());
        let mut restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone())
            .expect("pending scalar checkpoint");
        let answer = MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: DecisionValue::CardName(
                pack.catalog().registries.card_names.id_for(name).unwrap(),
            ),
        };
        let command = engine.pending_command_id().unwrap().0;
        assert!(matches!(
            engine.submit(player_meta(&engine, A, command), answer.clone()),
            MagicOutcome::Rejected(_)
        ));
        let meta = player_meta(&engine, B, command);
        let outcome = engine.submit(meta, answer.clone());
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert_eq!(restored.submit(meta, answer.clone()), outcome);
        assert_eq!(restored.submit(meta, answer), outcome);
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        assert_eq!(
            engine.state().root_instance().players[&B].life.get(),
            expected_life
        );
        let destination = if name == "Known Card" {
            ZoneKind::Hand
        } else {
            ZoneKind::Graveyard
        };
        let known = pack.id_for_name("Known Card").unwrap();
        let count = engine
            .state()
            .objects()
            .iter()
            .filter(|(_, value)| {
                engine
                    .state()
                    .root_instance()
                    .regions
                    .get(value.location.region)
                    .unwrap()
                    .scope
                    == crate::state::RegionScope::Player(B)
                    && value
                        .representation
                        .card_like()
                        .and_then(crate::state::CardLikeRepresentation::card_definition)
                        == Some(known)
                    && engine
                        .state()
                        .root_instance()
                        .regions
                        .get(value.location.region)
                        .unwrap()
                        .kind
                        == destination
            })
            .count();
        assert_eq!(
            count,
            if empty || destination == ZoneKind::Graveyard {
                1
            } else {
                2
            }
        );
    }
}
