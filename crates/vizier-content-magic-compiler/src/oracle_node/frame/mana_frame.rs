//! Mana production in modes and the bodies and costs of mana abilities.
use super::{
    ActionKind, Lowered, Lowering, NodeActivation, NodeBody, NodeCapability, Operation, Program,
    ProgramKind, ProposalKind, TYPE, ir,
};

/// The definition applies its spending rule to every unit produced on
/// resolution (rule 106.6). A mode without a production adds no units.
pub(super) fn shared_restriction(
    modes: &[NodeBody],
) -> Result<Option<crate::ManaSpendRestrictionSpec>, NodeCapability> {
    let Some(rule) = modes.iter().find_map(|mode| mode.mana_restriction) else {
        return Ok(None);
    };
    for mode in modes {
        let produces = mode.program.required_capabilities.iter().any(|capability| {
            matches!(
                capability,
                vizier_rules::Capability::CoreAction(
                    ActionKind::AddResource
                        | ActionKind::AddValidatedResource
                        | ActionKind::ProduceColoredMana
                        | ActionKind::ProducePhaseMana
                        | ActionKind::TapTargetForManaValue
                )
            )
        });
        if (produces || mode.mana_restriction.is_some()) && mode.mana_restriction != Some(rule) {
            return Err(NodeCapability::Engine(
                "different mana spending rules across modes",
            ));
        }
    }
    Ok(Some(rule))
}

/// Whether the body has a reflexive trigger that no instruction creates. The
/// engine observes the activation of its mana ability instead (rule 603.12).
fn triggers_on_activation(body: &NodeBody) -> bool {
    body.scheduled.as_ref().is_some_and(|part| {
        part.role
            == crate::oracle_node::group::PartRole::CreatedWatch(
                vizier_content_magic::REFLEXIVE_LINK_ROLE,
            )
    }) && !body
        .program
        .parameters
        .iter()
        .any(|parameter| parameter.value_type == vizier_rules::ValueType::Ability)
}

/// What a mana ability may change or pay, and what only a mana ability may
/// choose.
pub(super) fn admit(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    mana_ability: bool,
    counter_mana: bool,
    activation: &NodeActivation,
    body: &mut NodeBody,
) -> Lowered<()> {
    if mana_ability {
        bind_player_first(&mut body.program);
    } else if triggers_on_activation(body) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("reflexive trigger of mana outside a mana ability"),
        ));
    }
    if mana_ability
        && body
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::CounterChangeProposal)
        && (activation.source_disposition != crate::ActivationSourceDisposition::None
            || activation.source_counter_cost.is_some()
            || activation
                .zones
                .as_deref()
                .is_some_and(|zones| zones != [crate::AbilityZone::Battlefield]))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("mana source counter after source cost"),
        ));
    }
    if mana_ability && let Some(reason) = unsupported_mana_cost(activation) {
        return Err(lowering.refuse(TYPE, ability, NodeCapability::Engine(reason)));
    }
    // A loyalty or targeted ability may still restrict the fixed mana that
    // its resolution adds (rule 106.6).
    if !mana_ability
        && !counter_mana
        && (!body.mana_kinds.is_empty() || body.program.kind == ProgramKind::ActivatedCost)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("mana choice outside a mana ability"),
        ));
    }
    Ok(())
}

