use super::snow_mana::{A, B, Witness};
use super::*;
use crate::BlockAssignment;
use crate::state::{DamageState, PermanentState, Timestamp};

#[path = "ice_exile_integration_tests.rs"]
mod exile;

const SHYFT: &str = r#"{"oracle_id":"40c3007a-be6c-4400-9139-12b9ca098ac4","name":"Shyft","layout":"normal","mana_cost":"{4}{U}","type_line":"Creature — Shapeshifter","oracle_text":"At the beginning of your upkeep, you may have this creature become the color or colors of your choice. (This effect lasts indefinitely.)","power":"4","toughness":"2","collector_number":"96"}"#;

fn witness() -> Witness {
    witness_with_cards(&[])
}

fn witness_with_cards(additional: &[&str]) -> Witness {
    let names = [
        "Musician",
        "Mistfolk",
        "Dreams of the Dead",
        "Barbed Sextant",
        "Urza's Bauble",
        "Blessed Wine",
        "Mystic Might",
        "White Knight",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Plains",
        "Touch of Vitae",
        "Grizzly Bears",
        "Twiddle",
    ];
    let mut lines = names
        .iter()
        .map(|name| {
            include_str!("../../../../fixtures/cards/sets/ICE/candidates.jsonl")
                .lines()
                .chain(
                    include_str!("../../../../fixtures/cards/unlimited-candidates.jsonl").lines(),
                )
                .find(|line| line.contains(&format!("\"name\":\"{name}\"")))
                .unwrap()
                .to_owned()
        })
        .collect::<Vec<_>>();
    let bounce = include_str!("../../../../fixtures/cards/unlimited-candidates.jsonl")
        .lines()
        .find(|line| line.contains("\"name\":\"Unsummon\""))
        .unwrap()
        .replace("\"mana_cost\":\"{U}\"", "\"mana_cost\":\"{0}\"");
    lines.push(bounce);
    lines.extend(additional.iter().map(ToString::to_string));
    lines.push(r#"{"oracle_id":"b92afdba-5aea-42c8-bdd8-6ba5ff6cba4f","name":"Battle Cry","layout":"normal","mana_cost":"{2}{W}","type_line":"Instant","oracle_text":"Untap all white creatures you control.\nWhenever a creature blocks this turn, it gets +0/+1 until end of turn.","keywords":[],"produced_mana":null,"colors":["W"]}"#.to_owned());
    let pack = CardPack::from_json_lines(&lines.join("\n")).unwrap();
    let mut deck = vec![pack.id_for_name("Grizzly Bears").unwrap(); 20];
    deck.extend(pack.catalog().cards.iter().map(|card| card.id));
    let extra = ["Touch of Vitae", "Musician", "Forest", "Forest", "Forest"];
    deck.extend(extra.map(|name| pack.id_for_name(name).unwrap()));
    let opening = pack.catalog().cards.len() + extra.len();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"ice-integration!"),
        [67; 32],
        pack,
        [(A, deck.clone()), (B, deck)],
        opening,
    )
    .unwrap();
    Witness { engine, command: 1 }
}

fn sacred_witness() -> Witness {
    let names = ["Plains", "Mountain", "Grizzly Bears"];
    let mut lines = names
        .iter()
        .map(|name| {
            include_str!("../../../../fixtures/cards/vertical-slice.jsonl")
                .lines()
                .find(|line| line.contains(&format!("\"name\":\"{name}\"")))
                .unwrap()
                .to_owned()
        })
        .collect::<Vec<_>>();
    lines.extend([
        r#"{"oracle_id":"32a8d49b-cdfb-4944-bfb5-afd704cc3658","name":"Sacred Boon","layout":"normal","mana_cost":"{1}{W}","type_line":"Instant","oracle_text":"Prevent the next 3 damage that would be dealt to target creature this turn. At the beginning of the next end step, put a +0/+1 counter on that creature for each 1 damage prevented this way.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009998","name":"Sacred Test Blast","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Sacred Test Blast deals 3 damage to any target.","keywords":[],"produced_mana":null}"#,
    ].map(str::to_owned));
    let pack = CardPack::from_json_lines(&lines.join("\n")).unwrap();
    let mut deck = vec![pack.id_for_name("Grizzly Bears").unwrap(); 12];
    deck.extend(pack.catalog().cards.iter().map(|card| card.id));
    let opening = pack.catalog().cards.len();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"sacred-boon-test"),
        [68; 32],
        pack,
        [(A, deck.clone()), (B, deck)],
        opening,
    )
    .unwrap();
    Witness { engine, command: 1 }
}

