use std::collections::BTreeMap;

use prost::Message;
use vizier_content_magic::{
    AbilityDefId, CardDefId, CardNameId, ColorSet, FaceDefId, ProgramId, TypeLine,
};
use vizier_core::{DeterministicRng, EventSeq, Hash256, MatchId, ObjectId, PlayerId};
use vizier_protocol::vizier::mtg::v2 as wire;

use super::{WireError, WireErrorKind};

use crate::state::{
    AffectedSetPolicy, AttackOrigin, AttackerAssignment, BlockOrigin, BlockStatus,
    BlockerAssignment, CardComponentState, CardLikeRepresentation, CardSubstrate,
    CombatDamageAssignment, CombatDamageRecipient, CombatId, CombatStage, CombatState,
    ComponentArrangement, ComponentKnowledgeGrant, ComponentOrigin, ComponentOwner,
    ContinuousEffect, ContinuousLayer, ControlledPlayerKnowledgeGrant, CopiableValues, CopyState,
    CostComponentId, DamageDivision, DamageState, DamageStepKind, DamageStepState, DefenderRef,
    Duration, EffectKind, EffectKindId, EffectState, ExtensionRecord, FaceOrientation, FaceState,
    FormatRuleId, KnowledgeGrantId, KnowledgeMask, LayerPart, MagicState, MagicStateRecord,
    ManaKind, ObjectKnowledgeGrant, ObjectLineageId, ObjectLocation, ObjectProvenance,
    ObjectReference, ObjectRole, ObjectState, Payment, PaymentRecord, PermanentState,
    PowerToughnessLayer, RecordFieldKind, RecordFieldSchema, RecordMigration, RecordOwner,
    RecordOwnerKind, RecordRetention, RecordScalarType, RecordSchema, RecordSchemaId, RecordStatus,
    RecordValue, RecordVisibility, RegionContainerKind, RegionContainerState, RegionKnowledgeGrant,
    RegionOrder, RelationEndpoint, RelationKind, RelationState, Representation, RuleTag,
    RulesSource, Timestamp, TurnId, TypedValue, VirtualObjectKind, VisibilityPolicy, ZoneKind,
};

const MATCH_ID: MatchId = MatchId([4; 16]);

#[path = "melee_combat_history_tests.rs"]
mod melee_combat_history;

#[path = "state_starting_resources_tests.rs"]
mod starting_resources;

#[derive(Debug, Clone, PartialEq, Eq)]
struct EditableState(MagicStateRecord);

