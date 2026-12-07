use super::*;
use crate::game::in_flight::InFlightSubject;
use crate::state::{DamageState, PermanentState};
use vizier_core::{CheckedI64, ObjectId};

const DROUGHT: &str = "00000000-0000-4000-8000-000000000901";
const BLACK_INSTANT: &str = "00000000-0000-4000-8000-000000000902";
const SWAMP: &str = "00000000-0000-4000-8000-000000000903";
const BLACK_SOURCE: &str = "00000000-0000-4000-8000-000000000904";
const BLACK_SEARCH: &str = "00000000-0000-4000-8000-000000000905";
const TAP_SOURCE: &str = "00000000-0000-4000-8000-000000000906";

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Drought","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay {W}{W}.\nSpells cost an additional \"Sacrifice a Swamp\" to cast for each black mana symbol in their mana costs.\nActivated abilities cost an additional \"Sacrifice a Swamp\" to activate for each black mana symbol in their activation costs.","colors":["W"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Black Instant","layout":"normal","mana_cost":"{B}{B}","type_line":"Instant","oracle_text":"Black Instant deals 1 damage to any target."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Swamp","layout":"normal","mana_cost":"","type_line":"Basic Land — Swamp","oracle_text":"({T}: Add {B}.)","produced_mana":["B"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000904","name":"Black Source","layout":"normal","mana_cost":"{0}","type_line":"Creature — Wizard","oracle_text":"{B}: This creature gets +1/+1 until end of turn.","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000905","name":"Black Creature Search","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, sacrifice a creature.\nSearch your library for a creature card, reveal it, put it into your hand, then shuffle.","colors":["B"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000906","name":"Tap Source","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
);

fn put_on_battlefield(engine: &mut MagicEngine, objects: &[ObjectId], player: PlayerId) {
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let timestamp = engine.state.next_timestamp;
    let requests = objects
        .iter()
        .copied()
        .map(|object| {
            crate::state::ZoneChangeRequest::move_to(
                object,
                engine.state.root_game,
                battlefield,
                crate::state::RegionPlacement::Top,
                ObjectRole::Permanent(PermanentState {
                    base_controller: player,
                    controlled_since: timestamp,
                    tapped: false,
                    tap_state_epoch: timestamp,
                    phased_out: false,
                    damage: DamageState {
                        marked: CheckedI64::ZERO,
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: timestamp,
                    last_declared_attacker_turn: None,
                }),
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).expect("battlefield setup");
    committed(&engine.commit(
        meta(engine, player, 1),
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
}

pub(super) fn drought_offers_one_swamp_for_each_black_spell_symbol() {
    let pack = CardPack::from_json_lines(CARDS).expect("Drought card pack");
    let drought = pack.id_for_oracle(DROUGHT).expect("Drought");
    let spell = pack.id_for_oracle(BLACK_INSTANT).expect("instant");
    let swamp = pack.id_for_oracle(SWAMP).expect("Swamp");
    let source = pack.id_for_oracle(BLACK_SOURCE).expect("source");
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"drought-cost-001"),
        [37; 32],
        pack,
        [
            (player, vec![drought, spell, swamp, swamp, swamp, source]),
            (PlayerId(2), vec![swamp; 6]),
        ],
        6,
    )
    .expect("engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&player)
        .expect("player")
        .unlimited_mana = true;

    let drought_object = object_in(&engine, Some(player), ZoneKind::Hand, DROUGHT);
    let source_object = object_in(&engine, Some(player), ZoneKind::Hand, BLACK_SOURCE);
    let swamps = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(swamp))
        .collect::<Vec<_>>();
    put_on_battlefield(
        &mut engine,
        &[
            drought_object,
            source_object,
            swamps[0],
            swamps[1],
            swamps[2],
        ],
        player,
    );

    let spell_object = object_in(&engine, Some(player), ZoneKind::Hand, BLACK_INSTANT);
    assert_eq!(
        engine.static_sacrifice_count(InFlightSubject::Cast(spell_object)),
        2,
        "Drought should add one Swamp sacrifice per black mana symbol"
    );
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, player, 2),
        MagicCommand::CastSpell {
            object: spell_object,
        },
    ) else {
        panic!("Drought should suspend for a target");
    };
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, player, 2),
        targets
            .choose_single(Target::Player(PlayerId(2)))
            .expect("target choice"),
    ) else {
        panic!("Drought should suspend for a Swamp sacrifice");
    };
    assert_eq!(payment.sacrifices.len(), 3);
    assert!(
        payment
            .sacrifices
            .iter()
            .all(|object| engine.card_definition(*object) == Some(swamp))
    );
    let first_sacrifice = payment.sacrifices[0];
    let payment = crate::game::test_support::stage(
        &mut engine,
        &crate::game::PaymentPart::Sacrifice(first_sacrifice),
    );
    assert_eq!(payment.sacrifices.len(), 2);
    let second_sacrifice = payment.sacrifices[0];
    let payment = crate::game::test_support::stage(
        &mut engine,
        &crate::game::PaymentPart::Sacrifice(second_sacrifice),
    );
    committed(&engine.submit(
        meta(&engine, player, 2),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));

    let source_object = object_in(&engine, None, ZoneKind::Battlefield, BLACK_SOURCE);
    let MagicOutcome::SuspendedPayment(activation_payment) = engine.submit(
        meta(&engine, player, 3),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: source_object,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("Drought should charge a Swamp for the activated ability");
    };
    assert_eq!(activation_payment.sacrifices.len(), 1);
    assert!(
        activation_payment
            .sacrifices
            .iter()
            .all(|object| engine.card_definition(*object) == Some(swamp))
    );
}

