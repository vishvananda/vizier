//! A payment spends floating mana only as the payer chooses, one mana at a
//! time, never by the order it entered the pool.

use super::*;
use crate::state::{ManaExpiry, ManaKind, ManaUnit, ObjectReference};

const GREEN_TWO: &str = "00000000-0000-4000-8000-0000000004a1";
const RED_ONE: &str = "00000000-0000-4000-8000-0000000004a2";
const SIGNET: &str = "00000000-0000-4000-8000-0000000004a3";
const FOREST: &str = "00000000-0000-4000-8000-0000000004a4";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-0000000004a1","name":"Green Two-Drop","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature","oracle_text":"","power":"2","toughness":"2","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-0000000004a2","name":"Red One-Drop","layout":"normal","mana_cost":"{R}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-0000000004a3","name":"Test Signet","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{1}, {T}: Add {G}{G}.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-0000000004a4","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","keywords":[]}"#,
);

const P1: PlayerId = PlayerId(1);

/// A game in the first player's main phase with every test card in hand
/// and `pool` floating, in that order.
fn floating(pool: &[(ManaKind, i64)]) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let hand = [GREEN_TWO, RED_ONE, SIGNET, FOREST]
        .map(|oracle| pack.id_for_oracle(oracle).expect("card"));
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([43; 16]),
        [43; 32],
        pack,
        [(P1, hand.to_vec()), (PlayerId(2), hand.to_vec())],
        hand.len(),
    )
    .expect("game");
    // Any live object will do as the mana's source: nothing here reads it.
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))[0];
    let player = engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&P1)
        .expect("player");
    player.mana = pool
        .iter()
        .map(|(kind, amount)| ManaUnit {
            kind: *kind,
            amount: (*amount).into(),
            source: ObjectReference::Live(source),
            produced_by: vizier_core::EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        })
        .collect();
    engine
}