impl std::ops::Deref for EditableState {
    type Target = MagicStateRecord;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for EditableState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl EditableState {
    fn domain(&self) -> MagicState {
        MagicState::from_serialization_record(self.0.clone())
    }

    fn canonical_hash(&self) -> Hash256 {
        self.domain().canonical_hash()
    }
}

fn new_state() -> EditableState {
    let rng = DeterministicRng::new(MATCH_ID, [9; 32], 3).snapshot();
    EditableState(
        MagicState::new_two_player(MATCH_ID, [PlayerId(1), PlayerId(2)], rng)
            .expect("two-player state")
            .serialization_record(),
    )
}

fn encode_snapshot_bytes(state: &EditableState) -> Vec<u8> {
    super::encode_snapshot_bytes(&state.domain())
}

fn decode_snapshot_bytes(bytes: &[u8]) -> Result<EditableState, WireError> {
    super::state::decode_snapshot_bytes_unchecked(bytes)
        .map(|state| state.serialization_record())
        .map(EditableState)
}

fn round_trip(state: &EditableState) -> EditableState {
    decode_snapshot_bytes(&encode_snapshot_bytes(state)).expect("decode snapshot")
}

fn assert_wire_invalid(state: &EditableState) {
    assert_eq!(
        decode_snapshot_bytes(&encode_snapshot_bytes(state))
            .expect_err("invalid snapshot")
            .kind,
        WireErrorKind::InvalidDomain
    );
}

#[test]
fn snapshot_preserves_trigger_cursor_and_rejects_missing_or_old_contract() {
    let mut state = new_state();
    state.next_trigger = crate::state::TriggerId(8);
    assert_eq!(round_trip(&state), state);
    let bytes = encode_snapshot_bytes(&state);
    let snapshot = wire::MagicStateSnapshot::decode(bytes.as_slice()).expect("snapshot");
    assert_eq!(snapshot.next_trigger.as_ref().expect("cursor").value, 8);
    let mut missing = snapshot.clone();
    missing.next_trigger = None;
    assert!(decode_snapshot_bytes(&missing.encode_to_vec()).is_err());
    let mut zero = state.clone();
    zero.next_trigger = crate::state::TriggerId(0);
    assert_wire_invalid(&zero);
    for boundary in 0..3 {
        let mut old = snapshot.clone();
        let header = old.header.as_mut().expect("header");
        match boundary {
            0 => header.state_codec_version -= 1,
            1 => header.event_codec_version -= 1,
            _ => header.state_hash_profile -= 1,
        }
        assert!(decode_snapshot_bytes(&old.encode_to_vec()).is_err());
    }
}

#[test]
fn public_snapshot_decode_rejects_unknown_content_ids() {
    let pack = crate::CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("cardpack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let engine = crate::MagicEngine::new(
        MatchId([12; 16]),
        [13; 32],
        pack.clone(),
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
    )
    .expect("engine");
    let mut record = engine.state().serialization_record();
    record
        .components
        .iter_mut()
        .next()
        .expect("component")
        .1
        .definition = CardDefId::from_index(u32::MAX);
    let invalid = MagicState::from_serialization_record(record);
    let bytes = super::encode_snapshot_bytes(&invalid);

    assert_eq!(
        super::decode_snapshot_bytes(&bytes, &pack)
            .expect_err("unknown content ID")
            .kind,
        WireErrorKind::InvalidContentReference
    );
}

fn add_virtual(state: &mut EditableState, player: PlayerId, location: ObjectLocation) -> ObjectId {
    let game = state.root_game;
    let object = state
        .objects_mut()
        .insert_with(|id| ObjectState {
            id,
            game,
            location,
            representation: Representation::CardLike(CardLikeRepresentation {
                substrate: CardSubstrate::Virtual {
                    definition: CardDefId::from_index(0),
                    owner: player,
                    kind: VirtualObjectKind::RulesCreated,
                    created_by: EventSeq(0),
                },
                face: FaceState {
                    face: FaceDefId::from_index(0),
                    face_down: None,
                    orientation: FaceOrientation::Normal,
                    cast_method: None,
                    mask_payment: None,
                },
                copy: None,
            }),
            role: ObjectRole::ZoneCard,
            keyword_counter_stamps: None,
            counters: BTreeMap::new(),
            designations: Vec::new().into(),
            provenance: ObjectProvenance {
                created_by: EventSeq(0),
                prior_object: None,
                lineage: ObjectLineageId(u64::from(id.slot)),
            },
            created_at: Timestamp(0),
            entered_location_at: Timestamp(0),
        })
        .expect("object");
    let region = state
        .instances
        .get_mut(game)
        .expect("root")
        .regions
        .get_mut(location.region)
        .expect("region");
    match location.container {
        Some(container) => region
            .containers
            .get_mut(container)
            .expect("container")
            .objects
            .push(object),
        None => region.loose_objects.push(object),
    }
    object
}

fn add_permanent(state: &mut EditableState, controller: PlayerId) -> ObjectId {
    let game = state.root_game;
    let battlefield = state
        .instances
        .get(game)
        .expect("root")
        .regions
        .iter()
        .find_map(|(id, region)| (region.kind == ZoneKind::Battlefield).then_some(id))
        .expect("battlefield");
    let object = add_virtual(
        state,
        controller,
        ObjectLocation {
            region: battlefield,
            container: None,
        },
    );
    state.objects_mut().get_mut(object).expect("permanent").role =
        ObjectRole::Permanent(PermanentState {
            base_controller: controller,
            controlled_since: Timestamp(0),
            tapped: false,
            tap_state_epoch: Timestamp(0),
            phased_out: false,
            damage: DamageState {
                marked: 0_i64.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: Timestamp(0),
            last_declared_attacker_turn: None,
        });
    object
}

#[test]
fn permanent_tap_and_keyword_counter_times_round_trip() {
    let mut state = new_state();
    state.next_timestamp = Timestamp(18);
    let object = add_permanent(&mut state, PlayerId(1));
    let trample = vizier_magic::counter_kind_id(vizier_content_magic::CounterKind::Trample);
    let object = state.objects_mut().get_mut(object).expect("object");
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        panic!("added object should be permanent");
    };
    permanent.tapped = true;
    permanent.tap_state_epoch = Timestamp(17);
    object.counters.insert(trample, 1.into());
    object.keyword_counter_stamps = Some(Box::new(BTreeMap::from([(trample, Timestamp(13))])));

    assert_eq!(round_trip(&state), state);
}

#[test]
fn face_down_mask_payment_round_trips_in_private_state() {
    let mut state = new_state();
    let object = add_permanent(&mut state, PlayerId(1));
    let Representation::CardLike(card) = &mut state
        .objects_mut()
        .get_mut(object)
        .expect("permanent")
        .representation
    else {
        panic!("card-like permanent");
    };
    card.face.face_down = Some(RuleTag(52));
    card.face.cast_method = Some(RuleTag(52));
    card.face.mask_payment = Some(Box::new(vec![crate::state::FaceDownCastMana {
        kind: ManaKind::Blue,
        amount: vizier_core::CheckedI64::new(4),
        snow: false,
        restrictions: Vec::new(),
    }]));

    let restored = round_trip(&state);
    assert_eq!(restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());
}

#[test]
fn temporary_absence_snapshot_and_reference_round_trip() {
    use crate::state::{
        CommittedEvent, CurrentCharacteristics, DesignationOccurrenceId, DesignationState,
        EventProvenance, LAST_AVAILABLE_INFORMATION_DESIGNATION, LastKnownId, LastKnownState,
        MagicEventKind, TransactionId, VisibilityScope,
    };
    use vizier_content_magic::{BasicLandType, ManaColor};
    let mut state = new_state();
    let id = add_permanent(&mut state, PlayerId(1));
    let object = state.objects().get(id).unwrap().clone();
    let snapshot = LastKnownState {
        id: LastKnownId::from_index(0),
        game: object.game,
        observed_at: EventSeq(0),
        object,
        effective_owner: PlayerId(1),
        visibility: VisibilityScope::Public,
        relations: Vec::new(),
        characteristics: vizier_core::Shared::new(CurrentCharacteristics {
            name: CardNameId::from_index(0),
            colors: ColorSet::from_bits(0).unwrap(),
            type_line: TypeLine {
                supertypes: vizier_content_magic::TypeList::default(),
                card_types: vizier_content_magic::TypeList::default(),
                subtypes: vizier_content_magic::TypeList::default(),
            },
            abilities: vizier_content_magic::TypeList::default(),
            keywords: vizier_content_magic::TypeList::default(),
            controller: Some(PlayerId(1)),
            power: Some(3_i64.into()),
            toughness: Some(6_i64.into()),
            base: None,
            loyalty: None,
            defense: None,
            text_substitutions: Vec::new(),
            mana_replacements: vec![
                (BasicLandType::Island, ManaColor::Blue),
                (BasicLandType::Forest, ManaColor::Red),
                (BasicLandType::Island, ManaColor::Blue),
            ],
            landwalk_land_types: vec![
                vizier_content_magic::LandType::Island,
                vizier_content_magic::LandType::Forest,
            ],
            landwalk_snow_land_types: vec![vizier_content_magic::LandType::Swamp],
        }),
    };
    let event = CommittedEvent {
        sequence: EventSeq(0),
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(702_026)),
            cause: crate::state::CauseRef::Rule(RuleTag(702_026)),
            parent: None,
            transaction: TransactionId(0),
        },
        visibility: VisibilityScope::Public,
        kind: MagicEventKind::ObjectInformationCaptured(Box::new(snapshot.clone())),
    };
    assert_eq!(
        super::decode_event(super::encode_event(&event), MATCH_ID).unwrap(),
        event
    );
    state.last_known.insert(snapshot).unwrap();
    let object = state.objects_mut().get_mut(id).unwrap();
    object.designations.push(DesignationState {
        id: DesignationOccurrenceId(0),
        kind: LAST_AVAILABLE_INFORMATION_DESIGNATION,
        slot: 0,
        value: TypedValue::Object(ObjectReference::LastKnown(LastKnownId::from_index(0))),
        source: RulesSource::Rule(RuleTag(702_026)),
        created_at: Timestamp(0),
        duration: Duration::Permanent,
    });
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert_eq!(round_trip(&state), state);
    let mut missing = state.clone();
    missing
        .objects_mut()
        .get_mut(id)
        .unwrap()
        .designations
        .clear();
    assert_eq!(
        round_trip(&missing),
        missing,
        "initial absence need not invent pre-game information"
    );
    let mut malformed = state.clone();
    let malformed_object = malformed.objects_mut().get_mut(id).unwrap();
    let mut malformed_designations = malformed_object.designations.to_vec();
    malformed_designations[0].value = TypedValue::Integer(0_i64.into());
    malformed_object.designations =
        crate::state::SharedDesignationSet::from_vec(malformed_designations);
    assert_wire_invalid(&malformed);
    let object = state.objects_mut().get_mut(id).unwrap();
    object.designations.clear();
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        panic!("permanent");
    };
    permanent.phased_out = false;
    assert_eq!(
        round_trip(&state),
        state,
        "historical snapshot survives phase-in"
    );
}

