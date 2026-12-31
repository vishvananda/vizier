use std::collections::BTreeMap;

use vizier_core::{
    CheckedI64, DeterministicRng, EventSeq, Hash256, MatchId, ObjectId, PlayerId, ValidateDomain,
};

use super::{
    AbilityInstanceId, AttackOrigin, AttackerAssignment, BlockOrigin, BlockStatus,
    BlockerAssignment, CardComponentState, CardLikeRepresentation, CardSubstrate, CauseRef,
    CharacteristicRules, CombatId, CombatStage, CombatState, CommittedEvent, ComponentArrangement,
    ComponentKnowledgeGrant, ComponentOrigin, ComponentOwner, CopyState, DamageState, DefenderRef,
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, EventApplyError,
    EventProvenance, ExtensionRecord, FaceDownCastMana, FaceOrientation, FaceState,
    KnowledgeGrantId, KnowledgeMask, MagicEventKind, MagicState, ManaExpiry, ManaKind, ManaUnit,
    ObjectKnowledgeGrant, ObjectLineageId, ObjectLocation, ObjectProvenance, ObjectReference,
    ObjectRole, ObjectState, PaymentRecord, PendingTrigger, PermanentState, RecordOwner,
    RecordOwnerKind, RecordRetention, RecordSchema, RecordSchemaId, RecordStatus, RegionPlacement,
    RelationEndpoint, RelationKind, RelationSnapshot, RelationState, Representation, RuleTag,
    RulesSource, StackAbilityKind, StackAbilityState, StackChoices, Timestamp, TriggerId,
    TypedValue, ZoneChangeBatch, ZoneChangeContext, ZoneChangeError, ZoneChangeRequest, ZoneKind,
    apply_committed_event, derive_copiable_values, propose_zone_changes,
};
use crate::CardPack;

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

mod meld_tests {
    //! Departure contracts start from a seeded melded permanent; resolution is separate.
    use super::*;
    use std::sync::Arc;
    use vizier_content_magic::CardDefId;

    fn exiled() -> (MagicState, CardPack, [ObjectId; 2], CardDefId) {
        let cards = format!(
            "{CARDS}\n{}",
            include_str!("../../../../fixtures/cards/foundation-meld.jsonl")
        );
        let pack = CardPack::from_json_lines(&cards).unwrap();
        let mut state = new_state();
        let exile = region(&state, ZoneKind::Exile, None);
        let objects = [
            add_card(&mut state, &pack, PlayerId(1), exile),
            add_card(&mut state, &pack, PlayerId(1), exile),
        ];
        for (object, name) in objects
            .into_iter()
            .zip(["Generic Meld Left", "Generic Meld Right"])
        {
            let definition = pack.catalog().id_for_name(name).unwrap();
            let card = state
                .objects()
                .get(object)
                .unwrap()
                .representation
                .card_like()
                .unwrap();
            let component = card.components()[0];
            Arc::make_mut(&mut state.components)
                .get_mut(component)
                .unwrap()
                .definition = definition;
            let Representation::CardLike(card) =
                &mut state.objects_mut().get_mut(object).unwrap().representation
            else {
                unreachable!()
            };
            card.substrate = CardSubstrate::Components {
                definition,
                components: Arc::new(vec![component]),
                arrangement: ComponentArrangement::Single { component },
            };
            card.face.face = pack.catalog().card(definition).unwrap().default_face;
        }
        state.validate().unwrap();
        let result = pack.catalog().id_for_name("Generic Meld Result").unwrap();
        (state, pack, objects, result)
    }

    pub(crate) fn real_exiled_fronts_join_once_and_have_combined_mana_value() {
        for tapped in [false, true] {
            let (mut state, pack, objects, result) = exiled();
            let rules = CharacteristicRules::default();
            let context = ZoneChangeContext {
                catalog: pack.catalog(),
                characteristic_rules: &rules,
            };
            let plan = super::super::propose_meld_join(
                &state,
                &context,
                objects,
                result,
                PlayerId(1),
                tapped,
            )
            .unwrap()
            .unwrap();
            let before = state.clone();
            assert_eq!(
                super::super::propose_meld_join(
                    &state,
                    &context,
                    objects,
                    result,
                    PlayerId(1),
                    tapped
                )
                .unwrap(),
                Some(plan.clone())
            );
            assert_eq!(state, before, "planning reserves no identity or inventory");
            let event = zone_event(&state, plan.retirement);
            let mut creation = event.clone();
            apply_committed_event(&mut state, &event).unwrap();
            creation.sequence = state.next_event;
            creation.provenance.transaction = state.next_transaction;
            creation.kind = plan.creation;
            let MagicEventKind::ObjectCreated { object, .. } = &creation.kind else {
                unreachable!()
            };
            let joined = object.id;
            apply_committed_event(&mut state, &creation).unwrap();
            let object = state.objects().get(joined).unwrap();
            assert!(objects.iter().all(|id| state.objects().get(*id).is_none()));
            let card = object.representation.card_like().unwrap();
            assert_eq!(card.card_definition(), Some(result));
            assert_eq!(card.components().len(), 2);
            assert!(
                card.components().iter().all(|id| state
                    .components
                    .get(*id)
                    .unwrap()
                    .current_object
                    == Some(joined))
            );
            assert!(
                state
                    .active_instance()
                    .players
                    .get(&PlayerId(1))
                    .unwrap()
                    .outside_game
                    .is_empty()
            );
            assert!(
                matches!(&object.role, ObjectRole::Permanent(permanent) if permanent.tapped == tapped)
            );
            state.validate().unwrap();
            crate::game::assert_combined_value(&state, &pack, &rules, joined);
        }
    }

