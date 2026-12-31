//! What the memo keeps across a transition: an isolated entry survives every
//! event that leaves its object alone, a board-dependent one survives only
//! a cursor change, and a fork and its parent never read each other's.
use vizier_core::{EventSeq, ObjectId, PlayerId};

use super::{MemoVerification, derive_characteristics_shared, memo, verify_remembered};
use crate::bench_boards;
use crate::state::profile::{begin_transition_counts, finish_transition_counts};
use crate::state::{
    CauseRef, CharacteristicRules, CommittedEvent, EventApplyError, EventProvenance,
    FaceOrientation, MagicEventKind, MagicState, ObjectRole, RuleTag, RulesSource, VisibilityScope,
    apply_committed_batch,
};
use crate::{CardPack, MagicEngine};

struct Board {
    state: MagicState,
    pack: CardPack,
    rules: std::sync::Arc<CharacteristicRules>,
}

fn board(name: &str) -> Board {
    // Each test owns its state; the admitted, immutable catalog is shared.
    static PACK: std::sync::OnceLock<CardPack> = std::sync::OnceLock::new();
    let pack = PACK.get_or_init(bench_boards::pack).clone();
    let MagicEngine {
        state,
        characteristic_rules,
        ..
    } = bench_boards::engine(&pack, name);
    Board {
        state,
        pack,
        rules: characteristic_rules,
    }
}

impl Board {
    fn permanents(&self) -> Vec<ObjectId> {
        self.state
            .active_objects()
            .filter(|(_, object)| matches!(object.role, ObjectRole::Permanent(_)))
            .map(|(id, _)| id)
            .collect()
    }

    fn power(&self, object: ObjectId) -> i64 {
        derive_characteristics_shared(&self.state, self.pack.catalog(), &self.rules, object)
            .expect("derivation")
            .power
            .expect("a creature")
            .get()
    }

    /// Derives every permanent, so each has an entry.
    fn derive_all(&self) {
        for object in self.permanents() {
            derive_characteristics_shared(&self.state, self.pack.catalog(), &self.rules, object)
                .expect("derivation");
        }
    }

    /// How many fresh derivations deriving every permanent again takes.
    fn derivations_deriving_all(&self) -> usize {
        begin_transition_counts();
        self.derive_all();
        finish_transition_counts().characteristic_derivations
    }

    fn a_creature(&self) -> ObjectId {
        self.permanents()
            .into_iter()
            .find(|object| {
                derive_characteristics_shared(
                    &self.state,
                    self.pack.catalog(),
                    &self.rules,
                    *object,
                )
                .expect("derivation")
                .power
                .is_some()
            })
            .expect("a creature")
    }

    fn events(&self, kinds: Vec<MagicEventKind>) -> Vec<CommittedEvent> {
        kinds
            .into_iter()
            .enumerate()
            .map(|(offset, kind)| CommittedEvent {
                sequence: EventSeq(
                    self.state.next_event.0 + u64::try_from(offset).expect("event offset"),
                ),
                provenance: EventProvenance {
                    source: RulesSource::Rule(RuleTag(731)),
                    cause: CauseRef::Rule(RuleTag(731)),
                    parent: None,
                    transaction: self.state.next_transaction,
                },
                visibility: VisibilityScope::Private,
                kind,
            })
            .collect()
    }

    fn life_change(&self) -> MagicEventKind {
        let game = self.state.active_game_id();
        let life = self.state.instances.get(game).expect("game").players[&PlayerId(1)].life;
        MagicEventKind::LifeChanged {
            game,
            player: PlayerId(1),
            before: life,
            after: (life.get() - 1).into(),
        }
    }

    fn face_flip(&self, object: ObjectId) -> MagicEventKind {
        let before = match &self
            .state
            .objects()
            .get(object)
            .expect("object")
            .representation
        {
            crate::state::Representation::CardLike(card) => card.face.clone(),
            _ => panic!("a card"),
        };
        let mut after = before.clone();
        after.orientation = FaceOrientation::Flipped;
        MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        }
    }

    fn apply(&mut self, kinds: Vec<MagicEventKind>) {
        let events = self.events(kinds);
        apply_committed_batch(&mut self.state, &events).expect("batch");
    }

    fn remembered(&self) -> usize {
        memo::remembered_objects(&self.state)[0].len()
    }

    fn verify(&self) -> usize {
        verify_remembered(&self.state, self.pack.catalog(), &self.rules)
    }
}