fn state_with_complete_combat() -> EditableState {
    let mut state = new_state();
    state.next_event = EventSeq(10);
    let attacker = add_permanent(&mut state, PlayerId(1));
    let second_attacker = add_permanent(&mut state, PlayerId(1));
    let first_blocker = add_permanent(&mut state, PlayerId(2));
    let second_blocker = add_permanent(&mut state, PlayerId(2));
    let planeswalker = add_permanent(&mut state, PlayerId(2));
    let battle = add_permanent(&mut state, PlayerId(2));
    for object in [attacker, second_attacker] {
        let ObjectRole::Permanent(permanent) =
            &mut state.objects_mut().get_mut(object).expect("attacker").role
        else {
            unreachable!("created permanent")
        };
        permanent.last_declared_attacker_turn = Some(TurnId(1));
    }
    let combat = CombatState {
        id: CombatId(4),
        phase_owner: PlayerId(1),
        attacking_players: vec![PlayerId(1)],
        defending_players: vec![PlayerId(2)],
        declared_defenders: std::collections::BTreeSet::new(),
        player_attacks: std::collections::BTreeSet::new(),
        had_attackers: true,
        stage: CombatStage::Damage,
        attackers: vec![
            AttackerAssignment {
                attacker,
                controller: PlayerId(1),
                origin: AttackOrigin::Declared,
                declared_defender: DefenderRef::Planeswalker(ObjectReference::Live(planeswalker)),
                current_defender: Some(DefenderRef::Planeswalker(ObjectReference::Live(
                    planeswalker,
                ))),
                defending_player: PlayerId(2),
                declared_at: EventSeq(7),
                block_status: BlockStatus::BecameBlocked { event: EventSeq(8) },
                band: None,
                blockers_seen: [
                    ObjectReference::Live(first_blocker),
                    ObjectReference::Live(second_blocker),
                ]
                .into(),
            },
            AttackerAssignment {
                attacker: second_attacker,
                controller: PlayerId(1),
                origin: AttackOrigin::PutAttacking,
                declared_defender: DefenderRef::Battle(ObjectReference::Live(battle)),
                current_defender: Some(DefenderRef::Battle(ObjectReference::Live(battle))),
                defending_player: PlayerId(2),
                declared_at: EventSeq(7),
                block_status: BlockStatus::Unblocked,
                band: None,
                blockers_seen: std::collections::BTreeSet::new(),
            },
        ],
        blockers: vec![
            BlockerAssignment {
                blocker: first_blocker,
                controller: PlayerId(2),
                attackers: vec![attacker],
                origin: BlockOrigin::Declared,
                declared_at: EventSeq(8),
            },
            BlockerAssignment {
                blocker: second_blocker,
                controller: PlayerId(2),
                attackers: vec![attacker],
                origin: BlockOrigin::EffectMadeBlocking,
                declared_at: EventSeq(8),
            },
        ],
        damage_step: Some(Box::new(DamageStepState {
            kind: DamageStepKind::FirstStrike,
            assignment_phase: vizier_magic::state::DamageAssignmentPhase::Blockers,
            first_step_occurred: true,
            first_step_non_strikers: vec![second_attacker, first_blocker, second_blocker],
            assignments: vec![CombatDamageAssignment {
                source: attacker,
                recipients: vec![
                    DamageDivision {
                        recipient: CombatDamageRecipient::Object(ObjectReference::Live(
                            first_blocker,
                        )),
                        amount: 1_i64.into(),
                    },
                    DamageDivision {
                        recipient: CombatDamageRecipient::Object(ObjectReference::Live(
                            second_blocker,
                        )),
                        amount: 1_i64.into(),
                    },
                ],
            }],
        })),
    };
    let address = *state.scheduler.runnable.front().expect("root flow");
    let flow = state
        .instances
        .get_mut(address.game)
        .expect("game")
        .flows
        .get_mut(address.flow)
        .expect("flow");
    flow.turn.phase = crate::state::PhaseKind::Combat;
    flow.turn.step = Some(crate::state::StepKind::FirstStrikeCombatDamage);
    flow.combat = Some(combat.into());
    state
}