    #[test]
    fn meld_join_requires_the_current_exiled_incarnations() {
        let (mut state, pack, objects, result) = exiled();
        let rules = CharacteristicRules::default();
        let context = ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &rules,
        };
        let mut partner = objects[1];
        for (zone, player) in [(ZoneKind::Hand, Some(PlayerId(1))), (ZoneKind::Exile, None)] {
            let batch = propose_zone_changes(
                &state,
                &context,
                &[ZoneChangeRequest::move_to(
                    partner,
                    state.root_game,
                    region(&state, zone, player),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )],
            )
            .unwrap();
            partner = batch.transitions[0].successors[0].object.id;
            let event = zone_event(&state, batch);
            apply_committed_event(&mut state, &event).unwrap();
            assert!(
                super::super::propose_meld_join(
                    &state,
                    &context,
                    objects,
                    result,
                    PlayerId(1),
                    false,
                )
                .unwrap()
                .is_none(),
                "an old partner handle must never recover its authority"
            );
        }
        assert_ne!(partner, objects[1]);
        assert!(
            super::super::propose_meld_join(
                &state,
                &context,
                [objects[0], partner],
                result,
                PlayerId(1),
                false,
            )
            .unwrap()
            .is_some(),
            "a fresh independent meld can select the current front"
        );
        state.validate().unwrap();
    }

    pub(crate) fn unrelated_physical_front_cannot_join_even_with_a_copied_name() {
        for kind in [ZoneKind::Hand, ZoneKind::Graveyard, ZoneKind::Library] {
            let (mut state, pack, objects, result) = exiled();
            let rules = CharacteristicRules::default();
            let context = ZoneChangeContext {
                catalog: pack.catalog(),
                characteristic_rules: &rules,
            };
            let redirected = propose_zone_changes(
                &state,
                &context,
                &[ZoneChangeRequest::move_to(
                    objects[1],
                    state.active_game_id(),
                    region(&state, kind, Some(PlayerId(1))),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )],
            )
            .unwrap();
            let successor = redirected.transitions[0].successors[0].object.id;
            let event = zone_event(&state, redirected);
            apply_committed_event(&mut state, &event).unwrap();
            assert!(
                super::super::propose_meld_join(
                    &state,
                    &context,
                    [objects[0], successor],
                    result,
                    PlayerId(1),
                    false
                )
                .unwrap()
                .is_none(),
                "a redirected physical front in {kind:?} cannot join its exiled partner"
            );
        }
        let (mut state, pack, objects, result) = exiled();
        let context = ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        };
        assert!(
            super::super::propose_meld_join(
                &state,
                &context,
                [objects[0]; 2],
                result,
                PlayerId(1),
                false
            )
            .unwrap()
            .is_none()
        );
        assert!(
            super::super::propose_meld_join(&state, &context, objects, result, PlayerId(2), false)
                .unwrap()
                .is_none()
        );
        let card = state
            .objects()
            .get(objects[1])
            .unwrap()
            .representation
            .card_like()
            .unwrap();
        let component = card.components()[0];
        Arc::make_mut(&mut state.components)
            .get_mut(component)
            .unwrap()
            .definition = pack.id_for_oracle(BEARS).unwrap();
        assert!(
            super::super::propose_meld_join(&state, &context, objects, result, PlayerId(1), false)
                .unwrap()
                .is_none()
        );
    }

    fn melded() -> (MagicState, CardPack, ObjectId, [CardDefId; 2]) {
        let cards = format!(
            "{CARDS}\n{}",
            include_str!("../../../../fixtures/cards/foundation-meld.jsonl")
        );
        let pack = CardPack::from_json_lines(&cards).unwrap();
        let mut state = new_state();
        let battlefield = region(&state, ZoneKind::Battlefield, None);
        let first = add_card(&mut state, &pack, PlayerId(1), battlefield);
        let second = add_card(&mut state, &pack, PlayerId(1), battlefield);
        for object in [first, second] {
            state.objects_mut().get_mut(object).unwrap().role = permanent(PlayerId(1));
        }
        let left = pack.catalog().id_for_name("Generic Meld Left").unwrap();
        let right = pack.catalog().id_for_name("Generic Meld Right").unwrap();
        let result = pack.catalog().id_for_name("Generic Meld Result").unwrap();
        let components = [first, second].map(|object| {
            state
                .objects()
                .get(object)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .components()[0]
        });
        let context = ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        };
        let retirement =
            propose_zone_changes(&state, &context, &[ZoneChangeRequest::retire(second)]).unwrap();
        let event = zone_event(&state, retirement);
        apply_committed_event(&mut state, &event).unwrap();
        state
            .instances
            .get_mut(state.root_game)
            .unwrap()
            .players
            .get_mut(&PlayerId(1))
            .unwrap()
            .outside_game
            .retain(|component| *component != components[1]);
        for (component, definition) in components.iter().zip([left, right]) {
            let physical = Arc::make_mut(&mut state.components)
                .get_mut(*component)
                .unwrap();
            physical.definition = definition;
            physical.current_object = Some(first);
        }
        let object = state.objects_mut().get_mut(first).unwrap();
        let Representation::CardLike(card) = &mut object.representation else {
            unreachable!()
        };
        card.substrate = CardSubstrate::Components {
            definition: result,
            components: Arc::new(components.to_vec()),
            arrangement: ComponentArrangement::Melded { result },
        };
        card.face.face = pack.catalog().card(result).unwrap().default_face;
        object.role = permanent(PlayerId(1));
        state.validate().expect("seeded melded state");
        (state, pack, first, [left, right])
    }

    pub(crate) fn departure_separates_both_physical_fronts_in_each_ordinary_zone() {
        for zone in [
            ZoneKind::Hand,
            ZoneKind::Graveyard,
            ZoneKind::Exile,
            ZoneKind::Library,
        ] {
            let (mut state, pack, object, definitions) = melded();
            let player = (zone != ZoneKind::Exile).then_some(PlayerId(1));
            let destination = region(&state, zone, player);
            let context = ZoneChangeContext {
                catalog: pack.catalog(),
                characteristic_rules: &CharacteristicRules::default(),
            };
            let batch = propose_zone_changes(
                &state,
                &context,
                &[ZoneChangeRequest::move_to(
                    object,
                    state.root_game,
                    destination,
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )],
            )
            .unwrap();
            assert_eq!(batch.transitions.len(), 1, "one permanent leaves");
            assert_eq!(batch.transitions[0].successors.len(), 2, "two cards arrive");
            let ids: Vec<_> = batch.transitions[0]
                .successors
                .iter()
                .map(|successor| successor.object.id)
                .collect();
            let event = zone_event(&state, batch);
            apply_committed_event(&mut state, &event).unwrap();
            assert!(state.objects().get(object).is_none());
            for (id, definition) in ids.iter().zip(definitions) {
                let successor = state.objects().get(*id).unwrap();
                assert_eq!(successor.location, destination);
                let card = successor.representation.card_like().unwrap();
                assert_eq!(card.card_definition(), Some(definition));
                assert_eq!(
                    card.face.face,
                    pack.catalog().card(definition).unwrap().default_face
                );
                assert_eq!(card.face.orientation, FaceOrientation::Normal);
                assert!(card.copy.is_none());
                assert_eq!(card.components().len(), 1);
                assert_eq!(
                    state
                        .components
                        .get(card.components()[0])
                        .unwrap()
                        .current_object,
                    Some(*id)
                );
            }
            state.validate().unwrap();
        }
    }

    pub(crate) fn wrong_physical_pair_cannot_be_split_as_a_meld() {
        let (mut state, pack, object, definitions) = melded();
        let component = state
            .objects()
            .get(object)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .components()[1];
        Arc::make_mut(&mut state.components)
            .get_mut(component)
            .unwrap()
            .definition = definitions[0];
        let context = ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        };
        assert_eq!(
            propose_zone_changes(
                &state,
                &context,
                &[ZoneChangeRequest::move_to(
                    object,
                    state.root_game,
                    region(&state, ZoneKind::Graveyard, Some(PlayerId(1))),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )]
            ),
            Err(ZoneChangeError::ComponentMismatch)
        );
    }
}