/// Puts the first player's card `oracle` onto the battlefield untapped.
fn on_battlefield(engine: &mut MagicEngine, oracle: &str) -> ObjectId {
    let object = object_in(engine, Some(P1), ZoneKind::Hand, oracle);
    let timestamp = engine.state.next_timestamp;
    let batch = engine
        .zone_batch(&[crate::state::ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Battlefield, None),
            crate::state::RegionPlacement::Top,
            ObjectRole::Permanent(crate::state::PermanentState {
                base_controller: P1,
                controlled_since: crate::state::Timestamp(0),
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: crate::state::DamageState {
                    marked: 0.into(),
                    deathtouch_sources: vec![],
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
        )])
        .expect("zone batch");
    let permanent = batch.transitions[0].successors[0].object.id;
    committed(&engine.commit(
        meta(engine, P1, 90),
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    permanent
}

/// Activates the Signet's mana ability and returns the payment it opens.
fn activate_signet(
    engine: &mut MagicEngine,
    signet: ObjectId,
) -> crate::PendingManaPaymentDecision {
    let outcome = engine.submit(
        meta(engine, P1, 2),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: signet,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("a mana ability's own cost is asked for: {outcome:?}");
    };
    payment
}

fn pool(engine: &MagicEngine) -> Vec<(ManaKind, i64)> {
    engine
        .player(P1)
        .expect("player")
        .mana
        .iter()
        .map(|unit| (unit.kind, unit.amount.get()))
        .collect()
}

/// Casts the creature and returns the payment it opens.
fn cast(engine: &mut MagicEngine, oracle: &str) -> crate::PendingManaPaymentDecision {
    let object = object_in(engine, Some(P1), ZoneKind::Hand, oracle);
    let outcome = engine.submit(meta(engine, P1, 1), MagicCommand::CastSpell { object });
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("a cost floating mana could pay still asks: {outcome:?}");
    };
    payment
}

fn choose(engine: &mut MagicEngine, choice: ManaPaymentChoice) -> MagicOutcome {
    let payment = engine.pending_payment().expect("payment");
    let resume = engine.in_flight.as_ref().expect("payment in flight").meta;
    engine.submit(
        resume,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice,
        },
    )
}

/// A payment of floating mana alone: `floating` names one pool index per
/// mana.
fn spend(floating: &[u32]) -> ManaPaymentChoice {
    ManaPaymentChoice::Pay(crate::PaymentSelection {
        floating: floating.to_vec(),
        ..crate::PaymentSelection::default()
    })
}

#[test]
fn floating_mana_pays_only_once_chosen() {
    let mut engine = floating(&[(ManaKind::Red, 1)]);
    cast(&mut engine, RED_ONE);
    assert_eq!(
        choose(&mut engine, spend(&[])),
        MagicOutcome::Rejected(CommandRejection::CannotPay),
        "unchosen floating mana pays nothing"
    );
    assert_eq!(engine.choosable_floating(), [0]);
    committed(&choose(&mut engine, spend(&[0])));
    assert!(pool(&engine).is_empty());
}

#[test]
fn a_generic_cost_takes_the_floating_mana_chosen_whatever_entered_first() {
    // Red entered the pool first. Choosing the second green for the
    // generic part keeps the red for the red creature.
    let mut engine = floating(&[
        (ManaKind::Red, 1),
        (ManaKind::Green, 1),
        (ManaKind::Green, 1),
    ]);
    cast(&mut engine, GREEN_TWO);
    committed(&choose(&mut engine, spend(&[1, 2])));
    assert_eq!(pool(&engine), [(ManaKind::Red, 1)]);
}

#[test]
fn one_floating_unit_splits_by_what_the_payer_chooses() {
    // Three green from one ability are one unit; the payer takes two of
    // them and the third floats on.
    let mut engine = floating(&[(ManaKind::Green, 3)]);
    cast(&mut engine, GREEN_TWO);
    assert_eq!(
        choose(&mut engine, spend(&[0, 0, 0])),
        MagicOutcome::Rejected(CommandRejection::CannotPay),
        "mana the cost has no use for cannot be chosen"
    );
    committed(&choose(&mut engine, spend(&[0, 0])));
    assert_eq!(pool(&engine), [(ManaKind::Green, 1)]);
}

#[test]
fn auto_pay_takes_colorless_for_a_generic_cost_before_a_color() {
    // Red is first in the pool, but auto-pay chooses by what the mana is:
    // green for green, colorless for the generic part, and the red stays.
    let mut engine = floating(&[
        (ManaKind::Red, 1),
        (ManaKind::Colorless, 1),
        (ManaKind::Green, 1),
    ]);
    cast(&mut engine, GREEN_TWO);
    committed(&choose(&mut engine, ManaPaymentChoice::auto_pay()));
    assert_eq!(pool(&engine), [(ManaKind::Red, 1)]);
}

#[test]
fn a_refused_payment_leaves_the_prompt_as_it_was() {
    let mut engine = floating(&[(ManaKind::Green, 3)]);
    cast(&mut engine, GREEN_TWO);
    let before = engine.pending_payment();
    assert_eq!(
        choose(&mut engine, spend(&[0])),
        MagicOutcome::Rejected(CommandRejection::CannotPay),
        "one green does not pay {{1}}{{G}}"
    );
    assert_eq!(engine.pending_payment(), before);
    assert!(
        engine
            .in_flight
            .as_ref()
            .expect("payment")
            .spent_floating
            .is_empty()
    );
    assert_eq!(pool(&engine), [(ManaKind::Green, 3)]);
}

#[test]
fn auto_pay_chooses_floating_mana_that_fuels_a_converter() {
    let mut engine = floating(&[(ManaKind::Red, 1), (ManaKind::Black, 2)]);
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let signet = on_battlefield(&mut engine, SIGNET);
    cast(&mut engine, GREEN_TWO);
    let before = engine.serialization_record();
    committed(&choose(&mut engine, ManaPaymentChoice::auto_pay()));
    // Auto-pay spends floating mana first: black covers the generic spell
    // cost, red fuels the converter, and one produced green pays {G}.
    assert_eq!(pool(&engine), [(ManaKind::Black, 1), (ManaKind::Green, 1)]);
    assert!(matches!(
        &engine.state.objects().get(signet).expect("Signet").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
    let mut restored = MagicEngine::from_serialization_record(engine.pack.clone(), before)
        .expect("converter payment checkpoint");
    committed(&choose(&mut restored, ManaPaymentChoice::auto_pay()));
    assert_eq!(restored.state, engine.state);
}

#[test]
fn a_mana_abilitys_own_cost_takes_the_floating_mana_chosen() {
    // Colorless is the least flexible mana and auto-pay would take it; the
    // payer chooses the red for the Signet's {1} instead.
    let mut engine = floating(&[(ManaKind::Red, 1), (ManaKind::Colorless, 1)]);
    let signet = on_battlefield(&mut engine, SIGNET);
    activate_signet(&mut engine, signet);
    assert_eq!(
        choose(&mut engine, spend(&[])),
        MagicOutcome::Rejected(CommandRejection::CannotPay),
        "unchosen floating mana pays nothing"
    );
    committed(&choose(&mut engine, spend(&[0])));
    assert_eq!(
        pool(&engine),
        [(ManaKind::Colorless, 1), (ManaKind::Green, 2)]
    );
}

#[test]
fn a_mana_abilitys_own_cost_can_be_paid_by_tapping_a_source() {
    // The floating colorless stays; the Forest pays the Signet's {1}.
    let mut engine = floating(&[(ManaKind::Colorless, 1)]);
    let signet = on_battlefield(&mut engine, SIGNET);
    let forest = on_battlefield(&mut engine, FOREST);
    let payment = activate_signet(&mut engine, signet);
    assert!(
        payment.sources.iter().all(|source| source.source != signet),
        "the Signet taps to pay and cannot pay its own cost"
    );
    let source = *payment
        .sources
        .iter()
        .find(|source| source.source == forest)
        .expect("the Forest is offered");
    committed(&choose(
        &mut engine,
        ManaPaymentChoice::Pay(crate::PaymentSelection {
            sources: vec![source],
            ..crate::PaymentSelection::default()
        }),
    ));
    assert_eq!(
        pool(&engine),
        [(ManaKind::Colorless, 1), (ManaKind::Green, 2)]
    );
}