/// Immediate mana production has a narrower payment path than a
/// stack activation. Keep its refusals together at the frame boundary.
pub(super) fn unsupported_mana_cost(activation: &NodeActivation) -> Option<&'static str> {
    use crate::{AdditionalCostExtension as Cost, AdditionalCostSpec as Spec};
    let costs = &activation.additional_costs;
    if costs
        .iter()
        .any(|cost| matches!(cost, Spec::Extension(Cost::Blight(_))))
    {
        return Some("blight mana ability");
    }
    // A mana ability asks for no number of a cost but an X that the
    // activator announces with it (rules 605.3b and 602.2b).
    if costs.iter().any(|cost| {
        matches!(cost, Spec::Extension(Cost::Counted { .. }))
            && !super::super::counted_cost::counts_announced(cost)
    }) {
        return Some("a cost with a number that the payer fixes in a mana ability");
    }
    // A mana ability is activated inside a payment, which names no counters.
    if costs
        .iter()
        .any(|cost| matches!(cost, Spec::Extension(Cost::RemoveAnyCounters { .. })))
    {
        return Some("a counter removal of a kind the payer chooses in a mana ability");
    }
    if activation.dynamic_mana_cost.is_some() {
        return Some("dynamic payment on a mana ability");
    }
    if costs
        .iter()
        .any(|cost| matches!(cost, Spec::PutSourceCounters { .. }))
        && !matches!(costs.as_slice(), [Spec::PutSourceCounters { .. }])
    {
        return Some("source counter placement mana ability");
    }
    // The hand holds the spell that a payment is for, so only an ability
    // that no payment includes can discard it.
    if costs.contains(&Spec::Extension(Cost::DiscardHand))
        && activation.timing != crate::ActivationTiming::Instant
    {
        return Some("discard hand mana ability");
    }
    if costs.contains(&Spec::Extension(Cost::TapAttachedPermanent)) {
        return Some("tap attached permanent mana ability");
    }
    if costs.contains(&Spec::Extension(Cost::ExertSource))
        && !matches!(costs.as_slice(), [Spec::Extension(Cost::ExertSource)])
    {
        return Some("exert mana ability");
    }
    None
}

fn conditional_mana_ops(operations: &[Operation]) -> bool {
    operations.iter().all(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return conditional_mana_ops(then_operations) && conditional_mana_ops(else_operations);
        }
        matches!(
            operation,
            Operation::ConstInt { .. }
                | Operation::ConstBool { .. }
                | Operation::ConstSubtype { .. }
                | Operation::ResolveRegion { .. }
                | Operation::Select { .. }
                | Operation::SelectMatching { .. }
                | Operation::CountMoves { .. }
                | Operation::Query { .. }
                | Operation::AggregateObjects { .. }
                | Operation::CheckedAdd { .. }
                | Operation::CheckedSubtract { .. }
                | Operation::CheckedSubtractFloorZero { .. }
                | Operation::CheckedMultiply { .. }
                | Operation::CheckedDivide { .. }
                | Operation::CompareInt { .. }
                | Operation::Return
                | Operation::ApplyAction {
                    kind: ActionKind::AddResource | ActionKind::AddValidatedResource,
                    ..
                }
        )
    })
}

fn adds_mana_ops(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            adds_mana_ops(then_operations) || adds_mana_ops(else_operations)
        } else if let Operation::ForEach { operations, .. } = operation {
            adds_mana_ops(operations)
        } else {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::AddResource | ActionKind::AddValidatedResource,
                    ..
                }
            )
        }
    })
}

/// A payment binds the player of a mana ability first. A test of the source,
/// such as "if a card is exiled with this land", reads the source before the
/// production names the player.
pub(super) fn bind_player_first(program: &mut Program) {
    if let Some(at) = program
        .parameters
        .iter()
        .position(|parameter| parameter.value_type == vizier_rules::ValueType::Player)
    {
        program.parameters[..=at].rotate_right(1);
    }
}

/// A mana ability can capture its production for a continuous effect
/// on the same permanent. Resolve with no stack object (rule 605.3b).
fn captures_mana_color(activation: &NodeActivation, body: &NodeBody, tested: &mut Program) -> bool {
    let [contribution] = body.continuous.as_slice() else {
        return false;
    };
    if !activation.leaves_source_in_place()
        || !body.targets.is_empty()
        || body.modes.is_some()
        || body.mana_kinds.is_empty()
    {
        return false;
    }
    bind_player_first(tested);
    vizier_content_magic::mana_color_capture(tested, contribution).is_some()
}