#[path = "mutated_components_tests.rs"]
mod mutate_tests;

#[path = "transition_retirement_tests.rs"]
mod retirement;

#[path = "transition_library_tests.rs"]
mod library;

#[path = "transition_kernel_tests.rs"]
mod kernel;

fn new_state() -> MagicState {
    let match_id = MatchId([1; 16]);
    let rng = DeterministicRng::new(match_id, [2; 32], 0).snapshot();
    MagicState::new_two_player(match_id, [PlayerId(1), PlayerId(2)], rng).expect("two-player state")
}

fn region(state: &MagicState, kind: ZoneKind, player: Option<PlayerId>) -> ObjectLocation {
    let instance = state.instances.get(state.root_game).expect("root game");
    let region = instance
        .regions
        .iter()
        .find_map(|(id, region)| {
            let scope_matches = match (region.scope, player) {
                (super::RegionScope::Player(actual), Some(expected)) => actual == expected,
                (super::RegionScope::Shared, None) => true,
                _ => false,
            };
            (region.kind == kind && scope_matches).then_some(id)
        })
        .expect("region");
    ObjectLocation {
        region,
        container: None,
    }
}

fn add_card(
    state: &mut MagicState,
    pack: &CardPack,
    owner: PlayerId,
    location: ObjectLocation,
) -> ObjectId {
    let definition = pack.id_for_oracle(BEARS).expect("Bears definition");
    let face = pack.get(definition).expect("Bears card").default_face;
    let component = std::sync::Arc::make_mut(&mut state.components)
        .insert_with(|id| CardComponentState {
            id,
            owner: ComponentOwner::Player(owner),
            definition,
            origin: ComponentOrigin::OutsideGame,
            current_object: None,
            designations: Vec::new(),
        })
        .expect("component");
    let game = state.root_game;
    let object = state
        .objects_mut()
        .insert_with(|id| ObjectState {
            id,
            game,
            location,
            representation: Representation::CardLike(CardLikeRepresentation {
                substrate: CardSubstrate::Components {
                    definition,
                    components: std::sync::Arc::new(vec![component]),
                    arrangement: ComponentArrangement::Single { component },
                },
                face: FaceState {
                    face,
                    face_down: None,
                    orientation: FaceOrientation::Normal,
                    cast_method: None,
                    mask_payment: None,
                },
                copy: None,
            }),
            role: ObjectRole::ZoneCard,
            keyword_counter_stamps: None,
            counters: BTreeMap::from([(super::CounterKindId(1), CheckedI64::new(2))]),
            designations: Vec::new().into(),
            provenance: ObjectProvenance {
                created_by: EventSeq(0),
                prior_object: None,
                lineage: ObjectLineageId(1),
            },
            created_at: Timestamp(0),
            entered_location_at: Timestamp(0),
        })
        .expect("object");
    std::sync::Arc::make_mut(&mut state.components)
        .get_mut(component)
        .expect("component")
        .current_object = Some(object);
    state
        .instances
        .get_mut(game)
        .expect("root game")
        .regions
        .get_mut(location.region)
        .expect("region")
        .loose_objects
        .push(object);
    object
}

fn permanent(player: PlayerId) -> ObjectRole {
    ObjectRole::Permanent(PermanentState {
        base_controller: player,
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
    })
}

fn add_floating_mana(state: &mut MagicState, player: PlayerId, source: ObjectId) {
    let produced_by = state.next_event;
    state
        .instances
        .get_mut(state.root_game)
        .expect("game")
        .players
        .get_mut(&player)
        .expect("player")
        .mana
        .push(ManaUnit {
            kind: ManaKind::Black,
            amount: 3_i64.into(),
            source: ObjectReference::Live(source),
            produced_by,
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        });
}

