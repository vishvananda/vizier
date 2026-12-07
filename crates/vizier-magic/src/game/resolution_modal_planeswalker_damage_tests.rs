use crate::game::test_support::{Driver, engine_with_card_source_and_opening};
use crate::state::{MagicEventKind, ModeId, RuleTag, RulesSource, TargetRef, ZoneKind};
use crate::{CommandOrigin, MagicCommand, MagicOutcome, Target};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

const SPELL: &str = "00000000-0000-4000-8000-000000004721";
const WALKER: &str = "00000000-0000-4000-8000-000000004722";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000004721","name":"Thunderbolt","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose one —\n• Thunderbolt deals 3 damage to target player or planeswalker.\n• Thunderbolt deals 4 damage to target creature with flying."}
{"oracle_id":"00000000-0000-4000-8000-000000004722","name":"Generic Planeswalker","layout":"normal","mana_cost":"{0}","type_line":"Planeswalker","loyalty":"8","oracle_text":"{0}: You gain 1 life."}"#;

pub(in crate::game) fn thunderbolt_modal_damage_reduces_planeswalker_loyalty() {
    let a = PlayerId(1);
    let b = PlayerId(2);
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"modal-walker-001"),
        CARDS,
        &[SPELL, WALKER],
        &[SPELL, WALKER],
        2,
    );
    let spell = card_in(&engine, Some(a), ZoneKind::Hand, SPELL).expect("spell in A's hand");
    let walker_card =
        card_in(&engine, Some(b), ZoneKind::Hand, WALKER).expect("planeswalker in B's hand");
    let request = crate::game::zone_move::plan_with_tapped(
        engine.rules_query(),
        &TargetRef::Object(walker_card),
        engine.location(ZoneKind::Battlefield, None),
        b,
        false,
    )
    .expect("planeswalker entry plan")
    .expect("planeswalker entry request");
    let batch = engine
        .zone_batch(&[request])
        .expect("planeswalker entry batch");
    let outcome = engine.commit(
        crate::game::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1_001),
            actor: ActorId(1),
            player: a,
            base_revision: engine.state.revision,
            origin: CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(91_001)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let walker = card_in(&engine, None, ZoneKind::Battlefield, WALKER).unwrap_or_else(|| {
        let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        panic!(
            "planeswalker on battlefield; objects: {:?}",
            battlefield
                .iter()
                .map(|object| (object, engine.card_definition(*object)))
                .collect::<Vec<_>>()
        );
    });
    let mut driver = Driver::new();

    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        a,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    ) else {
        panic!("mode choice required");
    };
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        a,
        modes.choose_modes(vec![ModeId(1)]).unwrap(),
        String::new(),
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("planeswalker target choice required: {outcome:?}");
    };
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        targets.choose_single(Target::Object(walker)).unwrap(),
    );
    driver.resolve(&mut engine);

    assert_eq!(
        engine
            .state
            .objects()
            .get(walker)
            .and_then(|object| object.counters.get(&crate::state::LOYALTY_COUNTER))
            .map(|loyalty| loyalty.get()),
        Some(5),
    );
}

fn card_in(
    engine: &crate::MagicEngine,
    player: Option<PlayerId>,
    zone: ZoneKind,
    oracle: &str,
) -> Option<vizier_core::ObjectId> {
    let definition = engine.pack.id_for_oracle(oracle)?;
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
}
