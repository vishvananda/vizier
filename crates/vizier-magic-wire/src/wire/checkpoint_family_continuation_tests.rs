use super::stage_continuation_tests::advance_until;
use super::*;
use crate::state::{Duration, EffectKind, PhaseKind};

const TEMPORAL_STEP: &str = "00000000-0000-4000-8000-000000009931";
const BASILISK: &str = "00000000-0000-4000-8000-000000009932";
const BLOCKER: &str = "00000000-0000-4000-8000-000000009933";
const WINGS: &str = "00000000-0000-4000-8000-000000009934";
const FILLER: &str = "00000000-0000-4000-8000-000000009935";
const DEVICE: &str = "00000000-0000-4000-8000-000000009936";
const AURA: &str = "00000000-0000-4000-8000-000000009937";
const KEEPER: &str = "00000000-0000-4000-8000-000000009938";
const RELIC: &str = "00000000-0000-4000-8000-000000009939";
const SPARK: &str = "00000000-0000-4000-8000-000000009940";
const COFFIN: &str = "00000000-0000-4000-8000-000000009942";
const SOURCE_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009935","name":"Checkpoint Filler","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009936","name":"Checkpoint Duration Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}, {T}: Target creature gets +2/+2 for as long as this artifact remains tapped.\n{0}: Untap this artifact."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009937","name":"Checkpoint Strength","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+2."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009938","name":"Checkpoint Keeper","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Bear","oracle_text":"{0}: Gain control of target artifact for as long as you control this artifact.","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009939","name":"Checkpoint Relic","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Golem","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009940","name":"Checkpoint Spark","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Checkpoint Spark deals 4 damage to any target."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009942","name":"Checkpoint Coffin","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{0}, {T}: Exile target creature and all Auras attached to it. Note the number and kind of counters that were on that creature. When this artifact leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent.\n{0}: Untap this artifact."}"#,
);
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009931","name":"Checkpoint Temporal Step","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Take an extra turn after this one."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009932","name":"Checkpoint Basilisk","layout":"normal","mana_cost":"{0}","type_line":"Creature — Basilisk","oracle_text":"Whenever this creature blocks or becomes blocked by a non-Wall creature, destroy that creature at end of combat.","power":"0","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009933","name":"Checkpoint Tough Blocker","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"1","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009934","name":"Checkpoint Combat Wings","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}, {T}: Target creature gains flying until end of combat."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009935","name":"Checkpoint Filler","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
);

/// Decks are bottom-to-top; each opening hand is the top `hand` cards.
fn engine(pack: &CardPack, first: &[&str], second: &[&str], hand: usize) -> MagicEngine {
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("fixture card"))
            .collect::<Vec<_>>()
    };
    MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [31; 32],
        pack.clone(),
        [(PlayerId(1), deck(first)), (PlayerId(2), deck(second))],
        hand,
    )
    .expect("engine")
}

fn card(pack: &CardPack, oracle: &str) -> vizier_content_magic::CardDefId {
    pack.id_for_oracle(oracle).expect("fixture card")
}

/// Casts a card and passes both priorities so it resolves.
fn cast_and_resolve(engine: &mut MagicEngine, next: &mut u64, player: PlayerId, object: ObjectId) {
    commit_test_command(engine, next, player, MagicCommand::CastSpell { object });
    for _ in 0..2 {
        let holder = engine.project(player).priority.holder.expect("holder");
        commit_test_command(engine, next, holder, MagicCommand::PassPriority);
    }
}

fn restore(engine: &MagicEngine, pack: CardPack) -> MagicEngine {
    let bytes = encode_checkpoint_bytes(engine);
    let restored = decode_checkpoint_bytes(&bytes, pack).expect("family checkpoint");
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    assert_same(&restored, engine);
    restored
}

fn assert_same(restored: &MagicEngine, engine: &MagicEngine) {
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(restored.project(viewer), engine.project(viewer));
    }
}