/// An activated ability that announces no target and adds mana is a mana
/// ability (rule 605.1a). Both program kinds resolve immediately. A
/// production that also deals damage to the controller runs through
/// resolution so replacements can apply to the damage (rule 605.3a).
pub(super) fn mana_program_kind(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    activation: &NodeActivation,
    body: &NodeBody,
) -> Lowered<Option<ProgramKind>> {
    use vizier_rules::{Operation, ValueType};
    if body.restores_linked_exile_mana {
        return Ok(Some(ProgramKind::Resolution));
    }
    if super::depletion::payable(ability, activation)
        && body.targets.is_empty()
        && body.modes.is_none()
    {
        return Ok(Some(ProgramKind::Resolution));
    }
    // The ordinary activation payment supplies the sacrificed object's
    // last-known snapshot to a resolution program. The mana payment path
    // has this contract only for one mandatory sacrifice and one fixed
    // production whose amount is that object's mana value.
    if matches!(
        activation.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Sacrifice(_)
            | crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificeAnotherPermanent(_)
            )]
    ) && activation.source_disposition == crate::ActivationSourceDisposition::None
        && body.targets.is_empty()
        && body.modes.is_none()
        && body.mana_kinds.is_empty()
        && let [player, object] = body.program.parameters.as_slice()
        && player.value_type == ValueType::Player
        && object.value_type == ValueType::Object
        && let [
            Operation::ConstInt { out: resource, .. },
            Operation::Query {
                out: amount,
                kind: vizier_rules::QueryKind::ObjectManaValue,
                inputs,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: action,
                ..
            },
            Operation::Return,
        ] = body.program.operations.as_slice()
        && inputs.as_slice() == [*object]
        && action.as_slice() == [*player, *resource, *amount]
    {
        return Ok(Some(ProgramKind::Resolution));
    }
    // Drawing from a library excludes a mana ability (605.1a).
    if body
        .program
        .required_capabilities
        .contains(&vizier_rules::Capability::DrawProposal)
    {
        return Ok(None);
    }
    // A mana ability has no stack object (605.3b). Its program is evaluated
    // once, before its cost is paid, so no test can read what an earlier
    // instruction or the cost left.
    // Adding mana changes no object, so a later test reads the same game. A
    // cost that only taps changes nothing that the test of a mana ability
    // names. With another cost, the single early reading would be stale.
    let taps_only = activation.additional_costs.is_empty()
        && activation.source_disposition == crate::ActivationSourceDisposition::None
        && activation.source_counter_cost.is_none();
    let mut tested = body.program.clone();
    if captures_mana_color(activation, body, &mut tested) {
        return Ok(Some(ProgramKind::Resolution));
    }
    if taps_only {
        tested
            .operations
            .retain(|operation| !adds_mana_ops(std::slice::from_ref(operation)));
    }
    // A test of one object is read before the cost removes a counter.
    if (vizier_rules::choice_prefix::tests_after_effect(&tested)
        || vizier_rules::choice_prefix::reads_fact_after_change(&tested)
        || vizier_rules::choice_prefix::reads_set_after_other_change(&tested)
        || activation.source_counter_cost.is_some()
            && vizier_rules::choice_prefix::tests_object(&tested))
        && body.targets.is_empty()
        && (!body.mana_kinds.is_empty() || adds_mana_ops(&body.program.operations))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("object test after an effect of a mana ability"),
        ));
    }
    // The production owner can supply a complete, guarded mana program
    // whose addition occurs inside a branch.
    if body.program.kind == ProgramKind::ActivatedCost {
        return Ok(Some(ProgramKind::ActivatedCost));
    }
    let adds_mana = |program: &Program| adds_mana_ops(&program.operations);
    let modes = body.modes.iter().flat_map(|modes| &modes.modes);
    // A choice adds its mana within a branch of the program.
    if body.mana_kinds.is_empty()
        && !adds_mana(&body.program)
        && !modes.clone().any(|mode| adds_mana(&mode.program))
    {
        return Ok(None);
    }
    // An ability that announces a target is not a mana ability (rule
    // 605.1a). It uses the stack, and its body is ordinary.
    if body.modes.is_none() && !body.targets.is_empty() {
        return Ok(None);
    }
    if let Some(modes) = &body.modes
        && !modes.modes.is_empty()
        && modes.modes.iter().all(|m| {
            m.program.kind == ProgramKind::ActivatedCost
                && m.targets.is_empty()
                && adds_mana(&m.program)
        })
    {
        return Ok(Some(ProgramKind::ActivatedCost));
    }
    let chooses = !body.mana_kinds.is_empty();
    // The number of times that a part is paid is the announced X.
    let counts = activation
        .additional_costs
        .iter()
        .any(super::super::counted_cost::counts_announced);
    let parameters = &body.program.parameters;
    // The scheduler receives the ability definition after the mana choice.
    // Its linked program executes later, under the delayed trigger's controller.
    // An ability that waits for the spell this mana pays for is no part of
    // the program.
    let schedules = !triggers_on_activation(body)
        && body.scheduled.as_ref().is_some_and(|part| {
            part.role
                != crate::oracle_node::group::PartRole::CreatedWatch(
                    vizier_content_magic::MANA_SPENT_LINK_ROLE,
                )
        });
    let skips_untap = chooses
        && body
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                ActionKind::RestrictObjectUntap,
            ));
    // Without a cost that names an object, an object of the body is the
    // source, which the payment binds (rule 605.3b). The payment reads the
    // program before it pays, so a source that the cost moves is still there.
    let reads_source = activation.additional_costs.is_empty()
        && matches!(
            activation.source_disposition,
            crate::ActivationSourceDisposition::None
                | crate::ActivationSourceDisposition::Sacrifice
                | crate::ActivationSourceDisposition::Exile
        );
    // The payment applies production and then, in order, damage, untap
    // restrictions, source counters, life changes and schedules. It takes
    // the mana from the leading effects, so no mana may follow another one.
    // A test can read the source before the program names its controller.
    let controller = parameters
        .iter()
        .find(|parameter| parameter.value_type == ValueType::Player);
    let ordered = mana_then_effects(&body.program.operations, controller, &mut false);
    let changes_life = body
        .program
        .required_capabilities
        .contains(&vizier_rules::Capability::LifeChangeProposal);
    if changes_life && (chooses || adds_mana(&body.program)) && !ordered {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("life change in a mana ability"),
        ));
    }
    let fixed = body.modes.is_none()
        && parameters.iter().all(|parameter| {
            (reads_source && parameter.value_type == ValueType::Object)
                || parameter.value_type == ValueType::Player
                || ((chooses || counts) && parameter.value_type == ValueType::Int)
                || (skips_untap && parameter.value_type == ValueType::Target)
                || (schedules && parameter.value_type == ValueType::Ability)
        })
        && (!schedules
            || parameters
                .last()
                .is_some_and(|p| p.value_type == ValueType::Ability));
    let supported = conditional_mana_ops(&body.program.operations)
        || ordered
        || body.program.operations.iter().all(|operation| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } = operation
            {
                return matches!(inputs.as_slice(), [player, _]
                if controller == Some(player));
            }
            if skips_untap
                && matches!(
                    operation,
                    Operation::ConstDuration {
                        value: vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION,
                        ..
                    } | Operation::ApplyAction {
                        kind: ActionKind::RestrictObjectUntap,
                        ..
                    }
                )
            {
                return true;
            }
            if schedules
                && matches!(
                    operation,
                    Operation::ConstScheduleBoundary { .. }
                        | Operation::ConstDuration { .. }
                        | Operation::AsTarget { .. }
                        | Operation::ApplyAction {
                            kind: ActionKind::ScheduleProgram
                                | ActionKind::CreateDelayedTriggeredAbility,
                            ..
                        }
                )
            {
                return true;
            }
            matches!(
                operation,
                Operation::ConstInt { .. }
                    | Operation::Return
                    | Operation::ApplyAction {
                        kind: ActionKind::AddResource,
                        ..
                    }
            ) || (chooses
                // The choice compares the chosen kind with each alternative.
                && matches!(
                    operation,
                    Operation::CompareInt { .. }
                        | Operation::If { .. }
                        | Operation::ApplyAction {
                            kind: ActionKind::AddValidatedResource,
                            ..
                        }
                ))
        });
    if fixed && supported {
        let damage = body
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::DamageProposal);
        // Only a resolution program creates a delayed trigger.
        let watches =
            body.program
                .required_capabilities
                .contains(&vizier_rules::Capability::CoreAction(
                    ActionKind::CreateDelayedTriggeredAbility,
                ));
        Ok(Some(if damage || skips_untap || changes_life || watches {
            ProgramKind::Resolution
        } else {
            ProgramKind::ActivatedCost
        }))
    } else {
        Err(lowering.refuse(TYPE, ability, NodeCapability::Engine("mana ability body")))
    }
}

