use super::*;
use crate::state::{DesignationKindId, DesignationState, StepKind};
use vizier_core::PlayerId;

type Facts = Duration<u8, u16, u32, u64, u8, u8>;

fn durations(game: u8, flow: u8, turn: u64, object: u8, time: u16, event: u32) -> Vec<Facts> {
    let scope = TurnIdRef { game, flow, turn };
    vec![
        Duration::Permanent,
        Duration::UntilEndOfTurn(scope),
        Duration::UntilEndOfCombat(scope),
        Duration::UntilNextTurn {
            game,
            flow,
            player: PlayerId(2),
            created_during: turn,
        },
        Duration::UntilNextStep {
            game,
            flow,
            player: PlayerId(2),
            step: StepKind::Upkeep,
            created_during: turn,
        },
        Duration::ForecastReveal {
            source: object,
            scope,
        },
        Duration::UntilControllerUntap(object),
        Duration::WhileSource(object),
        Duration::WhileSourceRemainsTapped {
            source: object,
            tap_state_epoch: time,
        },
        Duration::UntilEvent(event),
        Duration::Uses(3.into()),
        Duration::WhileSourceControlled(object),
        Duration::DuringNextTurn {
            game,
            flow,
            player: PlayerId(2),
            created_during: turn,
        },
        Duration::UntilOccurrence {
            scope,
            event: vizier_rules::DurationEvent::Planeswalk,
        },
    ]
}

#[test]
fn duration_mapping_preserves_every_form_and_maps_scope_as_a_tuple() {
    for game in [1, 2] {
        let input = durations(game, 5, 7, 3, 9, 11);
        let expected = durations(game + 10, game + 20, 37, 43, 59, 71);
        for (value, expected) in input.iter().zip(expected) {
            let mapped = value
                .try_map_references(
                    |object| Ok::<_, ()>(*object + 40),
                    |time| Ok(*time + 50),
                    |event| Ok(*event + 60),
                    |game, flow, turn| {
                        assert_eq!(*flow, 5);
                        Ok(TurnIdRef {
                            game: *game + 10,
                            flow: *game + 20,
                            turn: *turn + 30,
                        })
                    },
                )
                .unwrap();
            assert_eq!(mapped, expected);
        }
    }
}

#[test]
fn duration_mapping_rejects_missing_bindings_without_fabricating_history() {
    for value in durations(1, 5, 7, 3, 9, 11) {
        let original = value.clone();
        let mapped = value.try_map_references(
            |_| Err::<u8, _>(()),
            |_| Err::<u16, _>(()),
            |_| Err::<u32, _>(()),
            |_, _, _| Err::<TurnIdRef<u8, u8, u64>, _>(()),
        );
        match value {
            Duration::Permanent | Duration::Uses(_) => assert_eq!(mapped.unwrap(), value),
            Duration::UntilEndOfTurn(_)
            | Duration::UntilEndOfCombat(_)
            | Duration::UntilNextTurn { .. }
            | Duration::UntilNextStep { .. }
            | Duration::ForecastReveal { .. }
            | Duration::UntilControllerUntap(_)
            | Duration::WhileSource(_)
            | Duration::WhileSourceControlled(_)
            | Duration::DuringNextTurn { .. }
            | Duration::UntilOccurrence { .. }
            | Duration::MiracleReveal { .. }
            | Duration::WhileSourceRemainsTapped { .. }
            | Duration::UntilEvent(_) => assert!(mapped.is_err()),
        }
        assert_eq!(value, original);
    }
}

#[test]
fn designation_mapping_retains_slot_provenance_and_duration() {
    let value = DesignationState {
        id: 1u8,
        kind: DesignationKindId(5),
        slot: 7,
        value: 19i64,
        source: 2u8,
        created_at: 3u16,
        duration: durations(1, 5, 7, 3, 9, 11).remove(6),
    };
    let original = value.clone();
    let mapped = value
        .try_map_references(
            |id| Ok::<_, ()>(*id + 20),
            |value| Ok(*value),
            |source| Ok(*source + 30),
            |time| Ok(*time + 40),
            |duration| Ok(duration.clone()),
        )
        .unwrap();
    assert_eq!(mapped.id, 21);
    assert_eq!(mapped.kind, value.kind);
    assert_eq!(mapped.slot, 7);
    assert_eq!(mapped.value, 19);
    assert_eq!(mapped.source, 32);
    assert_eq!(mapped.created_at, 43);
    assert_eq!(mapped.duration, value.duration);
    let failed = value.try_map_references(
        |id| Ok(*id),
        |value| Ok(*value),
        |_| Err::<u8, _>(()),
        |_| -> Result<u16, ()> { panic!("no partial continuation") },
        |_| -> Result<Facts, ()> { panic!("no partial continuation") },
    );
    assert!(failed.is_err());
    assert_eq!(value, original);
}

#[test]
fn shared_designation_encoding_matches_state_hash_traversal() {
    use crate::state::{
        AbilityInstanceId, DesignationOccurrenceId, FormatRuleId, ObjectReference, RuleTag,
        RulesSource, Timestamp, TypedValue,
    };
    use vizier_core::{CanonicalEncode, CanonicalHasher, ObjectId};
    let sources = [
        RulesSource::Object(ObjectReference::Live(ObjectId::from_parts(2, 3))),
        RulesSource::Ability(AbilityInstanceId(5)),
        RulesSource::Rule(RuleTag(7)),
        RulesSource::Format(FormatRuleId(11)),
    ];
    for source in sources {
        let designation: DesignationState = DesignationState {
            id: DesignationOccurrenceId(13),
            kind: DesignationKindId(17),
            slot: 19,
            value: TypedValue::Integer(23.into()),
            source,
            created_at: Timestamp(29),
            duration: Duration::Uses(31.into()),
        };
        let mut shared = CanonicalHasher::new(b"designation-parity");
        let mut state = CanonicalHasher::new(b"designation-parity");
        designation.encode_canonical(&mut shared);
        crate::state::hash_entity::hash_designation(&mut state, &designation);
        assert_eq!(shared.finish(), state.finish());
    }
}
