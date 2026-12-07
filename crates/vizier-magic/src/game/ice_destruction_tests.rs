use super::*;
use crate::state::{MagicEventKind, RegionPlacement, RulesSource, ZoneChangeRequest, ZoneKind};

const ESSENCE: &str = "00000000-0000-4000-8000-000000000801";
const FUMAROLE: &str = "00000000-0000-4000-8000-000000000802";
const ANARCHY: &str = "00000000-0000-4000-8000-000000000803";
const TARGET_CREATURE: &str = "00000000-0000-4000-8000-000000000804";
const TARGET_LAND: &str = "00000000-0000-4000-8000-000000000805";
const WHITE_CREATURE: &str = "00000000-0000-4000-8000-000000000806";
const BLACK_CREATURE: &str = "00000000-0000-4000-8000-000000000807";

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000801","name":"Essence Vortex","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature unless its controller pays life equal to its toughness. A creature destroyed this way can't be regenerated."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000802","name":"Fumarole","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, pay 3 life.\nDestroy target creature and target land."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000803","name":"Anarchy","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Destroy all white permanents."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000804","name":"Target Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"3","colors":["G"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000805","name":"Target Land","layout":"normal","mana_cost":"","type_line":"Land — Mountain","oracle_text":"","colors":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000806","name":"White Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Knight","oracle_text":"","power":"2","toughness":"2","colors":["W"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000807","name":"Black Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Knight","oracle_text":"","power":"2","toughness":"2","colors":["B"]}"#,
);

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn fresh_engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("ICE destruction cards");
    let cards = pack
        .catalog()
        .cards
        .iter()
        .map(|card| card.id)
        .collect::<Vec<_>>();
    MagicEngine::new_with_opening_hands(
        MatchId(*b"ice-destruction!"),
        [73; 32],
        pack,
        [(A, cards.clone()), (B, cards)],
        7,
    )
    .expect("ICE destruction engine")
}

