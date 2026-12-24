//! Object payment decisions (118.12a). The loop variable identifies one
//! object for this iteration. The payment result identifies the subset
//! whose controllers declined, across all iterations.
use super::{
    activation,
    bindings::{Extent, Resolution, Scope},
    context::{Lowered, Lowering, NodeCapability},
    objects::{self, Objects},
    operation,
};
use ir::{Instruction, ObjectFilter as Filter, ObjectRef, ObjectSet, Operation};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use vizier_rules::{ActionKind, SelectorKind, ValueType};

/// The result is local to this allocation. An individual decision may
/// name only the current loop object, even when several payments refer
/// to the same controller.
struct Payment {
    binding: u32,
    result: u32,
}

pub(super) fn declined(result_id: u32, instruction: &Instruction) -> Option<&ir::Program> {
    let Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return None;
    };
    let (test, inverted) = super::flow::polarity(condition);
    if !matches!(test, ir::Condition::PaymentChosen(result) if result.0 == result_id) {
        return None;
    }
    let (declined, paid) = if inverted {
        (then, otherwise)
    } else {
        (otherwise, then)
    };
    paid.instructions.is_empty().then_some(declined)
}

impl Payment {
    fn binds(&self, object: &ObjectRef) -> bool {
        matches!(object, ObjectRef::Bound(bound) if bound.0 == self.binding)
    }
    fn unpaid(&self, set: &ObjectSet) -> bool {
        matches!(set, ObjectSet::Unpaid(result) if result.0 == self.result)
    }
    /// Distinguish a creature dealing damage from a creature being dealt damage.
    fn outgoing(&self, event: &ir::DamageEvent) -> bool {
        matches!(event, ir::DamageEvent {
            source_kind: ir::ObjectKind::Permanent, sources: Filter::SameObject(source),
            recipients: ir::DamageRecipients::Any, kind: ir::DamageKind::Combat,
            grouping: ir::DamageGrouping::SourceRecipient, subject: ir::DamageSubject::Recipient,
        } if self.binds(source))
    }
    fn incoming(&self, event: &ir::DamageEvent) -> bool {
        matches!(event, ir::DamageEvent {
            source_kind: ir::ObjectKind::Any, sources: Filter::Any,
            recipients: ir::DamageRecipients::Objects(Filter::SameObject(object)),
            kind: ir::DamageKind::Combat,
            grouping: ir::DamageGrouping::SourceRecipient | ir::DamageGrouping::Recipient,
            subject: ir::DamageSubject::Recipient,
        } if self.binds(object))
    }
    fn prevents_combat_damage(&self, operation: &Operation, both: bool) -> bool {
        let Operation::CreateReplacement {
            event,
            body,
            duration,
            limit: ir::ReplacementLimit::UntilExpired,
        } = operation
        else {
            return false;
        };
        if !matches!(
            one(body),
            Some(Operation::ModifyEvent {
                change: ir::EventChange::PreventDamage(ir::DamagePrevention::All),
            })
        ) {
            return false;
        }
        if both {
            let ir::ReplacementEvent::Either(events) = event else {
                return false;
            };
            let [
                ir::ReplacementEvent::Damage(a),
                ir::ReplacementEvent::Damage(b),
            ] = events.as_slice()
            else {
                return false;
            };
            matches!(duration, ir::Duration::EndOfCombat)
                && (self.incoming(a) && self.outgoing(b) || self.incoming(b) && self.outgoing(a))
        } else {
            matches!(duration, ir::Duration::EndOfTurn)
                && matches!(event, ir::ReplacementEvent::Damage(damage) if self.outgoing(damage))
        }
    }
    fn destroys_at_combat_end(&self, test: &Instruction) -> Option<()> {
        let Operation::CreateDelayedTrigger {
            event,
            start: ir::DelayedStart::Immediately,
            expires: None,
            intervening_if: None,
            body,
        } = one(declined(self.result, test)?)?
        else {
            return None;
        };
        (matches!(event.as_ref(), ir::EventSpec::Turn {point: ir::TurnPoint::CombatEnds, players: ir::PlayerSet::All})
            && matches!(one(body), Some(Operation::Destroy {objects: ObjectSet::One(object), regeneration: true}) if self.binds(object))).then_some(())
    }
    fn rewards_blockers(&self, operation: &Operation) -> bool {
        let Operation::CreateContinuousEffect {
            source: ObjectRef::Source,
            affected: ir::EffectSubjects::Objects(blockers),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::Snapshot,
        } = operation
        else {
            return false;
        };
        if !matches!(
            changes.as_slice(),
            [ir::Change::GrantKeyword(ir::Keyword::FirstStrike)]
        ) {
            return false;
        }
        let Some(filters) = creatures(blockers) else {
            return false;
        };
        filters.iter().any(|f| {
            matches!(
                f,
                Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
        }) && filters.iter().any(|f| {
            matches!(f, Filter::BlockingAny(attacker) if matches!(attacker.as_ref(),
                Filter::InSet(set) if self.unpaid(set)))
        })
    }
}

// Exact conjunction. Neither a fourth predicate nor a missing type may
// be silently dropped by the combat payment action.
fn creatures(objects: &ObjectSet) -> Option<&[Filter]> {
    let ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    (filters.len() == 3
        && filters
            .iter()
            .any(|f| matches!(f, Filter::CardType(CardType::Creature))))
    .then_some(filters)
}

enum UnpaidEffect {
    FirstStrike,
    PreventCombatDamage,
}

impl UnpaidEffect {
    fn emit(
        self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        objects: &ObjectSet,
        cost: &ir::Cost,
    ) -> Lowered<()> {
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse("Cost", cost, NodeCapability::Slot("attacker payment"))
        };
        if !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(_)]) {
            return Err(invalid(lowering));
        }
        let activation = activation::lower_cost(lowering, cost)?;
        let mana = activation.mana_cost.ok_or_else(|| invalid(lowering))?;
        let [crate::ManaSymbol::Generic(generic), tail @ ..] = mana.symbols.as_slice() else {
            return Err(invalid(lowering));
        };
        if *generic == 0 {
            return Err(invalid(lowering));
        }
        // The combat payment action accepts a generic cost for first
        // strike, or a generic cost plus one colored symbol for prevention.
        let color = match (self, tail) {
            (Self::FirstStrike, [])
                if i64::from(*generic) <= i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) =>
            {
                None
            }
            (Self::PreventCombatDamage, [crate::ManaSymbol::Kind(kind)])
                if *kind != crate::ManaKind::Colorless =>
            {
                Some(*kind)
            }
            _ => return Err(invalid(lowering)),
        };
        let ability = scope.bindings.ability(&mut scope.emitter);
        let Objects::Set(selected, maximum) = objects::lower_objects(lowering, scope, objects)?
        else {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Slot("attacker set"),
            ));
        };
        let targets = scope.emitter.register(ValueType::TargetSet);
        scope.emitter.push(vizier_rules::Operation::Select {
            out: targets,
            selector: SelectorKind::TargetsFromObjects,
            inputs: vec![selected],
            maximum,
        });
        let amount = scope.emitter.constant(i64::from(*generic));
        let first_strike = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(vizier_rules::Operation::ConstBool {
            out: first_strike,
            value: color.is_none(),
        });
        let mut inputs = vec![ability, targets, amount, amount, first_strike];
        if let Some(kind) = color {
            inputs.push(
                scope
                    .emitter
                    .constant(crate::compiler_mana::mana_kind_tag(kind)),
            );
        } else {
            let locked = crate::compiler_continuous_captures::target_effect_captures()[0];
            scope.emitter.capture(locked);
            // The catalog must hold the keyword that the blockers gain.
            scope.keywords.push(crate::GrantedKeyword::FirstStrike);
            scope.continuous.push(
                crate::compiler_continuous_effect::constant_keyword_contribution_for_capture(
                    crate::GrantedKeyword::FirstStrike,
                    locked,
                ),
            );
        }
        operation::apply(
            scope,
            ActionKind::CombatTargetPaymentChoice,
            inputs,
            maximum,
        );
        Ok(())
    }
}