pub(super) fn drought_composes_with_a_printed_additional_cost() {
    let pack = CardPack::from_json_lines(CARDS).expect("Drought card pack");
    let drought = pack.id_for_oracle(DROUGHT).expect("Drought");
    let search = pack.id_for_oracle(BLACK_SEARCH).expect("search spell");
    let swamp = pack.id_for_oracle(SWAMP).expect("Swamp");
    let source = pack.id_for_oracle(BLACK_SOURCE).expect("creature");
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"drought-mixed-01"),
        [38; 32],
        pack,
        [
            (player, vec![drought, search, swamp, source]),
            (PlayerId(2), vec![swamp; 4]),
        ],
        4,
    )
    .expect("engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&player)
        .expect("player")
        .unlimited_mana = true;

    let drought_object = object_in(&engine, Some(player), ZoneKind::Hand, DROUGHT);
    let creature = object_in(&engine, Some(player), ZoneKind::Hand, BLACK_SOURCE);
    let swamp_object = object_in(&engine, Some(player), ZoneKind::Hand, SWAMP);
    put_on_battlefield(
        &mut engine,
        &[drought_object, creature, swamp_object],
        player,
    );

    let search_object = object_in(&engine, Some(player), ZoneKind::Hand, BLACK_SEARCH);
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, player, 2),
        MagicCommand::CastSpell {
            object: search_object,
        },
    ) else {
        panic!("printed creature sacrifice should be offered first");
    };
    assert_eq!(payment.sacrifices.len(), 1);
    let creature = payment.sacrifices[0];
    assert_eq!(engine.card_definition(creature), Some(source));

    let payment = crate::game::test_support::stage(
        &mut engine,
        &crate::game::PaymentPart::Sacrifice(creature),
    );
    assert_eq!(payment.sacrifices.len(), 1);
    let swamp_object = payment.sacrifices[0];
    assert_eq!(engine.card_definition(swamp_object), Some(swamp));

    let payment = crate::game::test_support::stage(
        &mut engine,
        &crate::game::PaymentPart::Sacrifice(swamp_object),
    );
    committed(&engine.submit(
        meta(&engine, player, 2),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    let _creature = object_in(&engine, Some(player), ZoneKind::Graveyard, BLACK_SOURCE);
    let _swamp = object_in(&engine, Some(player), ZoneKind::Graveyard, SWAMP);
}

pub(super) fn drought_leaves_zero_black_symbol_abilities_untaxed() {
    let pack = CardPack::from_json_lines(CARDS).expect("Drought card pack");
    let drought = pack.id_for_oracle(DROUGHT).expect("Drought");
    let source = pack.id_for_oracle(TAP_SOURCE).expect("tap source");
    let swamp = pack.id_for_oracle(SWAMP).expect("Swamp");
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"drought-zero-001"),
        [39; 32],
        pack,
        [
            (player, vec![drought, source, swamp]),
            (PlayerId(2), vec![drought, source, swamp]),
        ],
        3,
    )
    .expect("engine");
    let drought_object = object_in(&engine, Some(player), ZoneKind::Hand, DROUGHT);
    let source_object = object_in(&engine, Some(player), ZoneKind::Hand, TAP_SOURCE);
    put_on_battlefield(&mut engine, &[drought_object, source_object], player);
    let source_object = object_in(&engine, None, ZoneKind::Battlefield, TAP_SOURCE);

    assert_eq!(
        engine.static_sacrifice_count(InFlightSubject::ActivatedAbility(
            crate::AbilityActivation {
                source: source_object,
                ability_ordinal: 0,
            }
        )),
        0
    );
    committed(&engine.submit(
        meta(&engine, player, 2),
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: source_object,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
}
