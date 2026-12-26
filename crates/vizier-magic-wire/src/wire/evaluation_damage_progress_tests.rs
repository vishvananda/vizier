use super::*;
use crate::state::{
    DamageEvent, DamageInterception, DamageRecipient, DamageSourceAssignment, EffectId,
    GameInstanceId, ObjectReference,
};
use vizier_core::{CanonicalHasher, ObjectId, PlayerId};

fn fixture() -> DamagePreventionProgress {
    let object = ObjectId::from_parts(1, 1);
    let mut progress = DamagePreventionProgress::new(DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(object),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: GameInstanceId::from_index(0),
                player: PlayerId(1),
                amount: 2_i64.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: vec![],
    });
    let effects = [0, 1, 2].map(|slot| EffectId::from_parts(slot, 1));
    progress.effects = vec![
        (effects[0], DamageEffectRemainder::Removed),
        (
            effects[1],
            DamageEffectRemainder::PreventionShield(3_i64.into()),
        ),
        (
            effects[2],
            DamageEffectRemainder::ReplacementAmount(4_i64.into()),
        ),
    ];
    progress
        .consumed
        .extend(effects.map(DamageInterception::Effect));
    progress.consumed.extend([
        DamageInterception::StaticAbility {
            source: object,
            program: vizier_content_magic::ProgramId::from_index(0),
        },
        DamageInterception::CounterBacked {
            object,
            ability: vizier_content_magic::AbilityDefId::from_index(0),
            counter: CounterKindId(1),
        },
    ]);
    progress
        .counter_changes
        .insert((object, CounterKindId(1)), (3_i64.into(), 1_i64.into()));
    progress.life_gains.insert(PlayerId(1), 2_i64.into());
    progress.choices_applied = 3;
    progress
}

#[test]
fn damage_progress_round_trips_all_applied_facts_and_hashes_each_lane() {
    super::wither_tests::wither_damage_and_pending_prevention_round_trip();
    super::infect_tests::infect_damage_event_and_progress_round_trip();
    super::infect_tests::infect_wire_rejects_duplicate_and_unassigned_creature_recipients();
    let progress = fixture();
    assert!(progress.is_valid());
    assert_eq!(decode(encode(&progress)).unwrap(), progress);
    let hash = |value: &DamagePreventionProgress| {
        let mut hash = CanonicalHasher::new(b"damage-progress-test");
        hash.value(value);
        hash.finish()
    };
    for field in 0..6 {
        let mut changed = progress.clone();
        match field {
            0 => changed.damage.assignments[0].combat = true,
            1 => {
                changed.consumed.pop_first();
            }
            2 => changed.effects[0].1 = DamageEffectRemainder::PreventionShield(1_i64.into()),
            3 => {
                changed.counter_changes.clear();
            }
            4 => {
                changed.life_gains.insert(PlayerId(1), 3_i64.into());
            }
            5 => changed.choices_applied = 2,
            _ => unreachable!(),
        }
        assert_ne!(hash(&changed), hash(&progress), "progress field {field}");
    }
}

#[test]
fn damage_progress_rejects_duplicate_or_unconsumed_changes_and_invalid_amounts() {
    for field in 0..14 {
        let mut value = encode(&fixture());
        match field {
            0 => value.damage = None,
            1 => value.consumed.push(value.consumed[0]),
            2 => value.effects.push(value.effects[0]),
            3 => value.effects[0].effect.as_mut().unwrap().slot = 999,
            4 => {
                value.effects[0].remainder =
                    Some(private::evaluation_damage_effect::Remainder::Removed(false));
            }
            5 => {
                value.effects[1].remainder =
                    Some(private::evaluation_damage_effect::Remainder::PreventionShield(0));
            }
            6 => {
                value.effects[2].remainder =
                    Some(private::evaluation_damage_effect::Remainder::ReplacementAmount(-1));
            }
            7 => value.counters.push(value.counters[0]),
            8 => value.counters[0].after = value.counters[0].before,
            9 => value.counters[0].after = -1,
            10 => value.life_gains.push(value.life_gains[0]),
            11 => value.life_gains[0].amount = 0,
            12 => value.choices_applied = u32::MAX,
            13 => value.counters[0].counter = 999,
            _ => unreachable!(),
        }
        assert!(decode(value).is_err(), "malformed progress field {field}");
    }
}
