//! Fixed energy as a mandatory spell cost uses the same atomic payment owner.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{RuleTag, RulesSource, TargetRef, ZoneKind};
use crate::{MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, ObjectId, PlayerId};

const SPELL: &str = "00000000-0000-4000-8000-00000000e701";
const DRAW: &str = "00000000-0000-4000-8000-00000000e702";
const PLAYER: PlayerId = PlayerId(1);

fn game(amount: i64, seed: u8) -> (MagicEngine, Driver, ObjectId) {
    let spell = serde_json::json!({"oracle_id":SPELL,"name":"Energy Cost Probe","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, pay {E}{E}.\nDraw a card.","keywords":[]});
    let draw = serde_json::json!({"oracle_id":DRAW,"name":"Draw Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":"","keywords":[]});
    let pack = node_fixture_pack(&format!("{spell}\n{draw}"));
    let cards = [(SPELL, ZoneKind::Hand), (DRAW, ZoneKind::Library)]
        .into_iter()
        .map(|(id, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner: PLAYER,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let mut events = Vec::new();
    super::source_counter::change_target(
        &engine,
        &TargetRef::Player(PLAYER),
        vizier_content_magic::CounterKind::Energy.runtime_tag(),
        amount,
        &mut events,
    )
    .unwrap();
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, PLAYER),
            RulesSource::Rule(RuleTag(999)),
            events
        ),
        MagicOutcome::Committed(_)
    ));
    driver.next_command += 1;
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    (engine, driver, object)
}

fn energy(engine: &MagicEngine) -> i64 {
    engine
        .player(PLAYER)
        .unwrap()
        .counters
        .get(&super::counter_kind::ENERGY_COUNTER)
        .map_or(0, |value| value.get())
}

#[test]
fn fixed_energy_additional_cast_cost_is_atomic_and_restores() {
    let (mut short, mut driver, spell) = game(1, 0xb5);
    let before = short.state().canonical_hash();
    let first = driver.submit(
        &mut short,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let outcome = match first {
        MagicOutcome::SuspendedPayment(decision) => driver.submit(
            &mut short,
            PLAYER,
            MagicCommand::ChoosePayment {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
            String::new(),
        ),
        other => other,
    };
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    assert_eq!(short.state().canonical_hash(), before);
    assert_eq!(energy(&short), 1);
    assert_eq!(
        short.objects_in(short.location(ZoneKind::Hand, Some(PLAYER))),
        &[spell]
    );
    assert_recipient_roots(&short);

    let (mut engine, mut driver, spell) = game(3, 0xb6);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: spell },
    );
    assert_eq!(energy(&engine), 1);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
            .len(),
        1
    );
    assert_eq!(energy(&engine), 1);
    assert_recipient_roots(&engine);
}