fn state_with_extension_records() -> EditableState {
    let mut state = new_state();
    state.next_event = EventSeq(10);
    let game = state.root_game;
    let region = state.instances.get(game).expect("root").players[&PlayerId(1)]
        .regions
        .hand;
    let extension_hash = Hash256([21; 32]);
    state.header.extension_hashes = vec![extension_hash];
    let schema_id = RecordSchemaId(1);
    state.record_schemas.insert(
        schema_id,
        RecordSchema {
            id: schema_id,
            version: 1,
            extension_hash,
            content_hash: Hash256([22; 32]),
            allowed_owners: vec![
                RecordOwnerKind::Game,
                RecordOwnerKind::Flow,
                RecordOwnerKind::Player,
                RecordOwnerKind::Region,
                RecordOwnerKind::Object,
            ],
            fields: vec![
                RecordFieldSchema {
                    tag: 1,
                    kind: RecordFieldKind::Scalar(RecordScalarType::Boolean),
                    required: true,
                    default: None,
                    visibility: RecordVisibility::Public,
                    canonical: true,
                    migration: RecordMigration::RejectMissing,
                    read_capability: RuleTag(1),
                    write_capability: RuleTag(2),
                },
                RecordFieldSchema {
                    tag: 2,
                    kind: RecordFieldKind::List {
                        element: RecordScalarType::Rule { upper_bound: 100 },
                        min_items: 0,
                        max_items: 3,
                        unique: true,
                    },
                    required: false,
                    default: Some(RecordValue::List(Vec::new())),
                    visibility: RecordVisibility::Owner,
                    canonical: true,
                    migration: RecordMigration::UseDefault,
                    read_capability: RuleTag(3),
                    write_capability: RuleTag(4),
                },
                RecordFieldSchema {
                    tag: 3,
                    kind: RecordFieldKind::Record { schema: schema_id },
                    required: false,
                    default: None,
                    visibility: RecordVisibility::Private,
                    canonical: true,
                    migration: RecordMigration::RejectMissing,
                    read_capability: RuleTag(5),
                    write_capability: RuleTag(6),
                },
                RecordFieldSchema {
                    tag: 4,
                    kind: RecordFieldKind::Scalar(RecordScalarType::CardDefinition {
                        upper_bound: 2,
                    }),
                    required: false,
                    default: Some(RecordValue::Scalar(TypedValue::CardDefinition(
                        CardDefId::from_index(0),
                    ))),
                    visibility: RecordVisibility::RuleDefined(RuleTag(7)),
                    canonical: true,
                    migration: RecordMigration::UseDefault,
                    read_capability: RuleTag(7),
                    write_capability: RuleTag(8),
                },
            ],
            retention: RecordRetention::OwnerLifetime,
        },
    );
    state
        .records_mut()
        .insert_with(|id| ExtensionRecord {
            id,
            game,
            schema: schema_id,
            owner: RecordOwner::Game(game),
            fields: vec![
                Some(RecordValue::Scalar(TypedValue::Bool(true))),
                Some(RecordValue::List(vec![
                    TypedValue::Rule(RuleTag(1)),
                    TypedValue::Rule(RuleTag(2)),
                ])),
                Some(RecordValue::Record(crate::state::RecordId::from_index(1))),
                Some(RecordValue::Scalar(TypedValue::CardDefinition(
                    CardDefId::from_index(1),
                ))),
            ],
            status: RecordStatus::Live,
        })
        .expect("record");
    state
        .records_mut()
        .insert_with(|id| ExtensionRecord {
            id,
            game,
            schema: schema_id,
            owner: RecordOwner::Region { game, region },
            fields: vec![
                Some(RecordValue::Scalar(TypedValue::Bool(false))),
                None,
                None,
                None,
            ],
            status: RecordStatus::Live,
        })
        .expect("record");
    state
        .records_mut()
        .insert_with(|id| ExtensionRecord {
            id,
            game,
            schema: schema_id,
            owner: RecordOwner::Object(
                ObjectId::try_from_parts(700, 1).expect("retired object ID"),
            ),
            fields: vec![
                Some(RecordValue::Scalar(TypedValue::Bool(false))),
                None,
                None,
                None,
            ],
            status: RecordStatus::Tombstone {
                removed_at: EventSeq(5),
            },
        })
        .expect("record");
    state
}