/// Whether the program only reads, adds mana and then changes life totals or
/// deals damage to its controller. A loop visits players or objects and asks
/// nothing.
fn mana_then_effects(
    operations: &[Operation],
    controller: Option<&vizier_rules::Register>,
    changed: &mut bool,
) -> bool {
    operations.iter().all(|operation| {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return mana_then_effects(then_operations, controller, changed)
                && mana_then_effects(else_operations, controller, changed);
        }
        if let Operation::ForEach { operations, .. } = operation {
            // A second pass would add mana after the change of the first.
            let before = *changed;
            return mana_then_effects(operations, controller, changed)
                && (before || !*changed || !adds_mana_ops(operations));
        }
        if let Operation::ProposeEvent { kind, inputs } = operation {
            *changed = true;
            return *kind == ProposalKind::LifeChange
                || *kind == ProposalKind::Damage
                    && matches!(inputs.as_slice(), [player, _] if Some(player) == controller);
        }
        if adds_mana_ops(std::slice::from_ref(operation)) {
            return !*changed;
        }
        matches!(
            operation,
            Operation::ConstInt { .. }
                | Operation::ConstBool { .. }
                | Operation::ConstSubtype { .. }
                | Operation::ResolveRegion { .. }
                | Operation::CompareInt { .. }
                | Operation::Query { .. }
                | Operation::Select { .. }
                | Operation::SelectMatching { .. }
                | Operation::CountMoves { .. }
                | Operation::AggregateObjects { .. }
                | Operation::CheckedAdd { .. }
                | Operation::CheckedSubtract { .. }
                | Operation::CheckedSubtractFloorZero { .. }
                | Operation::CheckedMultiply { .. }
                | Operation::CheckedDivide { .. }
                | Operation::Return
        )
    })
}