fn one(body: &ir::Program) -> Option<&Operation> {
    let [Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    Some(operation)
}

fn generic(cost: &ir::Cost) -> Option<i64> {
    let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Generic(n)] = symbols.as_slice() else {
        return None;
    };
    (*n > 0).then_some(i64::from(*n))
}

/// The payment action needs the legal targets themselves. Projecting
/// them to objects would lose the capture used at the end of combat.
pub(super) fn targeted(
    announcement: &ir::Announcement,
    specs: &[crate::TargetSpec],
    program: &ir::Program,
) -> Option<super::frame::NodeBody> {
    let [target] = specs else { return None };
    let [printed] = announcement.targets.as_slice() else {
        return None;
    };
    let Filter::AllOf(filters) = &printed.filter else {
        return None;
    };
    if target.count_binding != crate::TargetCountBinding::ExactlyChosenX
        || !target.distinct
        || printed.distribute.is_some()
        || !matches!(printed.kind, ir::TargetKind::Object(ref domain) if domain.kind == ir::ObjectKind::Permanent && domain.zones == [ir::EventZone::Battlefield])
        || !matches!(
            filters.as_slice(),
            [Filter::Attacking, Filter::CardType(CardType::Creature)]
                | [Filter::CardType(CardType::Creature), Filter::Attacking]
        )
    {
        return None;
    }
    let [
        Instruction::ForEachObject {
            objects: ObjectSet::Targets(ir::TargetSlot(0)),
            binding,
            body,
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::PayCost {
                    optional: true,
                    cost,
                    player: ir::PlayerRef::ControllerOf(object),
                },
        },
        unpaid,
        Instruction::If {
            condition:
                ir::Condition::PaymentAlternative {
                    result: choice,
                    index: 0,
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let payment = Payment {
        binding: binding.0,
        result: result.0,
    };
    if !payment.binds(object)
        || result.0 != choice.0
        || !otherwise.instructions.is_empty()
        || !payment.prevents_combat_damage(one(then)?, true)
    {
        return None;
    }
    payment.destroys_at_combat_end(unpaid)?;
    let [ir::CostPart::Choice(alternatives)] = cost.parts.as_slice() else {
        return None;
    };
    let [partial, full] = alternatives.as_slice() else {
        return None;
    };
    let (partial, full) = (generic(partial)?, generic(full)?);
    if partial >= full {
        return None;
    }
    let program = crate::compiler_schedule::plan::combat_target_payment_program(
        target.maximum,
        full,
        partial,
    );
    let delayed = crate::compiler_schedule::linked_destroy_program(None, true);
    Some(super::frame::NodeBody {
        targets: specs.to_vec(),
        scheduled: Some(Box::new(super::group::scheduled_part(
            crate::TriggerStep::EndOfCombat,
            delayed,
        ))),
        ..super::frame::NodeBody::from_program(program)
    })
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Option<Lowered<()>> {
    if scope.extent != Extent::Whole || scope.bindings.announces() || !scope.emitter.body_is_empty()
    {
        return None;
    }
    match scope.resolution {
        Resolution::Activated => combat(lowering, scope, program),
        Resolution::Spell => destruction(lowering, scope, program),
        Resolution::Triggered => attached_payment(scope, program),
        Resolution::Other => None,
    }
}
fn combat(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        Instruction::ForEachObject {
            objects,
            binding,
            body,
        },
        rest @ ..,
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    // Only the domain is constrained by the action. The shared selector
    // applies *all* qualifiers on that domain, including color and flying.
    let ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    if !filters.iter().any(|f| matches!(f, Filter::Attacking))
        || !filters
            .iter()
            .any(|f| matches!(f, Filter::CardType(CardType::Creature)))
    {
        return None;
    }
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::PayCost {
                    player: ir::PlayerRef::ControllerOf(payer),
                    cost,
                    optional: true,
                },
        },
        branch @ ..,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let payment = Payment {
        binding: binding.0,
        result: result.0,
    };
    if !payment.binds(payer) {
        return None;
    }
    let effect = match (branch, rest) {
        ([], [Instruction::Effect { operation, .. }]) if payment.rewards_blockers(operation) => {
            UnpaidEffect::FirstStrike
        }
        ([test], []) => {
            let [Instruction::Effect { operation, .. }] =
                declined(payment.result, test)?.instructions.as_slice()
            else {
                return None;
            };
            if !payment.prevents_combat_damage(operation, false) {
                return None;
            }
            UnpaidEffect::PreventCombatDamage
        }
        _ => return None,
    };
    Some(effect.emit(lowering, scope, objects, cost))
}

/// The upkeep player pays with one random discard. The observed host
/// untaps only in the positive branch of this same payment.
pub(crate) fn attached_discard(body: &ir::Program) -> Option<()> {
    use ir::{
        Condition, CostPart, Instruction, ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef,
    };

    let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player: PlayerRef::EventSubject,
                    cost,
                    optional: true,
                },
            result: paid,
        },
        Instruction::If {
            condition: Condition::PaymentChosen(result),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if paid.0 != result.0
        || !otherwise.instructions.is_empty()
        || !matches!(
            cost.parts.as_slice(),
            [CostPart::Discard {
                count: ir::Expr::Constant(1),
                filter: ObjectFilter::Any,
                random: true,
            }]
        )
        || !matches!(
            then.instructions.as_slice(),
            [Instruction::Effect {
                operation: Operation::SetTapped {
                    objects: ObjectSet::One(ObjectRef::EventSubject),
                    tapped: false,
                },
                ..
            }]
        )
    {
        return None;
    }
    Some(())
}

/// A step trigger remembers its attached permanent as an object, not
/// a target. The player observed at the step chooses which cost to pay.
fn attached_payment(scope: &mut Scope, program: &ir::Program) -> Option<Lowered<()>> {
    if scope.observed_permanent != Some(super::event_subject::ObservedPermanent::StepHost) {
        return None;
    }
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::PayCost {
                    player: ir::PlayerRef::EventSubject,
                    cost,
                    optional: true,
                },
        },
        test,
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [ir::CostPart::Choice(alternatives)] = cost.parts.as_slice() else {
        return None;
    };
    let [mana, life] = alternatives.as_slice() else {
        return None;
    };
    let [ir::CostPart::Mana(symbols)] = mana.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Generic(generic)] = symbols.as_slice() else {
        return None;
    };
    let [ir::CostPart::Life(ir::Expr::Constant(life))] = life.parts.as_slice() else {
        return None;
    };
    if *generic == 0 || !matches!(u16::try_from(*life), Ok(1..)) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::One(ObjectRef::EventSubject),
                    regeneration,
                },
            ..
        },
    ] = declined(result.0, test)?.instructions.as_slice()
    else {
        return None;
    };
    scope.event_subject_read = true;
    let object = scope.emitter.parameter(ValueType::Object);
    let objects = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(vizier_rules::Operation::AsObjectSet {
        out: objects,
        input: object,
    });
    protect(
        scope,
        objects,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        *regeneration,
        crate::DestructionPaymentPayer::ObservedPlayer,
        i64::from(*generic),
        *life,
    );
    Some(Ok(()))
}