/// A +1/+1 counter on `object`, the first it carries.
fn counter_on(object: ObjectId) -> MagicEventKind {
    MagicEventKind::ObjectCounterChanged {
        object,
        kind: crate::game::PLUS_ONE_PLUS_ONE_COUNTER,
        before: 0_i64.into(),
        after: 1_i64.into(),
        by: None,
    }
}

#[test]
fn isolated_entries_survive_an_event_that_leaves_their_objects_alone() {
    let mut board = board("wide");
    board.derive_all();
    let permanents = board.permanents().len();
    assert_eq!(board.remembered(), permanents);

    board.apply(vec![board.life_change()]);

    assert_eq!(
        board.derivations_deriving_all(),
        0,
        "every vanilla permanent's entry survives a life change"
    );
    assert_eq!(board.remembered(), permanents);
    assert!(board.verify() >= permanents);
}

#[test]
fn an_object_event_drops_its_own_object_only() {
    let mut board = board("wide");
    board.derive_all();
    let creature = board.a_creature();
    let power = board.power(creature);
    let permanents = board.permanents().len();

    board.apply(vec![counter_on(creature)]);

    assert_eq!(board.remembered(), permanents - 1);
    assert_eq!(board.derivations_deriving_all(), 1);
    assert_eq!(board.power(creature), power + 1);
    assert!(board.verify() >= permanents);
}

#[test]
fn board_dependent_entries_survive_unrelated_events_and_drop_on_structural_change() {
    super::living_metal_tests::living_metal_turn_guard_uses_control_without_recursing_into_its_type_layer();
    let mut board = board("lord");
    board.derive_all();
    let permanents = board.permanents().len();
    assert_eq!(board.remembered(), permanents);

    // Crusade only reads structural board state; a life change leaves its entries valid.
    board.apply(vec![board.life_change()]);
    assert_eq!(board.remembered(), permanents);
    assert_eq!(board.derivations_deriving_all(), 0);
    assert!(board.verify() >= permanents);

    // A structural object event (counter change) drops structural board reads.
    let creature = board.a_creature();
    board.apply(vec![counter_on(creature)]);
    assert_eq!(
        board.remembered(),
        0,
        "every entry under a Crusade read its structural source"
    );
    assert!(board.derivations_deriving_all() >= permanents);
    assert!(board.verify() >= permanents);
}

#[test]
fn a_face_change_drops_everything() {
    let mut board = board("wide");
    board.derive_all();
    let creature = board.a_creature();

    board.apply(vec![board.face_flip(creature)]);

    assert_eq!(board.remembered(), 0);
    assert_eq!(memo::inheritance_depth(&board.state), 0);
}

#[test]
fn an_aborted_transaction_inherits_nothing() {
    let mut board = board("wide");
    board.derive_all();
    let creature = board.a_creature();
    let mut events = board.events(vec![board.life_change(), counter_on(creature)]);
    // The second event's precondition fails: the counter is not at 5.
    if let MagicEventKind::ObjectCounterChanged { before, .. } = &mut events[1].kind {
        *before = 5_i64.into();
    }
    let before = board.state.clone();

    assert_eq!(
        apply_committed_batch(&mut board.state, &events),
        Err(EventApplyError::Precondition)
    );

    assert_eq!(board.state, before);
    assert_eq!(board.remembered(), 0, "an undo forgets everything");
    assert_eq!(board.verify(), 0);
}

#[test]
fn a_fork_and_its_parent_keep_their_own_entries() {
    let parent = board("wide");
    parent.derive_all();
    let creature = parent.a_creature();
    let power = parent.power(creature);
    let permanents = parent.permanents().len();

    let mut child = Board {
        state: parent.state.clone(),
        pack: parent.pack.clone(),
        rules: parent.rules.clone(),
    };
    child.apply(vec![counter_on(creature)]);
    assert_eq!(child.power(creature), power + 1);

    assert_eq!(
        parent.derivations_deriving_all(),
        0,
        "the parent's entries are its own"
    );
    let sibling = Board {
        state: parent.state.clone(),
        pack: parent.pack.clone(),
        rules: parent.rules.clone(),
    };
    assert_eq!(
        sibling.derivations_deriving_all(),
        0,
        "a sibling forked afterwards inherits the parent's"
    );
    let _verification = MemoVerification::enter();
    assert_eq!(parent.power(creature), power);
    assert_eq!(sibling.power(creature), power);
    assert!(parent.verify() >= permanents);
    assert!(child.verify() >= permanents);
}

