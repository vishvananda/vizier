use super::prevention::DamageResolution;
use super::test_support::{
    BEARS, CARDS, declare_attack, resolve_unblocked_combat, setup_two_creatures,
};
use crate::state::{
    CauseRef, CommittedEvent, DamageEvent, DamageRecipient, DamageSourceAssignment,
    EventProvenance, InfectDamage, MagicEventKind, ObjectReference, ObjectRole, RuleTag,
    RulesSource, VisibilityScope, apply_committed_event,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const INFECTOR: &str = "00000000-0000-4000-8000-000000009090";
fn cards() -> String {
    format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009090","name":"Generic Infect Tester","layout":"normal","mana_cost":"{0}","type_line":"Creature — Construct","oracle_text":"Infect, lifelink, deathtouch","power":"2","toughness":"3","keywords":["Infect","Lifelink","Deathtouch"]}"#
    )
}

fn damage(source: ObjectId, recipients: Vec<DamageRecipient>) -> DamageEvent {
    DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients,
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: vec![],
    }
}

fn event(state: &crate::state::MagicState, damage: DamageEvent) -> CommittedEvent {
    CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Object(damage.assignments[0].source.clone()),
            cause: CauseRef::Rule(RuleTag(120)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::DamageDealt(damage),
    }
}

pub(super) fn infect_combat_poisons_without_life_loss_and_still_gains_lifelink() {
    let (mut engine, _, mut driver, source, _) =
        setup_two_creatures(MatchId([90; 16]), &cards(), INFECTOR, BEARS);
    declare_attack(&mut engine, &mut driver, source);
    resolve_unblocked_combat(&mut engine, &mut driver);
    let defender = engine.player(PlayerId(2)).unwrap();
    assert_eq!(defender.life.get(), 20);
    assert_eq!(defender.counters[&super::POISON_COUNTER].get(), 2);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 22);
}

pub(super) fn infect_noncombat_replays_counter_consequences_and_preserves_deathtouch() {
    let (engine, _, _, source, other) =
        setup_two_creatures(MatchId([91; 16]), &cards(), INFECTOR, BEARS);
    let proposal = damage(
        source,
        vec![
            DamageRecipient::Player {
                game: engine.state.active_game_id(),
                player: PlayerId(2),
                amount: 3.into(),
            },
            DamageRecipient::Object {
                object: other,
                amount: 1.into(),
            },
        ],
    );
    let DamageResolution::Complete {
        damage: Some(resolved),
        ..
    } = engine.damage_after_prevention(proposal).unwrap()
    else {
        panic!("damage must complete");
    };
    assert!(!resolved.assignments[0].combat);
    assert!(resolved.assignments[0].deathtouch);
    assert_eq!(
        resolved.assignments[0].infect,
        Some(InfectDamage {
            creatures_only: false,
            creatures: vec![other],
            ..Default::default()
        })
    );
    let committed = event(&engine.state, resolved);
    let mut state = engine.state.clone();
    let mut replay = engine.state.clone();
    apply_committed_event(&mut state, &committed).unwrap();
    apply_committed_event(&mut replay, &committed).unwrap();
    assert_eq!(state.canonical_hash(), replay.canonical_hash());
    assert_eq!(state.active_instance().players[&PlayerId(2)].life.get(), 20);
    assert_eq!(
        state.active_instance().players[&PlayerId(2)].counters[&super::POISON_COUNTER].get(),
        3
    );
    let target = state.objects().get(other).unwrap();
    assert_eq!(
        target.counters[&super::MINUS_ONE_MINUS_ONE_COUNTER].get(),
        1
    );
    let ObjectRole::Permanent(permanent) = &target.role else {
        panic!("permanent");
    };
    assert_eq!(permanent.damage.marked.get(), 0);
    assert_eq!(
        permanent.damage.deathtouch_sources,
        [ObjectReference::Live(source)]
    );
    let deaths = super::state_based::mutations(&state, engine.query_environment(), false).unwrap();
    assert!(
        deaths
            .iter()
            .any(|event| matches!(event, MagicEventKind::ZoneChanged(batch)
        if batch.transitions.iter().any(|transition| transition.old_object == other)))
    );
    let gains = super::damage_life_gain::gain_events(
        &engine.state,
        engine.query_environment(),
        match &committed.kind {
            MagicEventKind::DamageDealt(damage) => damage,
            _ => unreachable!(),
        },
    )
    .unwrap();
    assert!(matches!(&gains[..], [MagicEventKind::LifeChanged {after, ..}] if after.get() == 24));
}