#[test]
fn zone_change_rewrites_stack_and_pending_trigger_captures_to_lki() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mut state = new_state();
    let battlefield = region(&state, ZoneKind::Battlefield, None);
    let graveyard = region(&state, ZoneKind::Graveyard, Some(PlayerId(1)));
    let stack = ObjectLocation {
        region: state
            .instances
            .get(state.root_game)
            .expect("game")
            .flows
            .iter()
            .next()
            .expect("flow")
            .1
            .stack
            .region,
        container: None,
    };
    let old = add_card(&mut state, &pack, PlayerId(1), battlefield);
    state.objects_mut().get_mut(old).expect("card").role = permanent(PlayerId(1));
    let definition = vizier_content_magic::AbilityDefId::from_index(0);
    let program = vizier_content_magic::ProgramId::from_index(0);
    state
        .instances
        .get_mut(state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .designations
        .push(DesignationState {
            id: DesignationOccurrenceId(1),
            kind: DesignationKindId(2),
            slot: 0,
            value: TypedValue::AbilityDefinition(definition),
            source: RulesSource::Object(ObjectReference::Live(old)),
            created_at: Timestamp(0),
            duration: Duration::Permanent,
        });
    let game = state.root_game;
    let ability = state
        .objects_mut()
        .insert_with(|id| ObjectState {
            id,
            game,
            location: stack,
            representation: Representation::Ability {
                instance: AbilityInstanceId(1),
                definition,
                source: ObjectReference::Live(old),
            },
            role: ObjectRole::StackAbility(vizier_core::Shared::new(StackAbilityState {
                is_copy: false,
                instance: AbilityInstanceId(1),
                owner: PlayerId(1),
                controller: PlayerId(1),
                kind: StackAbilityKind::Triggered {
                    trigger: TriggerId(1),
                },
                definition,
                source: ObjectReference::Live(old),
                captured: vec![TypedValue::Object(ObjectReference::Live(old))],
                program,
                choices: StackChoices {
                    ordered_objects: vec![ObjectReference::Live(old)],
                    ..StackChoices::default()
                },
                activation_cost: None,
                source_tap_epoch: None,
                source_control_epoch: None,
                payment: PaymentRecord {
                    payments: Vec::new(),
                },
                created_by: EventSeq(0),
            })),
            keyword_counter_stamps: None,
            counters: BTreeMap::new(),
            designations: Vec::new().into(),
            provenance: ObjectProvenance {
                created_by: EventSeq(0),
                prior_object: None,
                lineage: ObjectLineageId(2),
            },
            created_at: Timestamp(0),
            entered_location_at: Timestamp(0),
        })
        .expect("stack ability");
    state
        .instances
        .get_mut(state.root_game)
        .expect("game")
        .regions
        .get_mut(stack.region)
        .expect("stack")
        .loose_objects
        .push(ability);
    state.next_trigger = TriggerId(3);
    let flow = state
        .instances
        .get_mut(state.root_game)
        .expect("game")
        .flows
        .iter_mut()
        .next()
        .expect("flow")
        .1;
    flow.pending_triggers.push_back(PendingTrigger {
        origin: crate::state::PendingTriggerOrigin::Card {
            ability: definition,
            program: vizier_content_magic::ProgramId::from_index(0),
            source: ObjectReference::Live(old),
        },
        id: TriggerId(2),

        placement: crate::state::TriggerPlacement::Ready,

        controller: PlayerId(1),
        caused_by: EventSeq(0),
        captured: vec![TypedValue::Object(ObjectReference::Live(old))],
    });
    flow.stack.resolving = Some(ObjectReference::Live(ability));
    flow.stack.resolving_since = Some(Timestamp(0));
    flow.stack.resolving_draw_floor = Some(0);
    let batch = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::move_to(
            old,
            state.root_game,
            graveyard,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
    )
    .expect("zone change");
    let lki = batch.transitions[0].last_known.id;
    let event = zone_event(&state, batch);
    apply_committed_event(&mut state, &event).expect("apply zone change");
    let ObjectRole::StackAbility(stack_ability) =
        &state.objects().get(ability).expect("ability").role
    else {
        panic!("stack ability");
    };
    let expected = ObjectReference::LastKnown(lki);
    assert_eq!(stack_ability.source, expected);
    assert_eq!(
        stack_ability.choices.ordered_objects,
        vec![expected.clone()]
    );
    assert_eq!(
        stack_ability.captured,
        vec![TypedValue::Object(expected.clone())]
    );
    let pending = state
        .instances
        .get(state.root_game)
        .expect("game")
        .flows
        .iter()
        .next()
        .expect("flow")
        .1
        .pending_triggers
        .front()
        .expect("pending trigger");
    assert_eq!(pending.origin.source(), Some(&expected));
    assert_eq!(pending.captured, vec![TypedValue::Object(expected.clone())]);
    let designation = state
        .instances
        .get(state.root_game)
        .expect("game")
        .players
        .get(&PlayerId(1))
        .expect("player")
        .designations
        .first()
        .expect("activation designation");
    assert_eq!(designation.value, TypedValue::AbilityDefinition(definition));
    assert_eq!(designation.source, RulesSource::Object(expected));
    state.validate().expect("valid state");
    retirement::assert_retained_resolution(&state, &pack, ability);
}

#[test]
fn zone_change_snapshots_combat_opponents_for_last_known_queries() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mut state = new_state();
    let battlefield = region(&state, ZoneKind::Battlefield, None);
    let graveyard = region(&state, ZoneKind::Graveyard, Some(PlayerId(1)));
    let attacker = add_card(&mut state, &pack, PlayerId(1), battlefield);
    let blocker = add_card(&mut state, &pack, PlayerId(2), battlefield);
    let flow = state
        .instances
        .get_mut(state.root_game)
        .expect("game")
        .flows
        .iter_mut()
        .next()
        .expect("flow")
        .1;
    flow.combat = Some(
        CombatState {
            id: CombatId(1),
            phase_owner: PlayerId(1),
            attacking_players: vec![PlayerId(1)],
            defending_players: vec![PlayerId(2)],
            declared_defenders: std::collections::BTreeSet::new(),
            player_attacks: std::collections::BTreeSet::new(),
            had_attackers: true,
            stage: CombatStage::BlockersDeclared,
            attackers: vec![AttackerAssignment {
                attacker,
                controller: PlayerId(1),
                origin: AttackOrigin::Declared,
                declared_defender: DefenderRef::Player(PlayerId(2)),
                current_defender: Some(DefenderRef::Player(PlayerId(2))),
                defending_player: PlayerId(2),
                declared_at: EventSeq(0),
                block_status: BlockStatus::BecameBlocked { event: EventSeq(0) },
                band: None,
                blockers_seen: [ObjectReference::Live(blocker)].into(),
            }],
            blockers: vec![BlockerAssignment {
                blocker,
                controller: PlayerId(2),
                attackers: vec![attacker],
                origin: BlockOrigin::Declared,
                declared_at: EventSeq(0),
            }],
            damage_step: None,
        }
        .into(),
    );

    let batch = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::move_to(
            attacker,
            state.root_game,
            graveyard,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
    )
    .expect("zone change");

    assert!(
        batch.transitions[0]
            .last_known
            .relations
            .contains(&RelationSnapshot {
                kind: RelationKind::CombatOpponent,
                from: RelationEndpoint::Object(attacker),
                to: RelationEndpoint::Object(blocker),
            })
    );
}

