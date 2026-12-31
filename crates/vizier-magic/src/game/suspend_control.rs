//! Clears suspend's haste marker at the first loss of spell or permanent control.

use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use crate::state::{
    CharacteristicRules, MagicEventKind, MagicState, Representation, SUSPEND_CAST,
    derive_controller,
};

type Snapshot = Vec<(ObjectId, PlayerId)>;

pub(super) fn snapshot(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
) -> Result<Snapshot, EngineFault> {
    let mut marked = Vec::new();
    for id in state.objects_cast_with(SUSPEND_CAST) {
        let controller = derive_controller(state, pack.catalog(), rules, id)
            .map_err(|_| EngineFault::Characteristics)?;
        if let Some(controller) = controller {
            marked.push((id, controller));
        }
    }
    Ok(marked)
}

pub(super) fn clear_after_change(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    before: &Snapshot,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut changes = Vec::new();
    for &(id, previous_controller) in before {
        let Some(object) = state.active_object(id) else {
            continue;
        };
        let Representation::CardLike(card) = &object.representation else {
            continue;
        };
        if card.face.cast_method != Some(SUSPEND_CAST) {
            continue;
        }
        let current_controller = derive_controller(state, pack.catalog(), rules, id)
            .map_err(|_| EngineFault::Characteristics)?;
        if current_controller == Some(previous_controller) {
            continue;
        }
        let before = card.face.clone();
        let mut after = before.clone();
        after.cast_method = None;
        changes.push(MagicEventKind::FaceStateChanged {
            object: id,
            before,
            after,
        });
    }
    Ok(changes)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use vizier_core::{CheckedI64, DeterministicRng, EventSeq, MatchId, PlayerId};

    use super::{clear_after_change, snapshot};
    use crate::CardPack;
    use crate::state::{
        CardLikeRepresentation, CardSubstrate, CharacteristicRules, DamageState, FaceOrientation,
        FaceState, MagicEventKind, MagicState, ObjectLineageId, ObjectLocation, ObjectProvenance,
        ObjectRole, ObjectState, PermanentState, Representation, SUSPEND_CAST, Timestamp,
        VirtualObjectKind, ZoneKind,
    };

    pub(crate) fn marker_clears_on_first_control_change() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007264","name":"Generic Suspended Beast","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Beast","oracle_text":"Suspend 1—{G}","power":"3","toughness":"3","keywords":["Suspend"]}"#;
        let pack = CardPack::from_json_lines(source).expect("card pack");
        let definition = pack
            .id_for_oracle("00000000-0000-4000-8000-000000007264")
            .expect("card");
        let face = pack.get(definition).expect("card").default_face;
        let match_id = MatchId([18; 16]);
        let rng = DeterministicRng::new(match_id, [19; 32], 0).snapshot();
        let mut state = MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng)
            .expect("two-player state");
        let game = state.root_game;
        let battlefield = state
            .instances
            .get(game)
            .expect("game")
            .regions
            .iter()
            .find_map(|(id, region)| (region.kind == ZoneKind::Battlefield).then_some(id))
            .expect("battlefield");
        let id = state
            .objects_mut()
            .insert_with(|id| ObjectState {
                id,
                game,
                location: ObjectLocation {
                    region: battlefield,
                    container: None,
                },
                representation: Representation::CardLike(CardLikeRepresentation {
                    substrate: CardSubstrate::Virtual {
                        definition,
                        owner: PlayerId(1),
                        kind: VirtualObjectKind::RulesCreated,
                        created_by: EventSeq(1),
                    },
                    face: FaceState {
                        face,
                        face_down: None,
                        orientation: FaceOrientation::Normal,
                        cast_method: Some(SUSPEND_CAST),
                        mask_payment: None,
                    },
                    copy: None,
                }),
                role: ObjectRole::Permanent(PermanentState {
                    base_controller: PlayerId(1),
                    controlled_since: Timestamp(1),
                    tapped: false,
                    tap_state_epoch: Timestamp(1),
                    phased_out: false,
                    damage: DamageState {
                        marked: CheckedI64::ZERO,
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: Timestamp(1),
                    last_declared_attacker_turn: None,
                }),
                keyword_counter_stamps: None,
                counters: BTreeMap::new(),
                designations: Vec::new().into(),
                provenance: ObjectProvenance {
                    created_by: EventSeq(1),
                    prior_object: None,
                    lineage: ObjectLineageId(1),
                },
                created_at: Timestamp(1),
                entered_location_at: Timestamp(1),
            })
            .expect("object");
        state
            .instances
            .get_mut(game)
            .expect("game")
            .regions
            .get_mut(battlefield)
            .expect("battlefield")
            .loose_objects
            .push(id);
        assert_eq!(state.objects_cast_with(SUSPEND_CAST), vec![id]);
        let fork = state.clone();
        let original = state.objects().get(id).unwrap().clone();
        let other = state
            .objects_mut()
            .insert_with(|other| {
                let mut object = original.clone();
                object.id = other;
                object
            })
            .unwrap();
        state
            .instances
            .get_mut(game)
            .unwrap()
            .regions
            .get_mut(battlefield)
            .unwrap()
            .loose_objects
            .push(other);
        let rules = CharacteristicRules::default();
        let before = snapshot(&state, &pack, &rules).expect("snapshot");
        assert_eq!(before, vec![(id, PlayerId(1)), (other, PlayerId(1))]);
        let ObjectRole::Permanent(permanent) =
            &mut state.objects_mut().get_mut(id).expect("creature").role
        else {
            panic!("permanent")
        };
        permanent.base_controller = PlayerId(2);
        let changes =
            clear_after_change(&state, &pack, &rules, &before).expect("control-loss mutation");
        assert!(matches!(changes.as_slice(),
            [MagicEventKind::FaceStateChanged { object, before, after }]
                if *object == id && before.cast_method == Some(SUSPEND_CAST)
                    && after.cast_method.is_none()
        ));
        let MagicEventKind::FaceStateChanged { after, .. } = &changes[0] else {
            panic!("face mutation")
        };
        let Representation::CardLike(card) =
            &mut state.objects_mut().get_mut(id).unwrap().representation
        else {
            panic!("card")
        };
        card.face = after.clone();
        let ObjectRole::Permanent(permanent) = &mut state.objects_mut().get_mut(id).unwrap().role
        else {
            panic!("permanent")
        };
        permanent.base_controller = PlayerId(1);
        assert!(
            clear_after_change(&state, &pack, &rules, &before)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            snapshot(&state, &pack, &rules).unwrap(),
            vec![(other, PlayerId(1))]
        );
        // A replacement object has the same lineage, but a different incarnation.
        state.objects_mut().remove(other).unwrap();
        let replacement = state
            .objects_mut()
            .insert_with(|replacement| {
                let mut object = original.clone();
                object.id = replacement;
                let ObjectRole::Permanent(permanent) = &mut object.role else {
                    panic!("permanent")
                };
                permanent.base_controller = PlayerId(2);
                object
            })
            .unwrap();
        assert_ne!(replacement, other);
        assert_eq!(state.objects_cast_with(SUSPEND_CAST), vec![replacement]);
        assert_eq!(fork.objects_cast_with(SUSPEND_CAST), vec![id]);
        let restored = MagicState::from_serialization_record(state.serialization_record());
        assert_eq!(restored.objects_cast_with(SUSPEND_CAST), vec![replacement]);
        let face_before = state
            .objects()
            .get(replacement)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .face
            .clone();
        let mut after = face_before.clone();
        after.cast_method = None;
        let event = crate::game::command::boundary_event(
            &state,
            crate::state::RulesSource::Rule(SUSPEND_CAST),
            crate::state::CauseRef::Rule(SUSPEND_CAST),
            None,
            MagicEventKind::FaceStateChanged {
                object: replacement,
                before: face_before,
                after,
            },
        );
        {
            let mut transaction = crate::state::EventTransaction::new(&mut state, 10);
            transaction.stage(&event).unwrap();
            assert!(
                transaction
                    .state()
                    .objects_cast_with(SUSPEND_CAST)
                    .is_empty()
            );
        }
        assert_eq!(state.objects_cast_with(SUSPEND_CAST), vec![replacement]);
        assert!(
            clear_after_change(&state, &pack, &rules, &before)
                .unwrap()
                .is_empty()
        );
    }
}