#[test]
fn long_chains_are_flattened_and_stay_visible() {
    let mut board = board("wide");
    board.derive_all();
    let permanents = board.permanents().len();
    for _ in 0..40 {
        board.apply(vec![board.life_change()]);
    }
    assert!(memo::inheritance_depth(&board.state) <= 13);
    assert_eq!(board.derivations_deriving_all(), 0);
    assert_eq!(board.remembered(), permanents);
    assert!(board.verify() >= permanents);
}

#[test]
fn cursor_events_reuse_board_answers_without_aliasing_full_state_identity() {
    let mut board = board("lord");
    board.derive_all();
    let parent = board.state.clone();
    let derived_epoch = parent.memo_epoch.derived();
    let depth = memo::inheritance_depth(&parent);
    let hash = parent.canonical_hash();
    for _ in 0..300 {
        let context = board.state.active_flow_context().unwrap();
        let priority = context.flow().priority.clone();
        let address = board.state.active_flow_address();
        let mutation = board.state.memo_epoch_value();
        board.apply(vec![MagicEventKind::PriorityChanged {
            game: address.game,
            flow: address.flow,
            before: priority.clone(),
            after: priority,
        }]);
        assert_ne!(board.state.memo_epoch_value(), mutation);
        assert_eq!(board.state.memo_epoch.derived(), derived_epoch);
        assert_eq!(memo::inheritance_depth(&board.state), depth);
    }
    assert_ne!(board.state.canonical_hash(), hash);
    assert_eq!(parent.canonical_hash(), hash);
    assert_eq!(board.derivations_deriving_all(), 0);
    assert!(board.verify() >= board.permanents().len());

    board.apply(vec![board.life_change()]);
    assert_ne!(board.state.memo_epoch.derived(), derived_epoch);
    assert_eq!(
        board.remembered(),
        board.permanents().len(),
        "structural Crusade entries survive a player life change"
    );
    assert!(board.verify() >= board.permanents().len());
    let creature = board.a_creature();
    board.apply(vec![counter_on(creature)]);
    assert_eq!(board.remembered(), 0, "structural board answers expire");
    assert!(!memo::remembered_objects(&parent)[0].is_empty());
}

#[test]
fn unmodified_characteristics_match_the_complete_reference() {
    let plain = board("wide");
    // Puzzle admission can prime the memo through the checked reference path.
    memo::invalidate(&plain.state);
    begin_transition_counts();
    plain.derive_all();
    let counts = finish_transition_counts();
    assert!(counts.unmodified_characteristic_derivations > 0);
    // Verification disables the shortcut and compares all cached typed fields.
    assert!(plain.verify() >= plain.permanents().len());
    let layered = board("lord");
    memo::invalidate(&layered.state);
    begin_transition_counts();
    layered.derive_all();
    assert_eq!(
        finish_transition_counts().unmodified_characteristic_derivations,
        0
    );
    assert!(layered.verify() >= layered.permanents().len());
}

#[test]
fn cursor_events_expire_event_bounded_effects_without_changing_the_parent() {
    use crate::state::{
        AffectedSetPolicy, CharacteristicEffectOperation, ContinuousEffect, ContinuousLayer,
        Duration, EffectKind, EffectKindId, EffectState, LayerPart, ObjectReference,
        PowerToughnessLayer, TypedValue,
    };
    let mut board = board("wide");
    let object = board.a_creature();
    let base = board.power(object);
    let operation = EffectKindId(60_731);
    std::sync::Arc::make_mut(&mut board.rules)
        .register_effect_operation(
            operation,
            CharacteristicEffectOperation::AddPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            },
        )
        .unwrap();
    let game = board.state.active_game_id();
    let timestamp = board.state.next_timestamp;
    // Creation advances the cursor once; the following priority event expires it.
    let deadline = EventSeq(board.state.next_event.0 + 1);
    board.apply(vec![MagicEventKind::EffectCreated(Box::new(EffectState {
        id: board.state.effects().next_ids(1).unwrap()[0],
        game,
        flow: None,
        source: RulesSource::Rule(RuleTag(731)),
        controller: Some(PlayerId(1)),
        created_at: timestamp,
        duration: Duration::UntilEvent(deadline),
        program: vizier_content_magic::ProgramId::from_index(0),
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(object)]),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify),
                operation,
                capture_range: 0..3,
                timestamp,
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(object)),
            TypedValue::Integer(1_i64.into()),
            TypedValue::Integer(1_i64.into()),
        ],
    }))]);
    assert_eq!(board.power(object), base + 1);
    let parent = board.state.clone();
    let priority = board
        .state
        .active_flow_context()
        .unwrap()
        .flow()
        .priority
        .clone();
    board.apply(vec![MagicEventKind::PriorityChanged {
        game,
        flow: board.state.active_flow_address().flow,
        before: priority.clone(),
        after: priority,
    }]);
    assert!(board.state.next_event > deadline);
    let fresh = MagicState::from_serialization_record(board.state.serialization_record());
    let fresh_power =
        derive_characteristics_shared(&fresh, board.pack.catalog(), &board.rules, object)
            .unwrap()
            .power
            .unwrap()
            .get();
    assert_eq!(fresh_power, base, "the event deadline expired the effect");
    assert_eq!(
        board.power(object),
        base,
        "the memo must observe the event deadline"
    );
    assert_eq!(
        derive_characteristics_shared(&parent, board.pack.catalog(), &board.rules, object)
            .unwrap()
            .power
            .unwrap()
            .get(),
        base + 1,
        "the parent's event cursor has not advanced"
    );
    board.verify();
}