fn place_permanents(engine: &mut MagicEngine, permanents: &[(&str, PlayerId)]) -> Vec<ObjectId> {
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let timestamp = engine.state.next_timestamp;
    let requests = permanents
        .iter()
        .map(|(oracle, player)| {
            ZoneChangeRequest::move_to(
                object_in(engine, Some(*player), ZoneKind::Hand, oracle),
                engine.state.active_game_id(),
                battlefield,
                RegionPlacement::Top,
                super::super::actions::permanent(*player, timestamp, false),
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).expect("place ICE permanents");
    let objects = batch
        .transitions
        .iter()
        .map(|transition| transition.successors[0].object.id)
        .collect::<Vec<_>>();
    committed(&engine.commit(
        meta(engine, A, 0),
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    objects
}

fn cast_targets(engine: &mut MagicEngine, command: &mut u64, name: &str, targets: &[Target]) {
    let id = *command;
    let spell = object_in(engine, Some(A), ZoneKind::Hand, name);
    let mut outcome = engine.submit(
        meta(engine, A, id),
        MagicCommand::CastSpell { object: spell },
    );
    loop {
        outcome = match outcome {
            MagicOutcome::Suspended(decision) => {
                assert_eq!(decision.groups.len(), targets.len());
                let groups = decision
                    .groups
                    .iter()
                    .zip(targets.iter().copied())
                    .map(|(group, target)| TargetSelection {
                        group_id: group.id,
                        targets: vec![target],
                        divisions: Vec::new(),
                    })
                    .collect();
                engine.submit(
                    meta(engine, A, id),
                    MagicCommand::ChooseTargets {
                        decision_id: decision.id,
                        decision_revision: decision.expected_revision,
                        groups,
                    },
                )
            }
            MagicOutcome::SuspendedPayment(payment) => engine.submit(
                meta(
                    engine,
                    payment.player,
                    engine.pending_command_id().unwrap().0,
                ),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            ),
            MagicOutcome::Committed(_) => {
                *command += 1;
                return;
            }
            other => panic!("ICE spell cast: {other:?}"),
        };
    }
}

fn resolve_spell(
    engine: &mut MagicEngine,
    command: &mut u64,
    payment_choice: Option<ManaPaymentChoice>,
) {
    pass(engine, A, command);
    let id = *command;
    let outcome = engine.submit(meta(engine, B, id), MagicCommand::PassPriority);
    match outcome {
        MagicOutcome::Committed(_) => assert!(payment_choice.is_none()),
        MagicOutcome::SuspendedPayment(payment) => {
            let choice = payment_choice.expect("resolution payment choice");
            committed(&engine.submit(
                meta(
                    engine,
                    payment.player,
                    engine.pending_command_id().unwrap().0,
                ),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice,
                },
            ));
        }
        other => panic!("ICE spell resolution: {other:?}"),
    }
    *command += 1;
}

pub(super) fn run_ice_destruction_runtime_proofs() {
    essence_vortex_destroys_the_target_when_its_controller_declines_the_life_payment();
    essence_vortex_preserves_the_target_after_paying_its_current_toughness();
    fumarole_pays_its_additional_life_cost_and_destroys_both_targets();
    anarchy_destroys_white_permanents_and_leaves_other_colors_alone();
}

fn has_card(engine: &MagicEngine, zone: ZoneKind, player: Option<PlayerId>, oracle: &str) -> bool {
    let definition = engine.pack.id_for_oracle(oracle).expect("definition");
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .any(|object| engine.card_definition(*object) == Some(definition))
}

fn essence_vortex_destroys_the_target_when_its_controller_declines_the_life_payment() {
    let mut engine = fresh_engine();
    let target = place_permanents(&mut engine, &[(TARGET_CREATURE, A)])[0];
    let mut command = 1;
    cast_targets(
        &mut engine,
        &mut command,
        ESSENCE,
        &[Target::Object(target)],
    );
    resolve_spell(&mut engine, &mut command, Some(ManaPaymentChoice::Cancel));

    assert!(engine.state.objects().get(target).is_none());
    assert!(has_card(
        &engine,
        ZoneKind::Graveyard,
        Some(A),
        TARGET_CREATURE
    ));
    assert_eq!(engine.player(A).expect("life").life.get(), 20);
}

fn essence_vortex_preserves_the_target_after_paying_its_current_toughness() {
    let mut engine = fresh_engine();
    let target = place_permanents(&mut engine, &[(TARGET_CREATURE, A)])[0];
    let mut command = 1;
    cast_targets(
        &mut engine,
        &mut command,
        ESSENCE,
        &[Target::Object(target)],
    );
    resolve_spell(
        &mut engine,
        &mut command,
        Some(ManaPaymentChoice::auto_pay()),
    );

    assert!(engine.state.objects().get(target).is_some());
    assert_eq!(engine.player(A).expect("life").life.get(), 17);
    assert!(!has_card(
        &engine,
        ZoneKind::Graveyard,
        Some(A),
        TARGET_CREATURE
    ));
}

fn fumarole_pays_its_additional_life_cost_and_destroys_both_targets() {
    let mut engine = fresh_engine();
    let [creature, land] = place_permanents(&mut engine, &[(TARGET_CREATURE, A), (TARGET_LAND, A)])
        .try_into()
        .expect("two targets");
    let mut command = 1;
    cast_targets(
        &mut engine,
        &mut command,
        FUMAROLE,
        &[Target::Object(creature), Target::Object(land)],
    );
    assert_eq!(engine.player(A).expect("life").life.get(), 17);
    resolve_spell(&mut engine, &mut command, None);

    assert!(engine.state.objects().get(creature).is_none());
    assert!(engine.state.objects().get(land).is_none());
    assert!(has_card(
        &engine,
        ZoneKind::Graveyard,
        Some(A),
        TARGET_CREATURE
    ));
    assert!(has_card(&engine, ZoneKind::Graveyard, Some(A), TARGET_LAND));
}

fn anarchy_destroys_white_permanents_and_leaves_other_colors_alone() {
    let mut engine = fresh_engine();
    let [white, black] = place_permanents(&mut engine, &[(WHITE_CREATURE, A), (BLACK_CREATURE, A)])
        .try_into()
        .expect("two permanents");
    let mut command = 1;
    cast_targets(&mut engine, &mut command, ANARCHY, &[]);
    resolve_spell(&mut engine, &mut command, None);

    assert!(engine.state.objects().get(white).is_none());
    assert!(engine.state.objects().get(black).is_some());
    assert!(has_card(
        &engine,
        ZoneKind::Graveyard,
        Some(A),
        WHITE_CREATURE
    ));
    assert!(!has_card(
        &engine,
        ZoneKind::Graveyard,
        Some(A),
        BLACK_CREATURE
    ));
}