#[test]
fn retained_disclosure_captures_only_active_full_object_grants() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    for (facts, expired, disclosed) in [
        (KnowledgeMask::ALL, false, true),
        (KnowledgeMask::ALL, true, false),
        (KnowledgeMask::DEFINITION, false, false),
    ] {
        let mut state = new_state();
        let hand = region(&state, ZoneKind::Hand, Some(PlayerId(2)));
        let battlefield = region(&state, ZoneKind::Battlefield, None);
        let object = add_card(&mut state, &pack, PlayerId(2), hand);
        let address = state.active_flow_address();
        let game = state.instances.get_mut(address.game).unwrap();
        let flow = game.flows.get_mut(address.flow).unwrap();
        let duration = Duration::UntilEndOfTurn(super::TurnIdRef {
            game: address.game,
            flow: address.flow,
            turn: flow.turn.turn,
        });
        if expired {
            flow.turn.turn.0 += 1;
        }
        game.knowledge
            .viewers
            .get_mut(&PlayerId(1))
            .unwrap()
            .object_grants
            .push(ObjectKnowledgeGrant {
                id: KnowledgeGrantId(1),
                game: address.game,
                object,
                facts,
                source: RulesSource::Rule(RuleTag(1)),
                created_at: Timestamp(0),
                duration,
            });
        let batch = propose_zone_changes(
            &state,
            &ZoneChangeContext {
                catalog: pack.catalog(),
                characteristic_rules: &CharacteristicRules::default(),
            },
            &[ZoneChangeRequest::move_to(
                object,
                address.game,
                battlefield,
                RegionPlacement::Top,
                permanent(PlayerId(2)),
            )],
        )
        .unwrap();
        let retained = batch.transitions[0].last_known.clone();
        assert_eq!(
            retained.visibility,
            super::VisibilityScope::Players(if disclosed {
                vec![PlayerId(1), PlayerId(2)]
            } else {
                vec![PlayerId(2)]
            })
        );
        let event = zone_event(&state, batch);
        apply_committed_event(&mut state, &event).unwrap();
        assert_eq!(
            state.last_known.get(retained.id).unwrap().visibility,
            retained.visibility
        );
        assert!(
            state.active_instance().knowledge.viewers[&PlayerId(1)]
                .object_grants
                .is_empty()
        );
    }
}

