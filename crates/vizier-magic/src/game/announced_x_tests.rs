//! X is announced for the cost that is paid: an exile cost beside a fixed
//! mana cost, the Adventure face, or the second half of a split card (rules
//! 107.3a, 601.2b, 709.3 and 715.3).
use super::test_support::{
    Driver, assert_recipient_roots, engine_with_card_source, move_to_zone, object_in,
};
use super::tests::instance_isolation::move_card;
use super::{MagicCommand, MagicEngine, MagicOutcome, PendingVariableDecision};
use crate::state::{
    ManaExpiry, ManaKind, ManaUnit, ModeId, ObjectReference, ObjectRole, VariableId, ZoneKind,
};
use vizier_core::{CheckedI64, EventSeq, MatchId, ObjectId, PlayerId};

const PYRE: &str = "00000000-0000-4000-8000-000000000973";
const ELF: &str = "00000000-0000-4000-8000-000000000974";
const HOST: &str = "00000000-0000-4000-8000-000000000975";
const HALVES: &str = "00000000-0000-4000-8000-000000000976";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000973","name":"Generic Pyre","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, exile X cards from your graveyard.\nYou gain X life.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000000974","name":"Generic Elf","layout":"normal","mana_cost":"{G}","type_line":"Creature — Elf","oracle_text":"","keywords":[],"power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000975","name":"Generic Host // Generic Party","layout":"adventure","card_faces":[{"name":"Generic Host","mana_cost":"{1}{W}","type_line":"Creature — Human","oracle_text":"","power":"2","toughness":"2"},{"name":"Generic Party","mana_cost":"{X}","type_line":"Sorcery — Adventure","oracle_text":"You gain X life."}],"keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-000000000976","name":"Generic Cut // Generic Ribbons","layout":"split","card_faces":[{"name":"Generic Cut","mana_cost":"{1}","type_line":"Sorcery","oracle_text":"You gain 1 life."},{"name":"Generic Ribbons","mana_cost":"{X}","type_line":"Sorcery","oracle_text":"You gain X life."}],"keywords":[]}"#;

fn fixture(name: &[u8; 16], card: &str) -> (MagicEngine, Driver, PlayerId, ObjectId) {
    let deck = [card, ELF, card, ELF, card, ELF, card, ELF];
    let mut engine = engine_with_card_source(MatchId(*name), CARDS, &deck, &deck);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = engine.priority_holder().expect("priority");
    let object = object_in(&engine, Some(player), ZoneKind::Hand, card);
    (engine, driver, player, object)
}

fn float(engine: &mut MagicEngine, player: PlayerId, source: ObjectId) {
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&player)
        .expect("player")
        .mana = vec![ManaUnit {
        kind: ManaKind::Colorless,
        amount: CheckedI64::new(2),
        source: ObjectReference::Live(source),
        produced_by: EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: ManaExpiry::Step,
    }];
}

fn cast_to_variables(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    object: ObjectId,
) -> PendingVariableDecision {
    let meta = driver.meta(engine, player);
    let mut outcome = engine.submit(meta, MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedModes(modes) = &outcome {
        let meta = driver.meta(engine, player);
        outcome = engine.submit(
            meta,
            MagicCommand::ChooseModes {
                decision_id: modes.id,
                decision_revision: modes.expected_revision,
                modes: vec![ModeId(2)],
            },
        );
    }
    let MagicOutcome::SuspendedVariables(variables) = outcome else {
        panic!("variable decision: {outcome:?}");
    };
    variables
}

fn maximum(variables: &PendingVariableDecision) -> CheckedI64 {
    let [variable] = variables.variables.as_slice() else {
        panic!("one variable");
    };
    assert_eq!(variable.id, VariableId(0));
    assert_eq!(variable.minimum, CheckedI64::ZERO);
    variable.maximum
}

#[test]
fn x_from_an_exile_cost_is_announced_up_to_the_cards_in_the_graveyard() {
    let (mut engine, mut driver, player, pyre) = fixture(b"announced-x-pyre", PYRE);
    let elf = object_in(&engine, Some(player), ZoneKind::Hand, ELF);
    move_to_zone(
        &mut engine,
        elf,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    let graveyard = engine.location(ZoneKind::Graveyard, Some(player));
    assert_eq!(engine.objects_in(graveyard).len(), 1);
    let variables = cast_to_variables(&mut engine, &mut driver, player, pyre);
    assert_eq!(maximum(&variables), CheckedI64::new(1));
    assert_recipient_roots(&engine);
}

#[test]
fn x_of_an_adventure_face_and_of_a_second_half_is_announced_and_rebuilt() {
    for (name, card) in [(b"announced-x-part", HOST), (b"announced-x-half", HALVES)] {
        let (mut engine, mut driver, player, object) = fixture(name, card);
        let source = object_in(&engine, Some(player), ZoneKind::Hand, ELF);
        let source = move_card(&mut engine, source, ZoneKind::Battlefield);
        float(&mut engine, player, source);
        let variables = cast_to_variables(&mut engine, &mut driver, player, object);
        assert_eq!(maximum(&variables), CheckedI64::new(2));
        assert_recipient_roots(&engine);
        let meta = driver.meta(&engine, player);
        let outcome = engine.submit(
            meta,
            MagicCommand::ChooseVariables {
                decision_id: variables.id,
                decision_revision: variables.expected_revision,
                variables: vec![crate::VariableSelection {
                    variable: VariableId(0),
                    value: 2_i64.into(),
                }],
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::SuspendedPayment(_)),
            "{outcome:?}"
        );
        assert_recipient_roots(&engine);
    }
}