#[test]
fn event_deadlines_expire_designations_on_cursor_and_object_changes() {
    use crate::state::{
        CardSubstrate, Color, DesignationOccurrenceId, DesignationState, Duration, TypedValue,
        ZoneKind,
    };
    let pack = bench_boards::pack();
    let painter = pack
        .id_for_oracle("baf93873-35e6-4bf2-bdcc-78a5206422fb")
        .unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [
            painter,
            pack.id_for_oracle(bench_boards::CRAW_WURM).unwrap(),
        ]
        .map(|definition| crate::PuzzleCard {
            definition,
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let MagicEngine {
        state,
        characteristic_rules,
        ..
    } = bench_boards::engine_for(&pack, &setup);
    let mut board = Board {
        state,
        pack,
        rules: characteristic_rules,
    };
    let _verify = MemoVerification::enter();
    let object = board
        .state
        .active_objects()
        .find_map(|(id, object)| {
            matches!(&object.representation.card_like()?.substrate,
            CardSubstrate::Components { definition, .. } if *definition == painter)
            .then_some(id)
        })
        .unwrap();
    let unrelated = board
        .permanents()
        .into_iter()
        .find(|id| *id != object)
        .unwrap();
    let original =
        derive_characteristics_shared(&board.state, board.pack.catalog(), &board.rules, object)
            .unwrap();
    assert!(
        !original
            .colors
            .contains(vizier_content_magic::ManaColor::Blue)
    );
    let before = board
        .state
        .objects()
        .get(object)
        .unwrap()
        .designations
        .clone();
    let mut after = before.clone();
    after.push(DesignationState {
        id: DesignationOccurrenceId(board.state.next_transaction.0),
        kind: crate::state::CHOSEN_COLOR_DESIGNATION,
        slot: 0,
        value: TypedValue::Color(Color::Blue),
        source: RulesSource::Rule(RuleTag(731)),
        created_at: board.state.next_timestamp,
        duration: Duration::UntilEvent(EventSeq(board.state.next_event.0 + 1)),
    });
    board.apply(vec![MagicEventKind::ObjectDesignationsChanged {
        object,
        before,
        after,
    }]);
    let changed =
        derive_characteristics_shared(&board.state, board.pack.catalog(), &board.rules, object)
            .unwrap();
    assert!(
        changed
            .colors
            .contains(vizier_content_magic::ManaColor::Blue)
    );
    let parent = board.state.clone();
    for cursor_only in [true, false] {
        board.state = parent.clone();
        let priority = board
            .state
            .active_flow_context()
            .unwrap()
            .flow()
            .priority
            .clone();
        let kind = if cursor_only {
            MagicEventKind::PriorityChanged {
                game: board.state.active_game_id(),
                flow: board.state.active_flow_address().flow,
                before: priority.clone(),
                after: priority,
            }
        } else {
            counter_on(unrelated)
        };
        board.apply(vec![kind]);
        assert_eq!(
            derive_characteristics_shared(&board.state, board.pack.catalog(), &board.rules, object)
                .unwrap(),
            original
        );
        assert_eq!(
            derive_characteristics_shared(&parent, board.pack.catalog(), &board.rules, object)
                .unwrap(),
            changed
        );
        board.verify();
    }
}