/// Restores from bytes and requires the same continuation in both engines.
fn continue_both(
    engine: &mut MagicEngine,
    pack: CardPack,
    next: u64,
    script: impl Fn(&mut MagicEngine, &mut u64),
) {
    let mut restored = restore(engine, pack);
    let (mut engine_next, mut restored_next) = (next, next);
    script(engine, &mut engine_next);
    script(&mut restored, &mut restored_next);
    assert_same(&restored, engine);
}

fn has_effect(engine: &MagicEngine, predicate: impl Fn(&EffectKind, &Duration) -> bool) -> bool {
    engine
        .state()
        .effects()
        .iter()
        .any(|(_, effect)| predicate(&effect.kind, &effect.duration))
}

/// Casts or activates with one target, then passes both priorities.
fn resolve_targeted(
    engine: &mut MagicEngine,
    next: &mut u64,
    player: PlayerId,
    command: MagicCommand,
    target: ObjectId,
) {
    let outcome = engine.submit(player_meta(engine, player, *next), command);
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    let answer = targets
        .choose_single(Target::Object(target))
        .expect("legal target");
    let outcome = engine.submit(player_meta(engine, player, *next), answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    *next += 1;
    for _ in 0..2 {
        let holder = engine.project(player).priority.holder.expect("holder");
        commit_test_command(engine, next, holder, MagicCommand::PassPriority);
    }
}

fn activate(pack: &CardPack, source: ObjectId, oracle: &str, index: usize) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: crate::AbilityActivation {
            source,
            ability_ordinal: pack.activated_ability_definitions(card(pack, oracle))[index].ordinal,
        },
    }
}

fn advance_to_main(engine: &mut MagicEngine, next: &mut u64, player: PlayerId) {
    let start = engine.project(PlayerId(1)).turn.ordinal;
    advance_until(engine, next, 2, |turn, holder| {
        turn.ordinal > start
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
            && holder == Some(player)
    });
}

fn permanent(engine: &MagicEngine, pack: &CardPack, oracle: &str) -> crate::VisiblePermanent {
    let definition = crate::VisiblePermanentDefinition::Card(card(pack, oracle));
    engine
        .project(PlayerId(1))
        .battlefield
        .into_iter()
        .find(|permanent| permanent.definition == definition)
        .expect("permanent on battlefield")
}

fn relation_count(engine: &MagicEngine) -> usize {
    engine.state().serialization_record().relations().len()
}

#[test]
fn extra_turn_grant_continues_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(CARDS).expect("family pack");
    let mut engine = engine(
        &pack,
        &[FILLER, FILLER, FILLER, TEMPORAL_STEP],
        &[FILLER; 4],
        1,
    );
    let mut next = 1;
    let step = object(&engine, card(&pack, TEMPORAL_STEP), ZoneKind::Hand);
    cast_and_resolve(&mut engine, &mut next, PlayerId(1), step);
    let granted = |engine: &MagicEngine| {
        engine
            .state()
            .root_instance()
            .flows
            .iter()
            .any(|(_, flow)| !flow.turn.upcoming_turns.is_empty())
    };
    assert!(granted(&engine));

    continue_both(&mut engine, pack, next, |engine, next| {
        let start = engine.project(PlayerId(1)).turn.ordinal;
        advance_until(engine, next, 2, |turn, holder| {
            turn.ordinal > start
                && turn.phase == PhaseKind::PrecombatMain
                && turn.step.is_none()
                && holder.is_some()
        });
        // The granted turn is taken before the opponent's normal turn.
        let turn = engine.project(PlayerId(1)).turn;
        assert_eq!(turn.active_player, Some(PlayerId(1)));
        assert_eq!(turn.ordinal, start + 1);
        assert!(!granted(engine));
    });
}