/// A mana ability that triggers resolves as the mana is paid (rule 605.4a),
/// so it cannot wait for a color.
pub(super) fn check_mana_trigger(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &super::trigger::NodeTrigger,
    body: &NodeBody,
) -> Lowered<()> {
    if trigger.spec.activation_kind_filter == crate::TriggerActivationKindFilter::ManaOfChosenColor
        && (!trigger.alternatives.is_empty()
            || !trigger.spec.additional_events.is_empty()
            || trigger.captures.is_some()
            || trigger.spec.observation_condition.is_some()
            || trigger.spec.intervening_condition.is_some()
            || body.event_player.is_none()
            || body.optional_resolution
            || body.modes.is_some()
            || !body.targets.is_empty()
            || vizier_content_magic::chosen_mana_recipient(&body.program) != body.event_player)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("unbound chosen-color mana reward"),
        ));
    }
    // Only the tap itself knows the kind of its mana, so the ability must be
    // one that resolves with it (rule 605.4a) and asks nothing.
    if matches!(
        trigger.spec.activation_kind_filter,
        crate::TriggerActivationKindFilter::ManaOfKind(_)
    ) && (!trigger.alternatives.is_empty()
        || trigger.captures.is_some()
        || body.event_player.is_none()
        || body.optional_resolution
        || body.modes.is_some()
        || !body.targets.is_empty()
        || body.program.parameters.len() != 1
        || !body
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::AddResource,
            )))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("mana kind at an observer that does not add mana"),
        ));
    }
    if trigger.spec.activation_kind_filter == crate::TriggerActivationKindFilter::Mana
        && body
            .program
            .required_capabilities
            .contains(&vizier_rules::Capability::PlayerDecision)
        && body.targets.is_empty()
        && crate::catalog_builder::adds_mana_immediately(&body.program)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("decision in a triggered mana ability"),
        ));
    }
    // A read of intensity waits for the instructions before it to commit,
    // which a mana ability cannot.
    if trigger.spec.activation_kind_filter == crate::TriggerActivationKindFilter::Mana
        && vizier_content_magic::any_operation(&body.program.operations, &|operation| {
            matches!(
                operation,
                vizier_rules::Operation::Query {
                    kind: vizier_rules::QueryKind::IntensityAdded,
                    ..
                }
            )
        })
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("intensity in a triggered mana ability"),
        ));
    }
    // An immediate mana ability receives the player who tapped. Where only an
    // opponent's taps are observed it receives its own controller, unless the
    // program names the player of the event by role (rule 106.12a).
    if trigger.spec.activation_kind_filter == crate::TriggerActivationKindFilter::Mana
        && trigger.spec.controller_scope
            == crate::TriggerControllerScope::OpponentOfSourceController
        && body.event_player.is_some()
        && vizier_content_magic::event_parameter(
            &body.program,
            vizier_content_magic::EventRole::Player,
        )
        .is_none()
        && body.targets.is_empty()
        && crate::catalog_builder::adds_mana_immediately(&body.program)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("mana for the opponent who tapped"),
        ));
    }
    Ok(())
}