pub(super) fn infect_and_ordinary_damage_mix_and_invalid_counters_roll_back() {
    let (engine, _, _, source, other) =
        setup_two_creatures(MatchId([92; 16]), &cards(), INFECTOR, BEARS);
    let recipient = DamageRecipient::Player {
        game: engine.state.active_game_id(),
        player: PlayerId(2),
        amount: 2.into(),
    };
    let mut proposed = damage(source, vec![recipient]);
    proposed
        .assignments
        .push(damage(other, vec![recipient]).assignments.remove(0));
    let DamageResolution::Complete {
        damage: Some(resolved),
        ..
    } = engine.damage_after_prevention(proposed).unwrap()
    else {
        panic!("complete");
    };
    assert!(resolved.assignments[1].infect.is_none());
    let committed = event(&engine.state, resolved);
    let mut state = engine.state.clone();
    apply_committed_event(&mut state, &committed).unwrap();
    assert_eq!(state.active_instance().players[&PlayerId(2)].life.get(), 18);
    assert_eq!(
        state.active_instance().players[&PlayerId(2)].counters[&super::POISON_COUNTER].get(),
        2
    );
    let mut overflow = engine.state.clone();
    let game = overflow.active_game_id();
    overflow
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(2))
        .unwrap()
        .counters
        .insert(super::POISON_COUNTER, i64::MAX.into());
    let before = overflow.clone();
    assert!(apply_committed_event(&mut overflow, &committed).is_err());
    assert_eq!(overflow, before);
    let mut malformed = committed.clone();
    let MagicEventKind::DamageDealt(damage) = &mut malformed.kind else {
        unreachable!()
    };
    damage.assignments[0]
        .infect
        .as_mut()
        .unwrap()
        .creatures
        .push(other);
    let mut state = engine.state.clone();
    assert!(apply_committed_event(&mut state, &malformed).is_err());
    assert_eq!(state, engine.state);
}

pub(super) fn infect_uses_last_known_source_and_keeps_noncreature_damage_ordinary() {
    const MARKER: &str = "00000000-0000-4000-8000-000000009092";
    let cards = format!(
        "{}\n{}",
        cards(),
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009092","name":"Generic Noncreature Marker","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"Indestructible","keywords":["Indestructible"]}"#
    );
    let (mut engine, _, _, source, target) =
        setup_two_creatures(MatchId([93; 16]), &cards, INFECTOR, MARKER);
    super::test_support::move_to_zone(
        &mut engine,
        source,
        crate::state::ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    let known = engine
        .state
        .last_known
        .iter()
        .find(|(_, known)| known.object.id == source)
        .unwrap()
        .0;
    let mut proposal = damage(
        source,
        vec![
            DamageRecipient::Player {
                game: engine.state.active_game_id(),
                player: PlayerId(2),
                amount: 2.into(),
            },
            DamageRecipient::Object {
                object: target,
                amount: 2.into(),
            },
        ],
    );
    proposal.assignments[0].source = ObjectReference::LastKnown(known);
    let DamageResolution::Complete {
        damage: Some(resolved),
        ..
    } = engine.damage_after_prevention(proposal).unwrap()
    else {
        panic!("complete");
    };
    assert_eq!(
        resolved.assignments[0].infect,
        Some(InfectDamage {
            creatures_only: false,
            creatures: vec![],
            ..Default::default()
        })
    );
    let committed = event(&engine.state, resolved);
    let mut state = engine.state.clone();
    apply_committed_event(&mut state, &committed).unwrap();
    assert_eq!(state.active_instance().players[&PlayerId(2)].life.get(), 20);
    assert_eq!(
        state.active_instance().players[&PlayerId(2)].counters[&super::POISON_COUNTER].get(),
        2
    );
    let target = state.objects().get(target).unwrap();
    assert!(
        !target
            .counters
            .contains_key(&super::MINUS_ONE_MINUS_ONE_COUNTER)
    );
    let ObjectRole::Permanent(permanent) = &target.role else {
        panic!("permanent");
    };
    // Only a creature has marked damage (rule 120.3e).
    assert_eq!(permanent.damage.marked.get(), 0);
}