#[test]
fn end_of_combat_work_continues_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(CARDS).expect("family pack");
    let mut engine = engine(
        &pack,
        &[FILLER, FILLER, FILLER, WINGS, BASILISK],
        &[BLOCKER; 5],
        2,
    );
    let mut next = 1;
    for oracle in [BASILISK, WINGS] {
        let object = object(&engine, card(&pack, oracle), ZoneKind::Hand);
        cast_and_resolve(&mut engine, &mut next, PlayerId(1), object);
    }
    // The opponent deploys a blocker on their turn.
    advance_to_main(&mut engine, &mut next, PlayerId(2));
    let blocker = object(&engine, card(&pack, BLOCKER), ZoneKind::Hand);
    cast_and_resolve(&mut engine, &mut next, PlayerId(2), blocker);
    let blocker = object(&engine, card(&pack, BLOCKER), ZoneKind::Battlefield);

    // The blocker gains flying until end of combat before combat begins.
    advance_to_main(&mut engine, &mut next, PlayerId(1));
    let basilisk = object(&engine, card(&pack, BASILISK), ZoneKind::Battlefield);
    let wings = object(&engine, card(&pack, WINGS), ZoneKind::Battlefield);
    let command = activate(&pack, wings, WINGS, 0);
    resolve_targeted(&mut engine, &mut next, PlayerId(1), command, blocker);
    advance_until(&mut engine, &mut next, 2, |turn, holder| {
        turn.step == Some(StepKind::DeclareAttackers) && holder.is_none()
    });
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![basilisk],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    advance_until(&mut engine, &mut next, 2, |turn, holder| {
        turn.step == Some(StepKind::DeclareBlockers) && holder.is_none()
    });
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment {
                blocker,
                attacker: basilisk,
            }],
        },
    );
    // Resolve the block trigger, which arms the delayed destruction.
    while !has_effect(&engine, |kind, _| {
        matches!(kind, EffectKind::DelayedTrigger(_))
    }) {
        let holder = engine.project(PlayerId(1)).priority.holder.expect("holder");
        commit_test_command(&mut engine, &mut next, holder, MagicCommand::PassPriority);
    }
    assert!(has_effect(&engine, |_, duration| matches!(
        duration,
        Duration::UntilEndOfCombat(_)
    )));

    continue_both(&mut engine, pack.clone(), next, |engine, next| {
        let start = engine.project(PlayerId(1)).turn.ordinal;
        advance_until(engine, next, 2, |turn, _| {
            turn.ordinal == start && turn.phase == PhaseKind::PostcombatMain
        });
        // Combat is over: the flying effect expired and the delayed trigger
        // destroyed the blocker.
        assert!(!has_effect(engine, |_, duration| matches!(
            duration,
            Duration::UntilEndOfCombat(_)
        )));
        object(engine, card(&pack, BLOCKER), ZoneKind::Graveyard);
    });
}