#[test]
fn empty_current_combat_retains_attack_history_on_the_wire() {
    let mut state = state_with_complete_combat();
    let address = *state.scheduler.runnable.front().unwrap();
    let combat = state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .combat
        .as_mut()
        .unwrap();
    combat.attackers.clear();
    combat.blockers.clear();
    let damage = combat.damage_step.as_mut().unwrap();
    damage.assignments.clear();
    damage.first_step_non_strikers.clear();
    let had_attackers = state.canonical_hash();
    let attacked_rules_key = state.domain().rules_key();
    assert_eq!(round_trip(&state), state);
    state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .combat
        .as_mut()
        .unwrap()
        .had_attackers = false;
    assert_ne!(state.canonical_hash(), had_attackers);
    assert_ne!(state.domain().rules_key(), attacked_rules_key);
    assert_eq!(round_trip(&state), state);
}

#[test]
fn private_snapshot_round_trips_complete_state_and_hash() {
    super::mayhem_history_tests::discard_fact_roundtrips_in_authoritative_and_visible_history();
    let mut state = new_state();
    let root_game = state.root_game;
    state
        .instances
        .get_mut(root_game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    let restored = round_trip(&state);

    assert_eq!(restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());
    assert_eq!(restored.instances.len(), 1);
    assert!(restored.components.is_empty());
}

#[test]
fn payment_format_sources_round_trip() {
    let payment = PaymentRecord {
        payments: vec![Payment {
            requirement: CostComponentId(2),
            source: RulesSource::Format(FormatRuleId(7)),
            produced_by: EventSeq(0),
            amount: 3_i64.into(),
            riders: Vec::new(),
            kind: ManaKind::Blue,
            snow: false,
            restrictions: Vec::new(),
        }],
    };

    assert_eq!(
        super::decode_payment(super::encode_payment(&payment)).expect("payment"),
        payment
    );
    for (tag, first, second) in [
        (9, crate::state::Color::White, crate::state::Color::Blue),
        (10, crate::state::Color::White, crate::state::Color::Black),
        (11, crate::state::Color::White, crate::state::Color::Red),
        (12, crate::state::Color::White, crate::state::Color::Green),
        (13, crate::state::Color::Blue, crate::state::Color::Black),
        (14, crate::state::Color::Blue, crate::state::Color::Red),
        (15, crate::state::Color::Blue, crate::state::Color::Green),
        (16, crate::state::Color::Black, crate::state::Color::Red),
        (17, crate::state::Color::Black, crate::state::Color::Green),
        (18, crate::state::Color::Red, crate::state::Color::Green),
    ] {
        let requirement = crate::state::ManaRequirement::Hybrid(first, second, 2_i64.into());
        let encoded = super::encode_requirement(&requirement);
        assert_eq!(encoded.kind, tag);
        assert_eq!(super::decode_requirement(encoded), Ok(requirement));
    }
}

#[test]
fn typed_defenders_and_damage_divisions_round_trip() {
    melee_combat_history::combat_player_attack_history_round_trips_and_changes_hash();
    let state = state_with_complete_combat();

    let restored = round_trip(&state);

    assert_eq!(restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());

    let mut changed = state.clone();
    let address = *changed.scheduler.runnable.front().expect("root flow");
    changed
        .instances
        .get_mut(address.game)
        .expect("game")
        .flows
        .get_mut(address.flow)
        .expect("flow")
        .combat
        .as_mut()
        .expect("combat")
        .damage_step
        .as_mut()
        .expect("damage step")
        .assignments[0]
        .recipients[0]
        .amount = 2_i64.into();
    assert_ne!(changed.canonical_hash(), state.canonical_hash());
}

#[test]
fn stale_combat_generation_is_rejected_before_restore() {
    let mut state = state_with_complete_combat();
    let address = *state.scheduler.runnable.front().expect("root flow");
    let combat = state
        .instances
        .get_mut(address.game)
        .expect("game")
        .flows
        .get_mut(address.flow)
        .expect("flow")
        .combat
        .as_mut()
        .expect("combat");
    combat.attackers[0].attacker = ObjectId::try_from_parts(700, 1).expect("missing object ID");

    assert_wire_invalid(&state);
}

#[test]
fn blocker_history_codec_rejects_noncanonical_and_missing_participation() {
    let mut state = state_with_complete_combat();
    let address = *state.scheduler.runnable.front().expect("root flow");
    let combat = state
        .instances
        .get(address.game)
        .unwrap()
        .flows
        .get(address.flow)
        .unwrap()
        .combat
        .as_ref()
        .unwrap();
    let encoded = super::encode_combat(combat);
    assert_eq!(super::decode_combat(encoded.clone()).unwrap(), **combat);
    let references = encoded.attackers[0].blockers_seen.clone();
    assert_eq!(references.len(), 2);
    for invalid in [
        vec![references[0], references[0]],
        references.iter().rev().copied().collect(),
        vec![references[0]; 16_385],
        vec![wire::ObjectReference { kind: None }],
    ] {
        let mut malformed = encoded.clone();
        malformed.attackers[0].blockers_seen = invalid;
        assert!(super::decode_combat(malformed).is_err());
    }
    let original_hash = state.canonical_hash();
    state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .combat
        .as_mut()
        .unwrap()
        .attackers[0]
        .blockers_seen
        .clear();
    assert_ne!(
        state.canonical_hash(),
        original_hash,
        "history participates in the complete root"
    );
    assert_wire_invalid(&state);
}

#[test]
fn knowledge_grants_preserve_scope_provenance_and_lifetime() {
    let mut state = new_state();
    let game = state.root_game;
    let (flow, created_during) = state
        .instances
        .get(game)
        .expect("root")
        .flows
        .iter()
        .next()
        .map(|(flow, state)| (flow, state.turn.turn))
        .expect("root flow");
    let hand = state.instances.get(game).expect("root").players[&PlayerId(2)]
        .regions
        .hand;
    let object = add_virtual(
        &mut state,
        PlayerId(2),
        ObjectLocation {
            region: hand,
            container: None,
        },
    );
    let component = state
        .components
        .insert_with(|id| CardComponentState {
            id,
            owner: ComponentOwner::Player(PlayerId(2)),
            definition: CardDefId::from_index(0),
            origin: ComponentOrigin::Deck {
                seat: crate::state::SeatId(1),
                slot: 0,
            },
            current_object: Some(object),
            designations: Vec::new(),
        })
        .expect("component");
    let Representation::CardLike(card) = &mut state
        .objects_mut()
        .get_mut(object)
        .expect("object")
        .representation
    else {
        panic!("card-like object");
    };
    card.substrate = CardSubstrate::Components {
        definition: CardDefId::from_index(0),
        components: std::sync::Arc::new(vec![component]),
        arrangement: ComponentArrangement::Single { component },
    };
    let exile = state
        .instances
        .get(game)
        .expect("root")
        .regions
        .iter()
        .find_map(|(id, region)| (region.kind == ZoneKind::Exile).then_some(id))
        .expect("exile");
    let container = state
        .instances
        .get_mut(game)
        .expect("root")
        .regions
        .get_mut(exile)
        .expect("exile")
        .containers
        .insert_with(|id| RegionContainerState {
            id,
            kind: RegionContainerKind::FaceDownGroup,
            order: RegionOrder::TopAtEnd,
            visibility: VisibilityPolicy::Hidden,
            objects: Vec::new(),
            identity_epoch: 3,
        })
        .expect("container");
    let knowledge = state
        .instances
        .get_mut(game)
        .expect("root")
        .knowledge
        .viewers
        .get_mut(&PlayerId(1))
        .expect("viewer");
    knowledge
        .controlled_player_grants
        .push(ControlledPlayerKnowledgeGrant {
            id: KnowledgeGrantId(10),
            game,
            player: PlayerId(2),
            source: RulesSource::Rule(RuleTag(720)),
            created_at: Timestamp(0),
            duration: Duration::UntilEvent(EventSeq(5)),
        });
    knowledge.object_grants.push(ObjectKnowledgeGrant {
        id: KnowledgeGrantId(11),
        game,
        object,
        facts: KnowledgeMask(3),
        source: RulesSource::Object(ObjectReference::Live(object)),
        created_at: Timestamp(0),
        duration: Duration::WhileSource(ObjectReference::Live(object)),
    });
    knowledge.component_grants.push(ComponentKnowledgeGrant {
        id: KnowledgeGrantId(12),
        game,
        component,
        facts: KnowledgeMask(7),
        source: RulesSource::Rule(RuleTag(701)),
        created_at: Timestamp(0),
        duration: Duration::UntilNextStep {
            game,
            flow,
            player: PlayerId(1),
            step: crate::state::StepKind::Upkeep,
            created_during,
        },
    });
    knowledge.region_grants.push(RegionKnowledgeGrant {
        id: KnowledgeGrantId(13),
        game,
        region: exile,
        container: Some(container),
        identity_epoch: 3,
        facts: KnowledgeMask::ALL,
        source: RulesSource::Rule(RuleTag(406)),
        created_at: Timestamp(0),
        duration: Duration::Permanent,
    });

    let restored = round_trip(&state);

    assert_eq!(restored, state);
    assert_eq!(restored.canonical_hash(), state.canonical_hash());

    let mut changed = state.clone();
    changed
        .instances
        .get_mut(game)
        .expect("root")
        .knowledge
        .viewers
        .get_mut(&PlayerId(1))
        .expect("viewer")
        .component_grants[0]
        .facts = KnowledgeMask(3);
    assert_ne!(changed.canonical_hash(), state.canonical_hash());
}

#[test]
fn stale_knowledge_epoch_and_unknown_mask_are_rejected() {
    let mut state = new_state();
    let game = state.root_game;
    let hand = state.instances.get(game).expect("root").players[&PlayerId(2)]
        .regions
        .hand;
    state
        .instances
        .get_mut(game)
        .expect("root")
        .knowledge
        .viewers
        .get_mut(&PlayerId(1))
        .expect("viewer")
        .region_grants
        .push(RegionKnowledgeGrant {
            id: KnowledgeGrantId(10),
            game,
            region: hand,
            container: None,
            identity_epoch: 1,
            facts: KnowledgeMask(3),
            source: RulesSource::Rule(RuleTag(1)),
            created_at: Timestamp(0),
            duration: Duration::Permanent,
        });
    assert_wire_invalid(&state);

    state
        .instances
        .get_mut(game)
        .expect("root")
        .knowledge
        .viewers
        .get_mut(&PlayerId(1))
        .expect("viewer")
        .region_grants[0]
        .identity_epoch = 0;
    state
        .instances
        .get_mut(game)
        .expect("root")
        .knowledge
        .viewers
        .get_mut(&PlayerId(1))
        .expect("viewer")
        .region_grants[0]
        .facts = KnowledgeMask(1 << 15);
    assert_wire_invalid(&state);
}

#[path = "state_corruption_tests.rs"]
mod corruption;
#[path = "state_record_tests.rs"]
mod records;
#[path = "state_scheduler_tests.rs"]
mod scheduler;
