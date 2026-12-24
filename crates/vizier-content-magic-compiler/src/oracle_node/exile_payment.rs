//! A simultaneous move can supply the objects for both branches of a payment.
//! Keep the original object slots stable even when one move is replaced.

use super::super::{
    bindings::{Resolution, Scope},
    frame::NodeBody,
};
use super::Payment;
use crate::compiler_resolution_movement::{ObjectStage, simultaneous_target_and_source};
use crate::{ResolutionObjectOwnerSpec as Owner, ZoneMoveDestination, ZoneMovePlacement};
use oracle_ir_grammar::model::ir::{
    self, EventZone, MovementDestination as Destination, ObjectRef as Object, ObjectSet as Set,
    Operation, PlayerRef as Player,
};
use vizier_rules::{Program, RegionKind};

#[derive(Debug)]
pub(in crate::oracle_node) struct Exile {
    result: u32,
    payment: Option<(u16, Program, Program)>,
}

fn object_index(object: &Object) -> Option<u16> {
    if matches!(object, Object::Source) {
        Some(0)
    } else if matches!(
        object,
        Object::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    ) {
        Some(1)
    } else {
        None
    }
}

pub(in crate::oracle_node) fn prepare(
    scope: &mut Scope,
    objects: &Set,
    destination: &Destination,
    qualifiers: &[ir::SelectionConstraint],
) -> bool {
    let Set::Union(members) = objects else {
        return false;
    };
    let [Set::One(a), Set::One(b)] = members.as_slice() else {
        return false;
    };
    let Some(result) = scope.result.filter(|id| *id != u32::MAX) else {
        return false;
    };
    if scope.resolution != Resolution::Activated
        || !scope.whole_step
        || scope.final_step
        || scope.exile_payment.is_some()
        || !qualifiers.is_empty()
        || !scope
            .bindings
            .sole_target(0)
            .is_some_and(|t| scope.emitter.validated_target_prefix(t.register))
        || !matches!(destination,Destination::Exile{visibility:ir::ExileVisibility::FaceUp,arrival} if arrival.states.is_empty() && arrival.counters.is_empty())
        || !matches!(
            (object_index(a), object_index(b)),
            (Some(0), Some(1)) | (Some(1), Some(0))
        )
    {
        return false;
    }
    scope.exile_payment = Some(Box::new(Exile {
        result,
        payment: None,
    }));
    true
}

impl Exile {
    fn arrival(&self, object: &Object) -> Option<u16> {
        let Object::MoveArrivalFrom {
            result,
            departure,
            zone: EventZone::Exile,
        } = object
        else {
            return None;
        };
        (result.0 == self.result)
            .then(|| object_index(departure))
            .flatten()
    }
    fn branch(&self, program: &ir::Program) -> Option<Program> {
        let mut stage = ObjectStage::from_exile(2)?;
        if program.instructions.is_empty() {
            return None;
        }
        let mut assigned = [false; 2];
        for instruction in &program.instructions {
            let ir::Instruction::Effect { operation, .. } = instruction else {
                return None;
            };
            if let Operation::AssignOwner { object, owner } = operation {
                let index = self.arrival(object)?;
                if std::mem::replace(&mut assigned[usize::from(index)], true) {
                    return None;
                }
                let owner = if let Player::OwnerOf(other) = owner {
                    let other = object_index(other)?;
                    if assigned[usize::from(other)] {
                        return None;
                    }
                    Owner::ResolutionObjectOwner(other)
                } else if matches!(owner, Player::AbilityController) {
                    Owner::AbilityController
                } else {
                    return None;
                };
                stage.assign_owner(index, owner, Some(RegionKind::Exile))?;
            } else if let Operation::Move {
                objects:
                    Set::InZone {
                        objects,
                        zone: EventZone::Exile,
                    },
                destination: Destination::OwnersGraveyard(arrival),
                qualifiers,
            } = operation
                && arrival.states.is_empty()
                && arrival.counters.is_empty()
                && qualifiers.is_empty()
                && let Set::One(object) = objects.as_ref()
                && program.instructions.len() == 1
            {
                stage.move_to(
                    self.arrival(object)?,
                    ZoneMoveDestination::OwnerRegion {
                        region: RegionKind::Graveyard,
                        placement: ZoneMovePlacement::Top,
                    },
                )?;
            } else {
                return None;
            }
        }
        Some(stage.finish())
    }

    pub(super) fn pay(&mut self, pair: &Payment<'_>) -> Option<()> {
        let Player::OwnerOf(object) = pair.player else {
            return None;
        };
        let [ir::CostPart::Life(ir::Expr::Constant(life))] = pair.cost.parts.as_slice() else {
            return None;
        };
        let amount = u16::try_from(*life).ok()?;
        if amount == 0
            || !pair.optional
            || object_index(object) != Some(1)
            || self.payment.is_some()
            || self.result == pair.receipt
        {
            return None;
        }
        let (accepted, declined) = if pair.negated {
            (pair.otherwise, pair.then)
        } else {
            (pair.then, pair.otherwise)
        };
        self.payment = Some((amount, self.branch(accepted)?, self.branch(declined)?));
        Some(())
    }

    pub(in crate::oracle_node) fn finish(
        self,
        targets: Vec<crate::TargetSpec>,
    ) -> Option<NodeBody> {
        if targets != [crate::ability_spec::one(opponent_owned())] {
            return None;
        }
        let (amount, paid, declined) = self.payment?;
        let exile = ZoneMoveDestination::SharedRegion {
            region: RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        };
        let preparation = simultaneous_target_and_source(exile, exile)?;
        let mut body = NodeBody::from_program(paid);
        body.targets = targets;
        body.resolution_objects = vec![
            crate::ResolutionObjectSpec::Source,
            crate::ResolutionObjectSpec::TargetGroup(1),
        ];
        body.payment = Some(Box::new(crate::ResolutionPaymentSpec {
            cost: crate::ResolutionPaymentCostSpec::Life { amount },
            payer: crate::TriggerPlayer::TargetOwner { target_group: 1 },
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: vec![],
            alternate_effects: vec![],
        }));
        body.payment_branches = Some(Box::new((preparation, declined)));
        Some(body)
    }
}

pub(in crate::oracle_node) fn opponent_owned() -> crate::TargetSpecPredicate {
    use crate::{TargetSpecControllerRelation, TargetSpecOwnerRelation, TargetSpecPredicate};
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: Vec::new(),
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: TargetSpecControllerRelation::Any,
        owner: TargetSpecOwnerRelation::OpponentOfSourceController,
        nontoken: true,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

#[test]
fn exile_arrival_needs_the_same_move_and_departing_object() {
    let stage = Exile {
        result: 3,
        payment: None,
    };
    let arrival = |result, departure, zone| Object::MoveArrivalFrom {
        result: ir::ResultId(result),
        departure: Box::new(departure),
        zone,
    };
    assert_eq!(
        stage.arrival(&arrival(3, Object::Source, EventZone::Exile)),
        Some(0)
    );
    assert_eq!(
        stage.arrival(&arrival(4, Object::Source, EventZone::Exile)),
        None
    );
    assert_eq!(
        stage.arrival(&arrival(3, Object::Source, EventZone::Graveyard)),
        None
    );
    let target = |slot| Object::Target {
        slot: ir::TargetSlot(slot),
        index: 0,
    };
    assert_eq!(
        stage.arrival(&arrival(3, target(0), EventZone::Exile)),
        Some(1)
    );
    assert_eq!(
        stage.arrival(&arrival(3, target(1), EventZone::Exile)),
        None
    );
}