fn protect(
    scope: &mut Scope,
    objects: vizier_rules::Register,
    maximum: u16,
    regeneration: bool,
    payer: crate::DestructionPaymentPayer,
    mana: i64,
    life: i64,
) {
    let allowed = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(vizier_rules::Operation::ConstBool {
        out: allowed,
        value: regeneration,
    });
    let who = scope.emitter.constant(match payer {
        crate::DestructionPaymentPayer::ObservedPlayer => 1,
        crate::DestructionPaymentPayer::AnyPlayer => 2,
    });
    let mana = scope.emitter.constant(mana);
    let payment = scope.emitter.constant(life);
    operation::apply(
        scope,
        ActionKind::DestructionPayment,
        vec![objects, allowed, who, mana, payment],
        maximum,
    );
}

/// An allocation and the disposition of the unpaid set resume as one
/// action. Never pair an allocation with another payment's set.
fn destruction(
    lowering: &mut Lowering,
    scope: &mut Scope,
    program: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::AllocateObjectPayments {
                    objects,
                    players: ir::PlayerSet::All,
                    controllers_only: false,
                    cost,
                },
        },
        Instruction::Effect {
            operation:
                Operation::Destroy {
                    objects: ObjectSet::Unpaid(result_set),
                    regeneration,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if result_set.0 != result.0
        || !matches!(
            objects,
            ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                ..
            }
        )
    {
        return None;
    }
    let [part @ ir::CostPart::Life(amount)] = cost.parts.as_slice() else {
        return None;
    };
    Some((|| {
        let crate::AdditionalCostSpec::PayLife(crate::NumberExpr::Constant(life)) =
            super::cost::lower_life(lowering, part, amount)?
        else {
            return Err(lowering.refuse(
                "CostPart",
                part,
                NodeCapability::Slot("fixed life per object"),
            ));
        };
        let Objects::Set(set, maximum) = objects::lower_objects(lowering, scope, objects)? else {
            return Err(lowering.refuse("ObjectSet", objects, NodeCapability::Slot("payment set")));
        };
        protect(
            scope,
            set,
            maximum,
            *regeneration,
            crate::DestructionPaymentPayer::AnyPlayer,
            0,
            life,
        );
        Ok(())
    })())
}