/// Ghostly Flame, a creature with protection from black, and black spells that
/// either target one creature or damage every creature.
fn ghostly_witness() -> Witness {
    let mut lines = vec![
        include_str!("../../../../fixtures/cards/vertical-slice.jsonl")
            .lines()
            .find(|line| line.contains("\"name\":\"Swamp\""))
            .unwrap()
            .to_owned(),
        include_str!("../../../../fixtures/cards/unlimited-candidates.jsonl")
            .lines()
            .find(|line| line.contains("\"name\":\"White Knight\""))
            .unwrap()
            .to_owned(),
    ];
    lines.extend(
        [
            r#"{"oracle_id":"6a461ca3-7923-4df4-9f15-4072545da117","name":"Ghostly Flame","layout":"normal","mana_cost":"{B}{R}","type_line":"Enchantment","oracle_text":"Black and/or red permanents and spells are colorless sources of damage.","keywords":[],"produced_mana":null}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009997","name":"Ghostly Test Storm","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Ghostly Test Storm deals 1 damage to each creature.","keywords":[],"produced_mana":null}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009996","name":"Ghostly Test Blaze","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Ghostly Test Blaze deals 1 damage to each creature.","keywords":[],"produced_mana":null}"#,
            r#"{"oracle_id":"00000000-0000-4000-8000-000000009995","name":"Ghostly Test Archer","layout":"normal","mana_cost":"{B}","type_line":"Creature — Human Archer","oracle_text":"{T}: This creature deals 1 damage to target creature.","power":"1","toughness":"3","keywords":[],"produced_mana":null}"#,
        ]
        .map(str::to_owned),
    );
    let pack = CardPack::from_json_lines(&lines.join("\n")).unwrap();
    let mut deck = vec![pack.id_for_name("White Knight").unwrap(); 12];
    deck.extend(pack.catalog().cards.iter().map(|card| card.id));
    let extra = ["Swamp", "Swamp"];
    deck.extend(extra.map(|name| pack.id_for_name(name).unwrap()));
    let opening = pack.catalog().cards.len() + extra.len();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"ghostly-flame-t!"),
        [69; 32],
        pack,
        [(A, deck.clone()), (B, deck)],
        opening,
    )
    .unwrap();
    Witness { engine, command: 1 }
}

fn marked_damage(w: &Witness, object: ObjectId) -> i64 {
    match &w.engine.state.objects().get(object).unwrap().role {
        ObjectRole::Permanent(permanent) => permanent.damage.marked.get(),
        role => panic!("permanent left the battlefield: {role:?}"),
    }
}

fn activate(source: ObjectId, ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: crate::AbilityActivation {
            source,
            ability_ordinal: ordinal,
        },
    }
}

fn pay(w: &mut Witness, outcome: MagicOutcome, choice: ManaPaymentChoice) {
    let payment = match outcome {
        MagicOutcome::SuspendedPayment(payment) => payment,
        MagicOutcome::Committed(_) => w.engine.pending_payment().expect("post-boundary payment"),
        _ => panic!("payment decision: {outcome:?}"),
    };
    let command = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice,
    };
    let mut restored = MagicEngine::from_serialization_record(
        w.engine.pack.clone(),
        w.engine.serialization_record(),
    )
    .unwrap();
    restored.set_execution_mode(ExecutionMode::Production);
    let metadata = meta(&w.engine, A, w.engine.pending_command_id().unwrap().0);
    let expected = restored.submit(metadata, command.clone());
    assert_eq!(w.answer(A, command), expected);
    committed(&expected);
    assert_eq!(
        restored.serialization_record(),
        w.engine.serialization_record()
    );
}

fn target(w: &mut Witness, command: MagicCommand, object: ObjectId) {
    let outcome = w.act(A, command);
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision");
    };
    let outcome = w.answer(A, decision.choose_single(Target::Object(object)).unwrap());
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        pay(w, outcome, ManaPaymentChoice::auto_pay());
    } else {
        committed(&outcome);
    }
}

fn upkeep_payment(w: &mut Witness, choice: ManaPaymentChoice) {
    assert_eq!(w.engine.stack_objects().len(), 1);
    committed(&w.act(A, MagicCommand::PassPriority));
    let outcome = w.act(B, MagicCommand::PassPriority);
    pay(w, outcome, choice);
    assert!(w.engine.stack_objects().is_empty());
}

fn pass_until_combat_declaration(w: &mut Witness, step: StepKind) {
    for _ in 0..8 {
        if w.engine.active_flow().turn.step == Some(step) && w.engine.priority_holder().is_none() {
            return;
        }
        let player = w
            .engine
            .priority_holder()
            .expect("priority before declaration");
        committed(&w.act(player, MagicCommand::PassPriority));
    }
    panic!("combat declaration step was not reached");
}

/// Floats one colorless mana for the first player, lasting until spent.
fn float_one(w: &mut Witness) {
    let source = w.object("Musician", ZoneKind::Battlefield);
    let game = w.engine.state.root_game;
    w.engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&A)
        .unwrap()
        .mana = vec![crate::state::ManaUnit {
        kind: crate::state::ManaKind::Colorless,
        amount: 1.into(),
        source: crate::state::ObjectReference::Live(source),
        produced_by: vizier_core::EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: crate::state::ManaExpiry::Never,
    }];
    // The pool is written past the accessors, so a reused state hash must not
    // survive the edit.
    w.engine.state.memo_epoch.renew();
}