#[test]
fn zone_change_rekeys_object_and_records_lki() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mut state = new_state();
    let hand = region(&state, ZoneKind::Hand, Some(PlayerId(1)));
    let battlefield = region(&state, ZoneKind::Battlefield, None);
    let old = add_card(&mut state, &pack, PlayerId(1), hand);
    add_floating_mana(&mut state, PlayerId(1), old);
    let Representation::CardLike(card) = &state.objects().get(old).expect("card").representation
    else {
        panic!("card-like object");
    };
    let CardSubstrate::Components { components, .. } = &card.substrate else {
        panic!("component card");
    };
    let component = components[0];
    let old_snapshot = state.objects().get(old).expect("old object").clone();
    let game = state.root_game;
    let knowledge = state
        .instances
        .get_mut(game)
        .expect("game")
        .knowledge
        .viewers
        .get_mut(&PlayerId(2))
        .expect("viewer");
    knowledge.object_grants.push(ObjectKnowledgeGrant {
        id: KnowledgeGrantId(10),
        game,
        object: old,
        facts: KnowledgeMask(3),
        source: RulesSource::Object(ObjectReference::Live(old)),
        created_at: Timestamp(0),
        duration: Duration::Permanent,
    });
    knowledge.component_grants.push(ComponentKnowledgeGrant {
        id: KnowledgeGrantId(11),
        game,
        component,
        facts: KnowledgeMask(3),
        source: RulesSource::Object(ObjectReference::Live(old)),
        created_at: Timestamp(0),
        duration: Duration::Permanent,
    });
    for (index, retention) in [
        RecordRetention::FollowObjectZoneChange,
        RecordRetention::OwnerLifetime,
        RecordRetention::TombstoneWithOwner,
    ]
    .into_iter()
    .enumerate()
    {
        let schema_id = RecordSchemaId(u32::try_from(index + 1).expect("schema ID"));
        let extension_hash = Hash256([u8::try_from(index + 1).expect("hash byte"); 32]);
        state.header.extension_hashes.push(extension_hash);
        std::sync::Arc::make_mut(&mut state.record_schemas).insert(
            schema_id,
            RecordSchema {
                id: schema_id,
                version: 1,
                extension_hash,
                content_hash: Hash256([u8::try_from(index + 10).expect("hash byte"); 32]),
                allowed_owners: vec![RecordOwnerKind::Object],
                fields: Vec::new(),
                retention,
            },
        );
        state
            .records_mut()
            .insert_with(|id| ExtensionRecord {
                id,
                game,
                schema: schema_id,
                owner: RecordOwner::Object(old),
                fields: Vec::new(),
                status: RecordStatus::Live,
            })
            .expect("record");
    }
    let relation = state
        .relations_mut()
        .insert_with(|id| RelationState {
            id,
            game,
            kind: RelationKind::Protector,
            from: RelationEndpoint::Object(old),
            to: RelationEndpoint::Player(PlayerId(2)),
            source: RulesSource::Rule(RuleTag(1)),
            created_at: Timestamp(0),
            duration: Duration::Permanent,
        })
        .expect("relation");
    state.validate().expect("valid setup");
    let rules = CharacteristicRules::default();
    let mut batch = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &rules,
        },
        &[ZoneChangeRequest::move_to(
            old,
            state.root_game,
            battlefield,
            RegionPlacement::Top,
            permanent(PlayerId(1)),
        )],
    )
    .expect("zone-change proposal");
    assert!(batch.simultaneous);
    assert_eq!(batch.transitions[0].from.index, 0);
    assert_eq!(batch.transitions[0].successors[0].to.index, 0);
    assert_eq!(batch.relations.len(), 1);
    assert_eq!(batch.relations[0].old_relation, relation);
    assert!(batch.relations[0].new_relation.is_none());
    assert_eq!(batch.records.len(), 3);
    let new = batch.transitions[0].successors[0].object.id;
    let retained_relation = super::RelationId::from_parts(relation.slot, relation.generation + 1);
    let mut retained = batch.relations[0].before.clone();
    retained.id = retained_relation;
    retained.from = RelationEndpoint::Object(new);
    batch.relations[0].new_relation = Some(retained);

    let event = zone_event(&state, batch);
    apply_committed_event(&mut state, &event).expect("zone change");

    assert!(state.objects().get(old).is_none());
    assert!(state.objects().get(new).is_some());
    assert!(
        state
            .objects()
            .get(new)
            .expect("new object")
            .counters
            .is_empty()
    );
    assert_eq!(state.last_known.len(), 1);
    assert_eq!(
        state.instances.get(state.root_game).expect("game").players[&PlayerId(1)].mana[0].source,
        ObjectReference::LastKnown(state.last_known.iter().next().expect("LKI").0)
    );
    let last_known = state.last_known.iter().next().expect("LKI").1;
    assert_eq!(last_known.object, old_snapshot);
    assert_eq!(
        last_known.visibility,
        super::VisibilityScope::Players(vec![PlayerId(1)])
    );
    assert_eq!(
        last_known.object.counters[&super::CounterKindId(1)],
        CheckedI64::new(2)
    );
    assert_eq!(last_known.relations.len(), 1);
    assert!(state.relations().get(relation).is_none());
    assert!(state.relations().get(retained_relation).is_some());
    let knowledge = &state
        .instances
        .get(state.root_game)
        .expect("game")
        .knowledge
        .viewers[&PlayerId(2)];
    assert!(knowledge.object_grants.is_empty());
    assert_eq!(knowledge.component_grants.len(), 1);
    assert_eq!(
        knowledge.component_grants[0].source,
        RulesSource::Object(ObjectReference::LastKnown(
            state.last_known.iter().next().expect("LKI").0
        ))
    );
    let records = state.records().values().collect::<Vec<_>>();
    assert_eq!(records[0].owner, RecordOwner::Object(new));
    assert_eq!(records[0].status, RecordStatus::Live);
    assert!(matches!(records[1].status, RecordStatus::Tombstone { .. }));
    assert!(matches!(records[2].status, RecordStatus::Tombstone { .. }));
    assert_eq!(
        state
            .last_known
            .iter()
            .next()
            .expect("LKI")
            .1
            .object
            .location,
        hand
    );
    assert_eq!(
        state
            .instances
            .get(state.root_game)
            .expect("game")
            .regions
            .get(battlefield.region)
            .expect("battlefield")
            .loose_objects,
        vec![new]
    );
    state.validate().expect("valid transition");
}

#[test]
fn retirement_records_lki_without_a_successor() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mut state = new_state();
    let hand = region(&state, ZoneKind::Hand, Some(PlayerId(1)));
    let old = add_card(&mut state, &pack, PlayerId(1), hand);
    let component = match &state.objects().get(old).expect("card").representation {
        Representation::CardLike(card) => card.components()[0],
        Representation::Ability { .. }
        | Representation::InherentAbility(_)
        | Representation::Emblem { .. } => {
            panic!("card-like object")
        }
    };
    let batch = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::retire(old)],
    )
    .expect("retirement proposal");
    assert!(batch.transitions[0].successors.is_empty());

    let event = zone_event(&state, batch);
    apply_committed_event(&mut state, &event).expect("retirement");

    assert!(state.objects().get(old).is_none());
    assert_eq!(
        state
            .components
            .get(component)
            .expect("component")
            .current_object,
        None
    );
    assert_eq!(state.last_known.len(), 1);
    assert_eq!(
        state.outside_component_pool(state.root_game, component),
        Some((state.root_game, PlayerId(1)))
    );
    assert!(
        state
            .instances
            .get(state.root_game)
            .expect("game")
            .regions
            .get(hand.region)
            .expect("hand")
            .loose_objects
            .is_empty()
    );
    state.validate().expect("valid retirement");
}

#[test]
fn zone_change_rewrites_copy_source_to_last_known_information() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mut state = new_state();
    let hand = region(&state, ZoneKind::Hand, Some(PlayerId(1)));
    let battlefield = region(&state, ZoneKind::Battlefield, None);
    let source = add_card(&mut state, &pack, PlayerId(1), hand);
    let copy = add_card(&mut state, &pack, PlayerId(1), hand);
    let copiable = derive_copiable_values(
        &state,
        pack.catalog(),
        &CharacteristicRules::default(),
        source,
    )
    .expect("copiable values");
    let Representation::CardLike(card) = &mut state
        .objects_mut()
        .get_mut(copy)
        .expect("copy object")
        .representation
    else {
        panic!("card-like copy");
    };
    card.copy = Some(Box::new(CopyState {
        copiable,
        copied_from: ObjectReference::Live(source),
        creator: None,
        established_at: Timestamp(0),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));
    state.validate().expect("valid copy setup");

    let batch = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::move_to(
            source,
            state.root_game,
            battlefield,
            RegionPlacement::Top,
            permanent(PlayerId(1)),
        )],
    )
    .expect("zone-change proposal");
    let event = zone_event(&state, batch);
    apply_committed_event(&mut state, &event).expect("zone change");

    let last_known = state.last_known.iter().next().expect("LKI").0;
    let Representation::CardLike(card) = &state.objects().get(copy).expect("copy").representation
    else {
        panic!("card-like copy");
    };
    assert_eq!(
        card.copy.as_ref().expect("copy state").copied_from,
        ObjectReference::LastKnown(last_known)
    );
    state.validate().expect("valid transitioned copy");
}