#[test]
fn source_bound_durations_and_attachments_continue_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(SOURCE_CARDS).expect("source-bound pack");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = engine(
        &pack,
        &[
            FILLER, FILLER, FILLER, FILLER, DEVICE, AURA, FILLER, KEEPER, SPARK, SPARK,
        ],
        &[
            FILLER, FILLER, FILLER, FILLER, FILLER, FILLER, RELIC, FILLER, FILLER, FILLER, FILLER,
            FILLER,
        ],
        6,
    );
    let mut next = 1;
    for oracle in [FILLER, DEVICE, KEEPER] {
        let object = object(&engine, card(&pack, oracle), ZoneKind::Hand);
        cast_and_resolve(&mut engine, &mut next, p1, object);
    }
    let creature = object(&engine, card(&pack, FILLER), ZoneKind::Battlefield);
    let aura = object(&engine, card(&pack, AURA), ZoneKind::Hand);
    resolve_targeted(
        &mut engine,
        &mut next,
        p1,
        MagicCommand::CastSpell { object: aura },
        creature,
    );
    assert_eq!(relation_count(&engine), 1);

    advance_to_main(&mut engine, &mut next, p2);
    let relic = object(&engine, card(&pack, RELIC), ZoneKind::Hand);
    cast_and_resolve(&mut engine, &mut next, p2, relic);
    let relic = object(&engine, card(&pack, RELIC), ZoneKind::Battlefield);

    advance_to_main(&mut engine, &mut next, p1);
    let device = object(&engine, card(&pack, DEVICE), ZoneKind::Battlefield);
    let keeper = object(&engine, card(&pack, KEEPER), ZoneKind::Battlefield);
    resolve_targeted(
        &mut engine,
        &mut next,
        p1,
        activate(&pack, device, DEVICE, 0),
        creature,
    );
    resolve_targeted(
        &mut engine,
        &mut next,
        p1,
        activate(&pack, keeper, KEEPER, 0),
        relic,
    );
    assert!(has_effect(&engine, |_, duration| matches!(
        duration,
        Duration::WhileSourceRemainsTapped { .. }
    )));
    assert!(has_effect(&engine, |_, duration| matches!(
        duration,
        Duration::WhileSource(_)
    )));
    assert_eq!(permanent(&engine, &pack, FILLER).power, Some(5));
    assert_eq!(permanent(&engine, &pack, RELIC).controller, p1);

    continue_both(&mut engine, pack.clone(), next, |engine, next| {
        // Untapping ends the tapped-source pump; the aura still applies.
        commit_test_command(engine, next, p1, activate(&pack, device, DEVICE, 1));
        for _ in 0..2 {
            let holder = engine.project(p1).priority.holder.expect("holder");
            commit_test_command(engine, next, holder, MagicCommand::PassPriority);
        }
        assert_eq!(permanent(engine, &pack, FILLER).power, Some(3));
        // Losing the keeper ends control; losing the creature drops the aura.
        for target in [keeper, creature] {
            let spark = object(engine, card(&pack, SPARK), ZoneKind::Hand);
            resolve_targeted(
                engine,
                next,
                p1,
                MagicCommand::CastSpell { object: spark },
                target,
            );
        }
        assert_eq!(permanent(engine, &pack, RELIC).controller, p2);
        assert_eq!(relation_count(engine), 0);
        object(engine, card(&pack, AURA), ZoneKind::Graveyard);
    });
}

#[test]
fn scheduled_linked_return_continues_from_checkpoint_bytes() {
    let pack = CardPack::from_json_lines(SOURCE_CARDS).expect("linked-return pack");
    let (p1, p2) = (PlayerId(1), PlayerId(2));
    let mut engine = engine(&pack, &[FILLER, FILLER, FILLER, COFFIN], &[RELIC; 4], 1);
    let mut next = 1;
    let coffin = object(&engine, card(&pack, COFFIN), ZoneKind::Hand);
    cast_and_resolve(&mut engine, &mut next, p1, coffin);
    advance_to_main(&mut engine, &mut next, p2);
    let relic = object(&engine, card(&pack, RELIC), ZoneKind::Hand);
    cast_and_resolve(&mut engine, &mut next, p2, relic);
    let relic = object(&engine, card(&pack, RELIC), ZoneKind::Battlefield);

    advance_to_main(&mut engine, &mut next, p1);
    let coffin = object(&engine, card(&pack, COFFIN), ZoneKind::Battlefield);
    resolve_targeted(
        &mut engine,
        &mut next,
        p1,
        activate(&pack, coffin, COFFIN, 0),
        relic,
    );
    object(&engine, card(&pack, RELIC), ZoneKind::Exile);
    assert!(has_effect(&engine, |kind, _| matches!(
        kind,
        EffectKind::Scheduled(_)
    )));

    continue_both(&mut engine, pack.clone(), next, |engine, next| {
        // Untapping the source returns the exiled creature tapped.
        commit_test_command(engine, next, p1, activate(&pack, coffin, COFFIN, 1));
        while engine.project(p1).priority.holder.is_some() && !engine.project(p1).stack.is_empty() {
            let holder = engine.project(p1).priority.holder.expect("holder");
            commit_test_command(engine, next, holder, MagicCommand::PassPriority);
        }
        let returned = permanent(engine, &pack, RELIC);
        assert_eq!(returned.controller, p2);
        assert!(returned.tapped);
    });
}