pub(super) fn bind_mana_activation(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &mut super::NodeTrigger,
    conditional: bool,
) -> Lowered<()> {
    if conditional
        || !trigger.alternatives.is_empty()
        || trigger.captures.is_some()
        || trigger.spec.event != crate::TriggerEventKind::AbilityActivated
        || trigger.spec.activation_kind_filter != crate::TriggerActivationKindFilter::Mana
        || trigger.spec.activation_cost_filter != crate::TriggerActivationCostFilter::TapsSource
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Binding("observed mana choice event"),
        ));
    }
    trigger.captures = Some(vec![crate::TriggerCapture::ActivatedObject]);
    Ok(())
}

pub(super) fn snow_bonus_body(
    lowering: &mut Lowering,
    program: &ir::Program,
    scope: &super::Scope,
    bonus: super::super::bindings::ObservedSnowBonus,
    incompatible: bool,
) -> Lowered<NodeBody> {
    if incompatible {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("observed mana choice frame"),
        ));
    }
    Ok(NodeBody {
        optional_resolution: true,
        mana_restriction: scope.mana_restriction,
        ..NodeBody::from_program(
            vizier_content_magic::SnowManaBonus {
                resource: bonus.color as i64,
                normal: bonus.normal,
                extra: bonus.extra,
            }
            .program(),
        )
    })
}

#[test]
fn spending_rules_cannot_leak_into_other_mana_modes() {
    use crate::ManaSpendRestrictionSpec as Restriction;
    use crate::oracle_node::emit::Emitter;
    use vizier_rules::Capability;

    let mode = |kind, rule| {
        let mut emitter = Emitter::default();
        emitter.require(Capability::CoreAction(kind));
        NodeBody {
            mana_restriction: rule,
            ..NodeBody::from_program(emitter.finish(ProgramKind::Resolution))
        }
    };
    let rule = Some(Restriction::cast_any());
    let restricted = mode(ActionKind::ProduceColoredMana, rule);
    let plain = NodeBody::from_program(Emitter::default().finish(ProgramKind::Resolution));
    assert_eq!(shared_restriction(&[plain, restricted.clone()]), Ok(rule));
    let fixed = mode(ActionKind::AddResource, rule);
    assert_eq!(shared_restriction(&[restricted.clone(), fixed]), Ok(rule));
    for incompatible in [None, Some(Restriction::cumulative_upkeep())] {
        let other = mode(ActionKind::AddResource, incompatible);
        assert!(shared_restriction(&[restricted.clone(), other]).is_err());
    }
}