#[test]
fn one_old_object_can_split_into_component_successors() {
    vizier_engine_testkit::component_join::check_component_join_contract();
    meld_tests::real_exiled_fronts_join_once_and_have_combined_mana_value();
    meld_tests::unrelated_physical_front_cannot_join_even_with_a_copied_name();
    meld_tests::departure_separates_both_physical_fronts_in_each_ordinary_zone();
    meld_tests::wrong_physical_pair_cannot_be_split_as_a_meld();
    mutate_tests::merge_preserves_identity_and_separates_components();
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mut state = new_state();
    let hand = region(&state, ZoneKind::Hand, Some(PlayerId(1)));
    let battlefield = region(&state, ZoneKind::Battlefield, None);
    let old = add_card(&mut state, &pack, PlayerId(1), hand);
    let first = match &state.objects().get(old).expect("card").representation {
        Representation::CardLike(card) => card.components()[0],
        Representation::Ability { .. }
        | Representation::InherentAbility(_)
        | Representation::Emblem { .. } => {
            panic!("card-like object")
        }
    };
    let definition = state.components.get(first).expect("component").definition;
    let second = std::sync::Arc::make_mut(&mut state.components)
        .insert_with(|id| CardComponentState {
            id,
            owner: ComponentOwner::Player(PlayerId(1)),
            definition,
            origin: ComponentOrigin::OutsideGame,
            current_object: Some(old),
            designations: Vec::new(),
        })
        .expect("second component");
    let Representation::CardLike(card) = &mut state
        .objects_mut()
        .get_mut(old)
        .expect("old object")
        .representation
    else {
        panic!("card-like object");
    };
    let CardSubstrate::Components {
        components,
        arrangement,
        ..
    } = &mut card.substrate
    else {
        panic!("component substrate");
    };
    std::sync::Arc::make_mut(components).push(second);
    *arrangement = ComponentArrangement::Merged { top: first };
    state.validate().expect("valid merged object");

    let mut batch = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::move_to(
            old,
            state.root_game,
            battlefield,
            RegionPlacement::Top,
            permanent(PlayerId(1)),
        )],
    )
    .expect("zone proposal");
    let second_object = state.objects().next_ids(1).expect("next object")[0];
    let mut successor = batch.transitions[0].successors[0].clone();
    set_single_component(&mut batch.transitions[0].successors[0], first);
    successor.object.id = second_object;
    successor.to.index = 1;
    set_single_component(&mut successor, second);
    batch.transitions[0].successors.push(successor);

    let event = zone_event(&state, batch);
    apply_committed_event(&mut state, &event).expect("split transition");

    let first_object = state.components.get(first).expect("first").current_object;
    assert!(first_object.is_some());
    assert_eq!(
        state.components.get(second).expect("second").current_object,
        Some(second_object)
    );
    assert_ne!(first_object, Some(second_object));
    state.validate().expect("valid split state");
}

#[test]
fn zone_cards_reset_face_orientation_when_leaving_the_battlefield() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    for orientation in [FaceOrientation::Transformed, FaceOrientation::Flipped] {
        let definition = pack.id_for_oracle(BEARS).unwrap();
        let mut catalog = pack.catalog().clone();
        let default_face = catalog.card(definition).unwrap().default_face;
        let mut back = catalog.face(default_face).unwrap().clone();
        back.id = vizier_content_magic::FaceDefId::from_index(
            u32::try_from(catalog.faces.len()).unwrap(),
        );
        back.power = Some(vizier_content_magic::NumberExpr::Constant(7));
        let back_face = back.id;
        catalog.faces.push(back);
        let definition = &mut catalog.cards[usize::try_from(definition.index()).unwrap()];
        definition.faces.push(back_face);
        definition.layout = if orientation == FaceOrientation::Transformed {
            vizier_content_magic::Layout::Transform
        } else {
            vizier_content_magic::Layout::Flip
        };
        for destination in [
            ZoneKind::Hand,
            ZoneKind::Library,
            ZoneKind::Graveyard,
            ZoneKind::Exile,
        ] {
            let mut state = new_state();
            let battlefield = region(&state, ZoneKind::Battlefield, None);
            let object = add_card(&mut state, &pack, PlayerId(1), battlefield);
            let card = state.objects_mut().get_mut(object).unwrap();
            card.role = permanent(PlayerId(1));
            let Representation::CardLike(card) = &mut card.representation else {
                panic!("card");
            };
            card.face.face = back_face;
            card.face.orientation = orientation;
            card.face.cast_method = Some(RuleTag(729));
            card.face.mask_payment = Some(Box::new(vec![FaceDownCastMana {
                kind: ManaKind::Blue,
                amount: CheckedI64::new(4),
                snow: false,
                restrictions: Vec::new(),
            }]));
            let location = region(
                &state,
                destination,
                (destination != ZoneKind::Exile).then_some(PlayerId(1)),
            );
            let batch = propose_zone_changes(
                &state,
                &ZoneChangeContext {
                    catalog: &catalog,
                    characteristic_rules: &CharacteristicRules::default(),
                },
                &[ZoneChangeRequest::move_to(
                    object,
                    state.root_game,
                    location,
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )],
            )
            .unwrap();
            assert_eq!(
                batch.transitions[0]
                    .last_known
                    .characteristics
                    .power
                    .unwrap()
                    .get(),
                7
            );
            let successor = &batch.transitions[0].successors[0];
            let face = &successor.object.representation.card_like().unwrap().face;
            assert_eq!(face.face, default_face);
            assert_eq!(face.orientation, FaceOrientation::Normal);
            assert_eq!(face.cast_method, None);
            assert_eq!(face.mask_payment, None);
            let event = zone_event(&state, batch);
            apply_committed_event(&mut state, &event).unwrap();
            state.validate().unwrap();
        }
    }
}

