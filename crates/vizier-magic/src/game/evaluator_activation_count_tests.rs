use std::collections::BTreeSet;

use vizier_content_magic::{AbilityDefId, BasicLandType};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, RegionKind, Register, RulesetBuilder, ValueType,
};

use super::{ProgramEffect, RuntimeQueries, RuntimeValue, evaluate};
use crate::state::{ObjectLocation, ObjectReference, TargetRef};

struct ActivationCountQueries;

impl RuntimeQueries for ActivationCountQueries {
    fn target_is_legal(&self, _target_spec: u32, _target: &TargetRef) -> bool {
        false
    }

    fn object_controller(&self, _object: &ObjectReference) -> Option<PlayerId> {
        None
    }

    fn object_owner(&self, _object: &ObjectReference) -> Option<PlayerId> {
        None
    }

    fn target_owner(&self, _target: &TargetRef) -> Option<PlayerId> {
        None
    }

    fn region(&self, _kind: RegionKind, _owner: Option<PlayerId>) -> Option<ObjectLocation> {
        None
    }

    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        Some(self.players_in_turn_order())
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        Vec::new()
    }

    fn object_mana_value(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }

    fn object_toughness(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }

    fn object_chosen_basic_land_type(&self, _object: &ObjectReference) -> Option<i64> {
        None
    }

    fn object_characteristic_count(
        &self,
        _object: &ObjectReference,
        _selector: i64,
    ) -> Option<i64> {
        None
    }

    fn ability_activations_this_turn(
        &self,
        object: &ObjectReference,
        ability: AbilityDefId,
    ) -> Option<i64> {
        (object == &ObjectReference::Live(ObjectId::from_parts(12, 1))
            && ability == AbilityDefId::from_index(7))
        .then_some(4)
    }

    fn object_attacked_this_turn(&self, object: &ObjectReference) -> Option<bool> {
        Some(object == &ObjectReference::Live(ObjectId::from_parts(12, 1)))
    }

    fn active_player(&self) -> super::RuntimeLookup<PlayerId> {
        super::RuntimeLookup::Present(PlayerId(3))
    }

    fn object_continuously_controlled_by_since_turn_start(
        &self,
        object: &ObjectReference,
        player: PlayerId,
    ) -> Option<bool> {
        Some(object == &ObjectReference::Live(ObjectId::from_parts(12, 1)) && player == PlayerId(3))
    }

    fn player_hand_size(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn player_life_total(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn controlled_basic_land_count(
        &self,
        _player: PlayerId,
        _land_type: BasicLandType,
    ) -> Option<i64> {
        None
    }

    fn player_damage_this_turn(&self, _player: PlayerId) -> Option<i64> {
        None
    }

    fn object_counter_count(&self, _target: &TargetRef, _counter_kind: i64) -> Option<i64> {
        None
    }

    fn creatures_died_this_turn(&self) -> Option<i64> {
        None
    }

    fn target_controller(&self, _target: &TargetRef) -> Option<PlayerId> {
        None
    }

    fn target_power(&self, _target: &TargetRef) -> Option<i64> {
        None
    }
}

#[test]
fn ability_activation_count_query_emits_the_runtime_value() {
    let object = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let player = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object, ability, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: count,
                kind: QueryKind::AbilityActivationsThisTurn,
                inputs: vec![object, ability],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, count],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");

    assert_eq!(
        evaluate(
            &ActivationCountQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Object(ObjectReference::Live(ObjectId::from_parts(12, 1))),
                RuntimeValue::Ability(AbilityDefId::from_index(7)),
                RuntimeValue::Player(PlayerId(3)),
            ],
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(3),
            amount: 4,
        }])
    );
}

#[test]
fn object_attack_history_query_drives_typed_control_flow() {
    let object = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let attacked = Register::new(2, ValueType::Bool);
    let one = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: attacked,
                kind: QueryKind::ObjectAttackedThisTurn,
                inputs: vec![object],
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::If {
                condition: attacked,
                then_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, one],
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let player_value = RuntimeValue::Player(PlayerId(3));

    assert_eq!(
        evaluate(
            &ActivationCountQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Object(ObjectReference::Live(ObjectId::from_parts(12, 1))),
                player_value.clone(),
            ],
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(3),
            amount: 1,
        }])
    );
    assert_eq!(
        evaluate(
            &ActivationCountQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Object(ObjectReference::Live(ObjectId::from_parts(13, 1))),
                player_value,
            ],
        ),
        Ok(Vec::new())
    );
}

#[test]
fn active_player_and_continuous_control_queries_compose() {
    let object = Register::new(0, ValueType::Object);
    let active = Register::new(1, ValueType::Player);
    let controlled = Register::new(2, ValueType::Bool);
    let one = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: active,
                kind: QueryKind::ActivePlayer,
                inputs: Vec::new(),
            },
            Operation::Query {
                out: controlled,
                kind: QueryKind::ObjectContinuouslyControlledBySinceTurnStart,
                inputs: vec![object, active],
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::If {
                condition: controlled,
                then_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![active, one],
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");

    assert_eq!(
        evaluate(
            &ActivationCountQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Object(ObjectReference::Live(
                ObjectId::from_parts(12, 1),
            ))],
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(3),
            amount: 1,
        }])
    );
}