/// The observed object is the spell on the stack (601.2i). Its controller
/// is offered a sacrifice during resolution, with no target to announce.
pub(super) fn counter_unless_sacrificed(
    lowering: &mut Lowering,
    trigger: &mut super::trigger::NodeTrigger,
    program: &ir::Program,
) -> Option<Lowered<super::frame::NodeBody>> {
    let [
        Instruction::Effect {
            result,
            operation:
                Operation::PayCost {
                    player: ir::PlayerRef::AbilityController,
                    optional: true,
                    cost,
                },
        },
        branch,
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [
        part @ ir::CostPart::Sacrifice {
            objects,
            choose: Some(choose @ ir::Count::Exactly(ir::Expr::Constant(1))),
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::Counter {
                    objects: ObjectSet::One(ObjectRef::Source),
                    destination: ir::MovementDestination::OwnersGraveyard(arrival),
                    destination_when: None,
                },
            ..
        },
    ] = declined(result.0, branch)?.instructions.as_slice()
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    Some(
        super::cost::optional_sacrifice(
            lowering,
            part,
            objects,
            choose,
            crate::ResolutionSacrificeOutcome::DeclinedOrUnavailable,
        )
        .map(|payment| {
            trigger.spec.subject = crate::TriggerSubject::Any;
            trigger.spec.object_filter = Some(crate::TargetSpecPredicate::Spell);
            trigger.bind_controller_sacrifice(payment);
            super::frame::NodeBody::from_program(crate::compiler_triggers::counter_observed_spell())
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::{CompilePath, tests::probe_source};

    #[test]
    fn payment_references_are_lexical() {
        let receipt = Payment {
            binding: 4,
            result: 7,
        };
        assert!(receipt.binds(&ObjectRef::Bound(ir::LoopBinding(4))));
        assert!(!receipt.binds(&ObjectRef::Bound(ir::LoopBinding(7))));
        assert!(receipt.unpaid(&ObjectSet::Unpaid(ir::ResultId(7))));
        assert!(!receipt.unpaid(&ObjectSet::Unpaid(ir::ResultId(4))));
        let branch = |id| Instruction::If {
            condition: ir::Condition::Not(Box::new(ir::Condition::PaymentChosen(ir::ResultId(id)))),
            then: ir::Program {
                instructions: vec![],
            },
            otherwise: ir::Program {
                instructions: vec![],
            },
        };
        assert!(declined(receipt.result, &branch(7)).is_some());
        assert!(declined(receipt.result, &branch(4)).is_none());
    }

    fn payment(kind: &str, text: &str, action: ActionKind) {
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let input = probe_source(kind, text);
        let (path, node) = compiler.compile_with_path(&input, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&input)
        );
        let node = node.unwrap();
        let ability = &node.abilities[0];
        assert!(ability.spec.effects.is_empty());
        assert!(ability.program.operations.iter().any(|op|matches!(op,
            vizier_rules::Operation::ApplyAction{kind,continuation_slot:Some(0),..} if *kind == action
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn blockers_reference_the_unpaid_attackers() {
        payment(
            "Enchantment",
            "{U}{U}: For each attacking creature without flying, its controller may pay {1}. If that player doesn't, creatures you control blocking that creature gain first strike until end of turn.",
            ActionKind::CombatTargetPaymentChoice,
        );
    }

    #[test]
    fn prevention_follows_the_paying_creature() {
        payment(
            "Enchantment",
            "Sacrifice a white creature: For each attacking red creature, prevent all combat damage that would be dealt by that creature this turn unless its controller pays {2}{R}.",
            ActionKind::CombatTargetPaymentChoice,
        );
    }

    #[test]
    fn allocated_life_protects_only_paid_lands() {
        payment(
            "Sorcery",
            "For each land, destroy that land unless any player pays 1 life.",
            ActionKind::DestructionPayment,
        );
    }
}