fn set_single_component(transition: &mut super::ZoneSuccessor, component: super::CardComponentId) {
    transition.component_lineage = vec![component];
    let Representation::CardLike(card) = &mut transition.object.representation else {
        panic!("card-like successor");
    };
    let CardSubstrate::Components {
        components,
        arrangement,
        ..
    } = &mut card.substrate
    else {
        panic!("component successor");
    };
    *components = std::sync::Arc::new(vec![component]);
    *arrangement = ComponentArrangement::Single { component };
}

#[test]
fn failed_transition_is_atomic() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let mut state = new_state();
    let hand = region(&state, ZoneKind::Hand, Some(PlayerId(1)));
    let battlefield = region(&state, ZoneKind::Battlefield, None);
    let old = add_card(&mut state, &pack, PlayerId(1), hand);
    let rules = CharacteristicRules::default();
    let mut batch = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &rules,
        },
        &[ZoneChangeRequest::move_to(
            old,
            state.root_game,
            battlefield,
            RegionPlacement::Top,
            permanent(PlayerId(1)),
        )],
    )
    .expect("zone-change proposal");
    batch.transitions[0].successors[0].object.id = ObjectId::from_parts(99, 1);
    let before = state.clone();
    let event = zone_event(&state, batch);

    assert_eq!(
        apply_committed_event(&mut state, &event),
        Err(EventApplyError::Zone(ZoneChangeError::TransitionMismatch))
    );
    assert_eq!(state, before);
}

fn zone_event(state: &MagicState, batch: ZoneChangeBatch) -> CommittedEvent {
    CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(1)),
            cause: CauseRef::Rule(RuleTag(1)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: super::VisibilityScope::Public,
        kind: MagicEventKind::ZoneChanged(batch),
    }
}

#[test]
fn pinned_room_unlock_rejects_non_room_before_committing() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let mut state = new_state();
    let battlefield = region(&state, ZoneKind::Battlefield, None);
    let object = add_card(&mut state, &pack, PlayerId(1), battlefield);
    state.objects_mut().get_mut(object).unwrap().role = permanent(PlayerId(1));
    let before = state.clone();
    let event = CommittedEvent {
        sequence: state.next_event,
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(709_005)),
            cause: CauseRef::Rule(RuleTag(709_005)),
            parent: None,
            transaction: state.next_transaction,
        },
        visibility: super::VisibilityScope::Public,
        kind: MagicEventKind::RoomDoorsUnlocked {
            game: state.root_game,
            room: object,
            player: PlayerId(1),
            before: Vec::new(),
            after: vec![DesignationState {
                id: DesignationOccurrenceId(1),
                kind: super::room_doors::ROOM_DOORS_DESIGNATION,
                slot: 0,
                value: TypedValue::Integer(1_i64.into()),
                source: RulesSource::Rule(super::room_doors::ROOM_RULE),
                created_at: Timestamp(1),
                duration: Duration::Permanent,
            }],
        },
    };
    let mut trusted = state.clone();
    super::apply_committed_batch_production(&mut trusted, std::slice::from_ref(&event))
        .expect("trusted reducer alone has no catalog");
    assert_eq!(
        super::apply_committed_batch_pinned(&mut state, &[event], pack.catalog()),
        Err(EventApplyError::Precondition)
    );
    assert_eq!(state, before, "invalid history must roll back");
}

#[test]
fn pinned_room_unlock_accepts_room_created_earlier_in_same_batch() {
    let room_source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vizier-content-magic-compiler/src/compiler_room_printed_testdata.json"
    ));
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{room_source}\n")).unwrap();
    let mut state = new_state();
    let hand = region(&state, ZoneKind::Hand, Some(PlayerId(1)));
    let battlefield = region(&state, ZoneKind::Battlefield, None);
    let old = add_card(&mut state, &pack, PlayerId(1), hand);
    let definition = pack
        .id_for_oracle("f7574379-d10e-4bbf-b0b1-13feee753d8b")
        .unwrap();
    let component = state
        .objects()
        .get(old)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .components()[0];
    std::sync::Arc::make_mut(&mut state.components)
        .get_mut(component)
        .unwrap()
        .definition = definition;
    let Representation::CardLike(card) =
        &mut state.objects_mut().get_mut(old).unwrap().representation
    else {
        panic!("Room is a card-like object");
    };
    card.substrate = CardSubstrate::Components {
        definition,
        components: std::sync::Arc::new(vec![component]),
        arrangement: ComponentArrangement::Single { component },
    };
    card.face.face = pack.catalog().card(definition).unwrap().default_face;
    let batch = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::move_to(
            old,
            state.root_game,
            battlefield,
            RegionPlacement::Top,
            permanent(PlayerId(1)),
        )],
    )
    .unwrap();
    let room = batch.transitions[0].successors[0].object.id;
    let entered = zone_event(&state, batch);
    let unlock = CommittedEvent {
        sequence: EventSeq(state.next_event.0 + 1),
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(709_005)),
            cause: CauseRef::Rule(RuleTag(709_005)),
            parent: Some(entered.sequence),
            transaction: state.next_transaction,
        },
        visibility: super::VisibilityScope::Public,
        kind: MagicEventKind::RoomDoorsUnlocked {
            game: state.root_game,
            room,
            player: PlayerId(1),
            before: Vec::new(),
            after: vec![DesignationState {
                id: DesignationOccurrenceId(1),
                kind: super::room_doors::ROOM_DOORS_DESIGNATION,
                slot: 0,
                value: TypedValue::Integer(1_i64.into()),
                source: RulesSource::Rule(super::room_doors::ROOM_RULE),
                created_at: Timestamp(1),
                duration: Duration::Permanent,
            }],
        },
    };
    assert!(
        state.objects().get(room).is_none(),
        "successor exists only after the first event"
    );
    super::apply_committed_batch_pinned(&mut state, &[entered, unlock], pack.catalog()).unwrap();
    assert!(
        super::room_doors::designated(&state.objects().get(room).unwrap().designations)
            .is_unlocked(super::RoomDoor::Left)
    );
}