#[test]
fn a_search_declines_an_upkeep_that_floating_mana_cannot_pay() {
    // Musician's second upkeep costs {2}; one floating colorless pays part
    // and nothing pays the rest, so declining is the only answer.
    let mut w = witness();
    w.permanent("Musician");
    w.stock_libraries();
    w.finish_turn();
    w.finish_turn();
    float_one(&mut w);
    committed(&w.act(A, MagicCommand::PassPriority));
    // The trigger resolves and asks for its payment.
    committed(&w.act(B, MagicCommand::PassPriority));
    let payment = w
        .engine
        .pending_payment()
        .expect("the first upkeep asks for {1}");
    committed(&w.answer(
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    w.finish_turn();
    w.finish_turn();
    float_one(&mut w);
    committed(&w.act(A, MagicCommand::PassPriority));
    committed(&w.act(B, MagicCommand::PassPriority));
    assert!(
        w.engine.pending_payment().is_some(),
        "the second upkeep asks for {{2}}"
    );
    let root = crate::HypotheticalPosition::from_engine(w.engine.clone());
    let decisions = root.decisions(64, 100_000).unwrap();
    assert!(
        decisions.edges.iter().any(|edge| matches!(
            edge.decision.steps.as_slice(),
            [step] if step.kind == crate::SimulationActionKind::CancelPayment
        )),
        "the decline is a decision"
    );
}

#[test]
fn a_search_pays_from_floating_mana_before_tapping_a_land() {
    // Musician's first upkeep costs {1}, which the floating colorless or the
    // Swamp could pay: the search spends the floating mana, as auto-pay
    // would, and does not offer the Swamp.
    let mut w = witness();
    w.permanent("Musician");
    w.permanent("Swamp");
    w.stock_libraries();
    w.finish_turn();
    w.finish_turn();
    float_one(&mut w);
    committed(&w.act(A, MagicCommand::PassPriority));
    committed(&w.act(B, MagicCommand::PassPriority));
    assert!(
        w.engine.pending_payment().is_some(),
        "the first upkeep asks for {{1}}"
    );
    let root = crate::HypotheticalPosition::from_engine(w.engine.clone());
    let decisions = root.decisions(64, 100_000).unwrap();
    let payments = decisions
        .edges
        .iter()
        .filter_map(|edge| match edge.decision.steps.as_slice() {
            [step] => match &step.kind {
                crate::SimulationActionKind::Pay(selection) => Some(selection.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(payments.len(), 1, "{payments:?}");
    assert!(payments[0].sources.is_empty(), "{payments:?}");
    assert_eq!(payments[0].floating, vec![0]);
}

#[test]
fn cumulative_upkeep_increases_before_payment_and_decline_sacrifices() {
    use super::super::resolution_resource_payment::counter_placement_amount;
    use vizier_core::CheckedI64;
    assert_eq!(counter_placement_amount(CheckedI64::new(2), 1), Some(2));
    assert_eq!(counter_placement_amount(CheckedI64::new(3), 2), Some(6));
    assert_eq!(counter_placement_amount(CheckedI64::ZERO, 1), Some(0));
    assert_eq!(counter_placement_amount(CheckedI64::new(i64::MAX), 2), None);
    let mut w = witness();
    let musician = w.permanent("Musician");
    for name in ["Island", "Swamp", "Mountain", "Forest"] {
        w.permanent(name);
    }
    w.stock_libraries();
    for age in 1..=3 {
        w.finish_turn();
        assert!(w.engine.stack_objects().is_empty(), "opponent upkeep");
        w.finish_turn();
        upkeep_payment(
            &mut w,
            if age < 3 {
                ManaPaymentChoice::auto_pay()
            } else {
                ManaPaymentChoice::Cancel
            },
        );
        if age < 3 {
            assert_eq!(
                w.engine.state.objects().get(musician).unwrap().counters
                    [&super::super::AGE_COUNTER]
                    .get(),
                age
            );
            let tapped = ["Island", "Swamp", "Mountain", "Forest"].into_iter().filter(|name| {
                matches!(&w.engine.state.objects().get(w.object(name, ZoneKind::Battlefield)).unwrap().role, ObjectRole::Permanent(p) if p.tapped)
            }).count();
            assert_eq!(tapped, usize::try_from(age).unwrap());
        } else {
            assert!(w.engine.state.objects().get(musician).is_none());
            w.object("Musician", ZoneKind::Graveyard);
        }
    }
    w.replay();
    sacred_boon_adds_prevented_damage_as_counters_at_the_next_end_step();
    ghostly_flame_recolors_black_damage_without_recoloring_black_targeting();
    battle_cry_untaps_white_creatures_and_pumps_the_creature_that_blocks();
}

#[test]
fn shyft_optional_color_change_can_be_declined() {
    let mut w = witness_with_cards(&[SHYFT]);
    let shyft = w.permanent("Shyft");
    let original_colors = w
        .engine
        .current_characteristics(shyft)
        .expect("Shyft characteristics")
        .colors;
    w.stock_libraries();
    w.finish_turn();
    assert!(w.engine.stack_objects().is_empty(), "opponent upkeep");
    w.finish_turn();
    assert_eq!(w.engine.stack_objects().len(), 1);
    committed(&w.act(A, MagicCommand::PassPriority));
    let MagicOutcome::SuspendedObjectChoice(decision) = w.act(B, MagicCommand::PassPriority) else {
        panic!("optional color-change decision")
    };
    assert_eq!(decision.player, A);
    committed(&w.answer(A, decision.cancel()));
    assert!(w.engine.stack_objects().is_empty());
    assert_eq!(
        w.engine
            .current_characteristics(shyft)
            .expect("declined Shyft characteristics")
            .colors,
        original_colors
    );
    w.replay();
}

/// Ghostly Flame makes a black source colorless *as a source of damage* only:
/// protection from black stops the same source from targeting.
fn ghostly_flame_recolors_black_damage_without_recoloring_black_targeting() {
    let mut w = ghostly_witness();
    let knight = w.permanent("White Knight");
    let archer = w.permanent("Ghostly Test Archer");
    let first = w.permanent("Swamp");
    let second = w.permanent("Swamp");
    w.mana(first);
    committed(&w.cast("Ghostly Test Storm"));
    w.resolve();
    assert_eq!(marked_damage(&w, knight), 0, "protection from black");

    w.permanent("Ghostly Flame");
    let MagicOutcome::Suspended(decision) = w.act(A, activate(archer, 0)) else {
        panic!("archer target decision")
    };
    assert!(
        decision.choose_single(Target::Object(knight)).is_none(),
        "a black source of colorless damage is still black for targeting"
    );
    assert!(matches!(
        w.answer(A, decision.cancel()),
        MagicOutcome::DecisionAborted
    ));
    w.mana(second);
    committed(&w.cast("Ghostly Test Blaze"));
    w.resolve();
    assert_eq!(marked_damage(&w, knight), 1, "colorless source of damage");
    w.replay();
}

fn sacred_boon_adds_prevented_damage_as_counters_at_the_next_end_step() {
    let mut w = sacred_witness();
    let victim = w.permanent("Grizzly Bears");
    let plains = w.permanent("Plains");
    let mountain = w.permanent("Mountain");
    w.mana(plains);
    w.mana(mountain);
    let boon = w.object("Sacred Boon", ZoneKind::Hand);
    target(&mut w, MagicCommand::CastSpell { object: boon }, victim);
    w.resolve();

    let blast = w.object("Sacred Test Blast", ZoneKind::Hand);
    target(&mut w, MagicCommand::CastSpell { object: blast }, victim);
    w.resolve();
    let damage = match &w.engine.state.objects().get(victim).unwrap().role {
        ObjectRole::Permanent(permanent) => permanent.damage.marked.get(),
        role => panic!("victim left the battlefield: {role:?}"),
    };
    assert_eq!(damage, 0);
    assert_eq!(
        w.engine
            .state
            .objects()
            .get(victim)
            .unwrap()
            .counters
            .get(&super::super::PLUS_ZERO_PLUS_ONE_COUNTER)
            .copied()
            .map_or(0, vizier_core::CheckedI64::get),
        0
    );

    w.finish_turn();
    assert_eq!(
        w.engine
            .state
            .objects()
            .get(victim)
            .unwrap()
            .counters
            .get(&super::super::PLUS_ZERO_PLUS_ONE_COUNTER)
            .copied()
            .map_or(0, vizier_core::CheckedI64::get),
        3
    );
    w.replay();
}

fn return_creature(w: &mut Witness) -> (ObjectId, ObjectId) {
    let dreams = w.permanent("Dreams of the Dead");
    w.permanent("Island");
    w.permanent("Forest");
    let white = w.object("White Knight", ZoneKind::Hand);
    let white = w.move_object(white, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    target(w, activate(dreams, 0), white);
    w.resolve();
    let returned = w.object("White Knight", ZoneKind::Battlefield);
    assert_ne!(returned, white);
    let grants = w
        .engine
        .current_characteristics(returned)
        .unwrap()
        .abilities
        .into_iter()
        .filter(|id| {
            w.engine
                .pack
                .catalog()
                .ability(*id)
                .unwrap()
                .resolution_payment
                .as_ref()
                .is_some_and(|payment| {
                    matches!(
                        payment.cost,
                        vizier_content_magic::ResolutionPaymentCost::PerSourceCounter { .. }
                    )
                })
        })
        .count();
    assert_eq!(grants, 1);
    (dreams, returned)
}

#[test]
fn returned_creature_exiles_on_every_departure_after_source_leaves() {
    for destination in [ZoneKind::Hand, ZoneKind::Graveyard, ZoneKind::Library] {
        let mut w = witness();
        let (dreams, returned) = return_creature(&mut w);
        w.move_object(dreams, ZoneKind::Graveyard, ObjectRole::ZoneCard);
        w.engine = MagicEngine::from_serialization_record(
            w.engine.pack.clone(),
            w.engine.serialization_record(),
        )
        .unwrap();
        if destination == ZoneKind::Hand {
            let spell = w.object("Unsummon", ZoneKind::Hand);
            target(&mut w, MagicCommand::CastSpell { object: spell }, returned);
            w.resolve();
        } else {
            w.move_object(returned, destination, ObjectRole::ZoneCard);
        }
        assert!(w.engine.state.objects().get(returned).is_none());
        let exile = w.engine.location(ZoneKind::Exile, None);
        assert!(
            w.engine
                .objects_in(exile)
                .iter()
                .any(|object| w.engine.card_definition(*object)
                    == w.engine.pack.id_for_name("White Knight"))
        );
        w.replay();
    }
}

#[test]
fn returned_creature_upkeep_survives_source_and_decline_exiles() {
    let mut w = witness();
    let (dreams, returned) = return_creature(&mut w);
    w.move_object(dreams, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    w.stock_libraries();
    w.finish_turn();
    assert!(w.engine.stack_objects().is_empty());
    w.finish_turn();
    upkeep_payment(&mut w, ManaPaymentChoice::auto_pay());
    assert_eq!(
        w.engine.state.objects().get(returned).unwrap().counters[&super::super::AGE_COUNTER].get(),
        1
    );
    for name in ["Island", "Forest"] {
        assert!(
            matches!(&w.engine.state.objects().get(w.object(name, ZoneKind::Battlefield)).unwrap().role, ObjectRole::Permanent(permanent) if permanent.tapped)
        );
    }
    w.finish_turn();
    w.finish_turn();
    upkeep_payment(&mut w, ManaPaymentChoice::Cancel);
    assert!(w.engine.state.objects().get(returned).is_none());
    assert_eq!(
        w.engine
            .objects_in(w.engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    w.replay();
}

#[test]
fn sextant_mana_is_immediate_and_draws_once_on_opponent_upkeep() {
    let mut w = witness();
    let sextant = w.permanent("Barbed Sextant");
    let mountain = w.permanent("Mountain");
    w.mana(mountain);
    let MagicOutcome::SuspendedPayment(payment) = w.act(
        A,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: sextant,
                ability_ordinal: 0,
                mana_kind: Some(crate::state::ManaKind::Blue.into()),
                sacrifice: None,
                counters_removed: None,
            },
        },
    ) else {
        panic!("the Sextant's {{1}} is asked for");
    };
    assert!(
        payment
            .sources
            .iter()
            .all(|source| source.source != sextant),
        "a source that taps to pay cannot pay its own cost"
    );
    // Paid with the Mountain's red, through a checkpoint of the payment.
    pay(
        &mut w,
        MagicOutcome::SuspendedPayment(payment),
        ManaPaymentChoice::Pay(crate::PaymentSelection {
            floating: vec![0],
            ..crate::PaymentSelection::default()
        }),
    );
    assert!(w.engine.stack_objects().is_empty());
    assert!(w.engine.state.objects().get(sextant).is_none());
    assert_eq!(
        w.engine.player(A).unwrap().mana[0].kind,
        crate::state::ManaKind::Blue
    );
    w.stock_libraries();
    let hand = w.engine.location(ZoneKind::Hand, Some(A));
    w.finish_turn();
    assert_eq!(w.engine.active_player(), Some(B));
    assert!(w.engine.objects_in(hand).is_empty());
    assert_eq!(w.engine.stack_objects().len(), 1);
    w.resolve();
    assert_eq!(w.engine.objects_in(hand).len(), 1);
    w.finish_turn();
    assert!(
        w.engine.stack_objects().is_empty(),
        "draw schedule consumed"
    );
    assert_eq!(w.engine.objects_in(hand).len(), 1);
    w.replay();
}

#[test]
fn music_counters_share_one_upkeep_and_restore_payment_without_preparation() {
    let mut w = witness();
    let bear = w.permanent("Grizzly Bears");
    for _ in 0..2 {
        let musician = w.permanent("Musician");
        target(&mut w, activate(musician, 1), bear);
        w.resolve();
        assert_eq!(music_upkeep_count(&w, bear), 1);
        w.move_object(musician, ZoneKind::Graveyard, ObjectRole::ZoneCard);
        assert_eq!(music_upkeep_count(&w, bear), 1);
    }
    w.permanent("Forest");
    w.permanent("Island");
    w.stock_libraries();
    w.finish_turn();
    w.finish_turn();
    upkeep_payment(&mut w, ManaPaymentChoice::auto_pay());
    assert_eq!(
        w.engine.state.objects().get(bear).unwrap().counters[&super::super::MUSIC_COUNTER].get(),
        2
    );
    w.finish_turn();
    w.finish_turn();
    upkeep_payment(&mut w, ManaPaymentChoice::Cancel);
    assert!(w.engine.state.objects().get(bear).is_none());
    w.object("Grizzly Bears", ZoneKind::Graveyard);
    w.replay();
}

fn music_upkeep_count(w: &Witness, object: ObjectId) -> usize {
    let catalog = w.engine.pack.catalog();
    w.engine
        .current_characteristics(object)
        .unwrap()
        .abilities
        .iter()
        .filter(|id| {
            catalog
                .ability(**id)
                .and_then(|ability| ability.resolution_payment.as_ref())
                .is_some_and(|payment| {
                    matches!(
                        payment.cost,
                        vizier_content_magic::ResolutionPaymentCost::PerSourceCounter {
                            counter: vizier_content_magic::CounterKind::Music,
                            ..
                        }
                    )
                })
        })
        .count()
}

#[test]
fn music_grant_checks_the_specific_existing_upkeep() {
    let identical = r#"{"oracle_id":"00000000-0000-4000-8000-000000009961","name":"Music upkeep witness","layout":"normal","mana_cost":"{1}","type_line":"Creature — Human","oracle_text":"At the beginning of your upkeep, destroy this creature unless you pay {1} for each music counter on it.","power":"2","toughness":"2"}"#;
    let different = r#"{"oracle_id":"00000000-0000-4000-8000-000000009962","name":"Different upkeep witness","layout":"normal","mana_cost":"{1}","type_line":"Creature — Human","oracle_text":"At the beginning of your upkeep, destroy this creature unless you pay {2} for each music counter on it.","power":"2","toughness":"2"}"#;
    let mut w = witness_with_cards(&[identical, different]);
    let already_has_it = w.permanent("Music upkeep witness");
    let different_cost = w.permanent("Different upkeep witness");
    assert_eq!(music_upkeep_count(&w, already_has_it), 1);
    assert_eq!(music_upkeep_count(&w, different_cost), 1);
    let first = w.permanent("Musician");
    target(&mut w, activate(first, 1), already_has_it);
    w.resolve();
    assert_eq!(music_upkeep_count(&w, already_has_it), 1);
    let second = w.permanent("Musician");
    target(&mut w, activate(second, 1), different_cost);
    w.resolve();
    assert_eq!(music_upkeep_count(&w, different_cost), 2);
    w.move_object(second, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    assert_eq!(music_upkeep_count(&w, different_cost), 2);
    w.replay();
}

#[test]
fn music_grant_checks_at_resolution_and_does_not_reappear_after_removal() {
    let grant = r#"{"oracle_id":"00000000-0000-4000-8000-000000009963","name":"Music upkeep grant witness","layout":"normal","mana_cost":"{1}","type_line":"Enchantment","oracle_text":"All creatures have \"At the beginning of your upkeep, destroy this creature unless you pay {1} for each music counter on it.\""}"#;
    let mut w = witness_with_cards(&[grant]);
    let bear = w.permanent("Grizzly Bears");
    let existing_grant = w.permanent("Music upkeep grant witness");
    assert_eq!(music_upkeep_count(&w, bear), 1);
    let first = w.permanent("Musician");
    target(&mut w, activate(first, 1), bear);
    w.resolve();
    assert_eq!(music_upkeep_count(&w, bear), 1);
    w.move_object(existing_grant, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    assert_eq!(music_upkeep_count(&w, bear), 0);
    let second = w.permanent("Musician");
    target(&mut w, activate(second, 1), bear);
    w.resolve();
    assert_eq!(music_upkeep_count(&w, bear), 1);
    w.replay();
}

#[test]
fn music_grant_checks_characteristics_after_its_counter_placement() {
    let grant = r#"{"oracle_id":"00000000-0000-4000-8000-000000009964","name":"Counter gated upkeep witness","layout":"normal","mana_cost":"{1}","type_line":"Enchantment","oracle_text":"Creatures with music counters on them have \"At the beginning of your upkeep, destroy this creature unless you pay {1} for each music counter on it.\""}"#;
    let mut w = witness_with_cards(&[grant]);
    let bear = w.permanent("Grizzly Bears");
    let existing_grant = w.permanent("Counter gated upkeep witness");
    assert_eq!(music_upkeep_count(&w, bear), 0);
    let musician = w.permanent("Musician");
    target(&mut w, activate(musician, 1), bear);
    w.resolve();
    assert_eq!(music_upkeep_count(&w, bear), 1);
    w.move_object(existing_grant, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    assert_eq!(music_upkeep_count(&w, bear), 0);
    w.replay();
}

#[test]
fn separate_touch_grants_each_allow_one_activation_and_expire() {
    let mut w = witness();
    let bear = w.permanent("Grizzly Bears");
    for name in ["Island", "Mountain", "Forest", "Forest", "Forest", "Forest"] {
        w.permanent(name);
    }
    for ordinal in 0..2 {
        let spell = w.object("Touch of Vitae", ZoneKind::Hand);
        target(&mut w, MagicCommand::CastSpell { object: spell }, bear);
        w.resolve();
        assert!(w.engine.object_has_keyword(bear, "Haste"));
        if ordinal == 1 {
            assert!(matches!(
                w.act(A, activate(bear, 0)),
                MagicOutcome::Rejected(_)
            ));
        }
        committed(&w.act(A, activate(bear, ordinal)));
        w.resolve();
        assert!(matches!(
            w.act(A, activate(bear, ordinal)),
            MagicOutcome::Rejected(_)
        ));
    }
    w.stock_libraries();
    w.finish_turn();
    assert!(!w.engine.object_has_keyword(bear, "Haste"));
    assert!(
        w.engine
            .effective_activated_abilities(bear)
            .unwrap()
            .is_empty()
    );
    let pending = w.engine.pending_trigger_order_decision().unwrap();
    assert_eq!(pending.candidates.len(), 2);
    let command = pending.choose(pending.candidates.clone()).unwrap();
    committed(&w.answer(pending.player, command));
    assert_eq!(w.engine.stack_objects().len(), 2);
    w.resolve();
    w.resolve();
    assert_eq!(
        w.engine
            .objects_in(w.engine.location(ZoneKind::Hand, Some(A)))
            .len(),
        2
    );
    w.replay();
}

#[test]
fn mistfolk_counter_uses_its_departed_source_identity() {
    let mut w = witness();
    let mistfolk = w.permanent("Mistfolk");
    w.permanent("Island");
    let spell = w.object("Unsummon", ZoneKind::Hand);
    target(&mut w, MagicCommand::CastSpell { object: spell }, mistfolk);
    let spell = w.engine.stack_objects()[0];
    target(&mut w, activate(mistfolk, 0), spell);
    w.move_object(mistfolk, ZoneKind::Graveyard, ObjectRole::ZoneCard);
    w.resolve();
    assert!(w.engine.stack_objects().is_empty());
    w.object("Unsummon", ZoneKind::Graveyard);
    w.replay();
}

#[test]
fn bauble_inspects_one_private_random_card_and_empty_hand_still_schedules_draw() {
    use crate::state::KnowledgeMask;
    for hand_size in [0, 2] {
        let mut w = witness();
        let bauble = w.permanent("Urza's Bauble");
        let hand = w.engine.location(ZoneKind::Hand, Some(B));
        let initial = w.engine.objects_in(hand).to_vec();
        for object in initial.into_iter().skip(hand_size) {
            w.move_object(object, ZoneKind::Library, ObjectRole::ZoneCard);
        }
        let candidates = w.engine.objects_in(hand).to_vec();
        assert!(candidates.iter().all(|object| {
            !w.engine
                .rules_query()
                .object_knowledge(A, *object)
                .contains(KnowledgeMask::DEFINITION)
        }));
        let MagicOutcome::Suspended(decision) = w.act(A, activate(bauble, 0)) else {
            panic!("player target decision");
        };
        committed(&w.answer(A, decision.choose_single(Target::Player(B)).unwrap()));
        assert!(w.engine.state.objects().get(bauble).is_none());
        w.object("Urza's Bauble", ZoneKind::Graveyard);
        let rng_before = w.engine.rules_query().rng_snapshot();
        let event_start = w.engine.batches().len();
        w.engine = MagicEngine::from_serialization_record(
            w.engine.pack.clone(),
            w.engine.serialization_record(),
        )
        .unwrap();
        w.resolve();
        assert_eq!(w.engine.objects_in(hand), candidates);
        let known = candidates
            .iter()
            .filter(|object| {
                w.engine
                    .rules_query()
                    .object_knowledge(A, **object)
                    .contains(KnowledgeMask::DEFINITION)
            })
            .count();
        assert_eq!(known, usize::from(hand_size > 0));
        let events = w.engine.batches()[event_start..]
            .iter()
            .flat_map(|batch| &batch.events)
            .collect::<Vec<_>>();
        let selected = events
            .iter()
            .filter_map(|event| match &event.kind {
                MagicEventKind::RegionRandomSelection(selection) => Some(selection),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(selected.len(), usize::from(hand_size > 0));
        let look_receipts = events.iter().filter(|event| {
            matches!(
                event.kind,
                MagicEventKind::CardsLookedAt {
                    player: A,
                    count: 1,
                    ..
                }
            ) && event.visibility == crate::state::VisibilityScope::Public
        });
        assert_eq!(look_receipts.count(), usize::from(hand_size > 0));
        for event in &events {
            match event.kind {
                MagicEventKind::RegionRandomSelection(_) => {
                    assert_eq!(event.visibility, crate::state::VisibilityScope::Private);
                }
                MagicEventKind::ObjectKnowledgeGranted { .. } => assert_eq!(
                    event.visibility,
                    crate::state::VisibilityScope::Players(vec![A])
                ),
                _ => {}
            }
        }
        if let Some(selection) = selected.first() {
            assert_eq!(selection.candidates, candidates);
            assert_eq!(selection.selected.len(), 1);
            assert_eq!(selection.rng_before, rng_before);
            assert_eq!(selection.rng_after, w.engine.rules_query().rng_snapshot());
            assert!(events.iter().any(|event| matches!(&event.kind,
                MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. }
                    if *viewer == A && grants.iter().map(|grant| grant.object)
                        .collect::<Vec<_>>() == selection.selected)));
            assert!(!events.iter().any(|event| matches!(&event.kind,
                MagicEventKind::ObjectKnowledgeGranted { viewer, .. } if *viewer != A)));
        } else {
            assert_eq!(w.engine.rules_query().rng_snapshot(), rng_before);
        }
        w.stock_libraries();
        let own_hand = w.engine.location(ZoneKind::Hand, Some(A));
        w.finish_turn();
        assert_eq!(w.engine.active_player(), Some(B));
        assert!(w.engine.objects_in(own_hand).is_empty());
        assert_eq!(w.engine.stack_objects().len(), 1);
        w.resolve();
        assert_eq!(w.engine.objects_in(own_hand).len(), 1);
        w.finish_turn();
        assert!(w.engine.stack_objects().is_empty());
        w.replay();
    }
}

#[test]
fn blessed_wine_gains_one_life_now_and_draws_on_the_next_turn() {
    let mut w = witness();
    w.permanent("Plains");
    w.permanent("Forest");
    let library = w.engine.location(ZoneKind::Library, Some(A));
    let before = w.engine.objects_in(library).len();
    committed(&w.cast("Blessed Wine"));
    w.resolve();
    assert_eq!(w.engine.player(A).unwrap().life, 21.into());
    assert_eq!(w.engine.objects_in(library).len(), before);
    w.object("Blessed Wine", ZoneKind::Graveyard);
    w.stock_libraries();
    let hand = w.engine.location(ZoneKind::Hand, Some(A));
    w.finish_turn();
    assert_eq!(w.engine.active_player(), Some(B));
    assert!(w.engine.objects_in(hand).is_empty());
    assert_eq!(w.engine.stack_objects().len(), 1);
    w.resolve();
    assert_eq!(w.engine.objects_in(hand).len(), 1);
    w.finish_turn();
    assert!(w.engine.stack_objects().is_empty());
    assert_eq!(w.engine.player(A).unwrap().life, 21.into());
    w.replay();
}

#[test]
fn mystic_might_enchants_only_own_land_and_grants_temporary_pump() {
    let mut w = witness();
    let island = w.permanent("Island");
    let land = w.permanent("Forest");
    let bear = w.permanent("Grizzly Bears");
    let island_definition = w.engine.pack.id_for_name("Island").unwrap();
    let opponent_card = w
        .engine
        .objects_in(w.engine.location(ZoneKind::Hand, Some(B)))
        .iter()
        .copied()
        .find(|object| w.engine.card_definition(*object) == Some(island_definition))
        .unwrap();
    let ObjectRole::Permanent(mut permanent) =
        w.engine.state.objects().get(island).unwrap().role.clone()
    else {
        panic!("land permanent");
    };
    permanent.base_controller = B;
    let opponent_land = w.move_object(
        opponent_card,
        ZoneKind::Battlefield,
        ObjectRole::Permanent(permanent),
    );
    let spell = w.object("Mystic Might", ZoneKind::Hand);
    let MagicOutcome::Suspended(decision) = w.act(A, MagicCommand::CastSpell { object: spell })
    else {
        panic!("aura target decision");
    };
    assert!(
        decision
            .choose_single(Target::Object(opponent_land))
            .is_none()
    );
    assert!(decision.choose_single(Target::Object(bear)).is_none());
    let outcome = w.answer(A, decision.choose_single(Target::Object(land)).unwrap());
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        pay(&mut w, outcome, ManaPaymentChoice::auto_pay());
    } else {
        committed(&outcome);
    }
    w.resolve();
    let abilities = w.engine.effective_activated_abilities(land).unwrap();
    assert_eq!(
        abilities
            .iter()
            .map(|(ordinal, _)| *ordinal)
            .collect::<Vec<_>>(),
        [1]
    );
    target(&mut w, activate(land, 1), bear);
    w.resolve();
    let stats = w.engine.current_characteristics(bear).unwrap();
    assert_eq!(stats.power, Some(4.into()));
    assert_eq!(stats.toughness, Some(4.into()));
    w.stock_libraries();
    w.finish_turn();
    let stats = w.engine.current_characteristics(bear).unwrap();
    assert_eq!(stats.power, Some(2.into()));
    assert_eq!(stats.toughness, Some(2.into()));
    w.finish_turn();
    upkeep_payment(&mut w, ManaPaymentChoice::auto_pay());
    let mystic = w.object("Mystic Might", ZoneKind::Battlefield);
    assert_eq!(
        w.engine.state.objects().get(mystic).unwrap().counters[&super::super::AGE_COUNTER].get(),
        1
    );
    w.replay();
}

fn battle_cry_untaps_white_creatures_and_pumps_the_creature_that_blocks() {
    let mut w = witness();
    let white = w.permanent("White Knight");
    let attacker = w.permanent("Mistfolk");
    let tapped_green = w.permanent("Musician");
    let blocker_card = w
        .engine
        .objects_in(w.engine.location(ZoneKind::Library, Some(B)))
        .iter()
        .copied()
        .find(|object| {
            w.engine.card_definition(*object)
                == Some(w.engine.pack.id_for_name("Grizzly Bears").unwrap())
        })
        .expect("opponent blocker");
    let timestamp = w.engine.state.next_timestamp;
    let blocker = w.move_object(
        blocker_card,
        ZoneKind::Battlefield,
        ObjectRole::Permanent(PermanentState {
            base_controller: B,
            controlled_since: Timestamp(0),
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: 0.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
    );
    let ObjectRole::Permanent(permanent) = &mut w
        .engine
        .state
        .objects_mut()
        .get_mut(white)
        .expect("white creature")
        .role
    else {
        panic!("white creature is not a permanent");
    };
    permanent.tapped = true;
    let ObjectRole::Permanent(permanent) = &mut w
        .engine
        .state
        .objects_mut()
        .get_mut(tapped_green)
        .expect("green creature")
        .role
    else {
        panic!("green creature is not a permanent");
    };
    permanent.tapped = true;
    let ObjectRole::Permanent(permanent) = &mut w
        .engine
        .state
        .objects_mut()
        .get_mut(blocker)
        .expect("blocker")
        .role
    else {
        panic!("blocker is not a permanent");
    };
    permanent.base_controller = B;
    w.engine.batches.clear();
    w.engine.initial_state = crate::game::share_state(w.engine.state.clone());

    for name in ["Plains", "Island", "Forest"] {
        let land = w.permanent(name);
        w.mana(land);
    }
    committed(&w.cast("Battle Cry"));
    w.resolve();
    assert!(matches!(
        w.engine.state.objects().get(white).unwrap().role,
        ObjectRole::Permanent(PermanentState { tapped: false, .. })
    ));
    assert!(matches!(
        w.engine.state.objects().get(tapped_green).unwrap().role,
        ObjectRole::Permanent(PermanentState { tapped: true, .. })
    ));

    pass_until_combat_declaration(&mut w, StepKind::DeclareAttackers);
    committed(&w.act(
        A,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: B,
            bands: Vec::new(),
        },
    ));
    pass_until_combat_declaration(&mut w, StepKind::DeclareBlockers);
    committed(&w.act(
        B,
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    ));
    w.resolve();
    let characteristics = w.engine.current_characteristics(blocker).unwrap();
    assert_eq!(characteristics.power, Some(2.into()));
    assert_eq!(characteristics.toughness, Some(3.into()));
    w.replay();
}
