//! Owner of `ir::ManaProduction`: mana a player adds to their pool.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation, RESOURCE_VALIDATION_NONE,
    Register, ValueType,
};

#[path = "mana_choice.rs"]
pub(super) mod mana_choice;
#[path = "mana_resolution.rs"]
mod resolution;
#[path = "mana_restriction.rs"]
mod restriction;
#[path = "mana_spent.rs"]
mod spent;
#[path = "mana_trigger.rs"]
mod trigger_mana;
pub(super) use resolution::moves_library_card;
pub(crate) use restriction::spend_restriction;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{values, vocabulary};
use crate::{ManaColor, ManaKind, ManaSpendRestrictionSpec};

/// The independently checked operands of an optional mana reward.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ObservedManaReward {
    pub color: ManaColor,
    pub amounts: Vec<u32>,
    pub restriction: ManaSpendRestrictionSpec,
}

/// The mana operation names the activated permanent's controller. The
/// activation frame supplies that player at the time the land was tapped.
pub(super) fn observed_reward(operation: &ir::Operation) -> Option<ObservedManaReward> {
    let ir::Operation::AddMana {
        players,
        mana,
        restriction: Some(restriction),
    } = operation
    else {
        return None;
    };
    if !matches!(players, ir::PlayerSet::One(player) if super::players::event_subject_controller(player))
    {
        return None;
    }
    let restriction = spend_restriction(restriction)?;
    let parts: Vec<&ir::ManaProduction> = if let ir::ManaProduction::ChooseOne(parts) = mana {
        parts.iter().collect()
    } else {
        vec![mana]
    };
    let mut color = None;
    let mut amounts = Vec::new();
    for part in parts {
        let ir::ManaProduction::Amount {
            color: operand,
            amount: ir::Expr::Constant(amount),
        } = part
        else {
            return None;
        };
        let operand = vocabulary::fixed_color(operand)?;
        if color.is_some_and(|prior| prior != operand) {
            return None;
        }
        color = Some(operand);
        amounts.push(u32::try_from(*amount).ok().filter(|amount| *amount > 0)?);
    }
    Some(ObservedManaReward {
        color: color?,
        amounts,
        restriction,
    })
}

/// Read one unrestricted production for the controller. The mana event
/// includes the fixed unit if the same activation also produces a base.
fn controller_production(instruction: &ir::Instruction) -> Option<&ir::ManaProduction> {
    let ir::Instruction::Effect {
        operation:
            ir::Operation::AddMana {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                mana,
                restriction: None,
            },
        ..
    } = instruction
    else {
        return None;
    };
    Some(mana)
}

/// Combine independently checked operands under the immediate mana payment
/// contract. A positive fixed output keeps a zero-output query from changing
/// counters; no intervening instruction or dependent result is admitted.
pub(super) fn source_counter_followup(program: &ir::Program) -> Option<super::NodeBody> {
    let [first, ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    let production = controller_production(first)?;
    let (counter, amount, controller) = if let Some((kind, amount)) = mana_source_counter(operation)
    {
        (kind, amount, false)
    } else {
        let ir::Operation::PutCounters { placements } = operation else {
            return None;
        };
        let [placement] = placements.as_slice() else {
            return None;
        };
        if placement.selection.is_some()
            || !matches!(
                placement.recipients,
                ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
        {
            return None;
        }
        let ir::Expr::Constant(amount @ 1..) = placement.amount else {
            return None;
        };
        (vocabulary::resolved_counter(&placement.kind)?, amount, true)
    };
    // A single choice is made for the entire repetition, never per unit.
    let (production, copies) = if controller
        && let ir::ManaProduction::Repeat {
            production: inner,
            amount: ir::Expr::Constant(count),
            choice: ir::ManaChoiceTiming::Once,
        } = production
    {
        (inner.as_ref(), bounded(*count)?)
    } else {
        (production, 1)
    };
    let alternatives: Vec<&ir::ManaProduction> =
        if let ir::ManaProduction::ChooseOne(parts) = production {
            if !(2..=ManaColor::ALL.len() + 1).contains(&parts.len()) {
                return None;
            }
            parts.iter().collect()
        } else {
            vec![production]
        };
    let outputs = alternatives
        .into_iter()
        .map(immediate_units)
        .gather::<Option<Vec<_>>>()?;
    let (colors, count) = crate::ability_spec::uniform_mana_outputs(&outputs)?;
    let count = bounded(i64::from(count).checked_mul(i64::from(copies))?)?;
    let mut distinct = colors.clone();
    distinct.sort();
    distinct.dedup();
    if count == 0 || distinct.len() != colors.len() {
        return None;
    }
    let mut lowered = if let [color] = colors.as_slice() {
        crate::compiler_effects::resource_action_program(
            Some(*color as i64),
            i64::from(count),
            vizier_rules::ProgramKind::ActivatedCost,
        )
    } else {
        crate::compiler_mana::validated_resource_action_program(
            None,
            i64::from(count),
            vizier_rules::ProgramKind::ActivatedCost,
            None,
        )
    };
    crate::compiler_mana::append_counter(&mut lowered, counter, amount, controller)?;
    Some(super::NodeBody {
        mana_kinds: if colors.len() > 1 { colors } else { Vec::new() },
        ..super::NodeBody::from_program(lowered)
    })
}

fn immediate_units(production: &ir::ManaProduction) -> Option<Vec<ManaColor>> {
    fn part(production: &ir::ManaProduction, units: &mut Vec<ManaColor>) -> Option<()> {
        let ir::ManaProduction::Amount {
            color,
            amount: ir::Expr::Constant(amount),
        } = production
        else {
            return None;
        };
        let color = vocabulary::fixed_color(color)?;
        let count = usize::from(bounded(*amount)?);
        if units.len().checked_add(count)? > usize::from(MAXIMUM_BOUNDED_ITEMS) {
            return None;
        }
        units.extend(std::iter::repeat_n(color, count));
        Some(())
    }
    let mut units = Vec::new();
    if let ir::ManaProduction::All(parts) = production {
        for item in parts {
            part(item, &mut units)?;
        }
    } else {
        part(production, &mut units)?;
    }
    (!units.is_empty()).then_some(units)
}

/// A choice for each unit may be paid for by a sacrifice. The modes
/// produce only fixed mana and never read the sacrificed object.
pub(super) fn production_modes(program: &ir::Program) -> Option<super::NodeBody> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::AddMana {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    mana,
                    restriction,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let mut body = mana_choice::modes(mana, vizier_rules::ProgramKind::ActivatedCost)?;
    // Each mode changes only the colors. Every unit carries the activation's
    // spending restriction, including mana granted by an Aura (rule 106.6).
    if let Some(restriction) = restriction {
        // This path cannot prove the source's entry choice.
        let restriction = spend_restriction(restriction)
            .filter(|restriction| !restriction::reads_chosen_type(restriction))?;
        body.mana_restriction = Some(restriction);
    }
    Some(body)
}

/// A whole turn of mana events is represented by one contribution. It
/// observes all players' matching taps (rule 106.12).
pub(super) fn land_bonus(program: &ir::Program) -> Option<super::NodeBody> {
    let [ir::Instruction::Effect { operation, .. }] = program.instructions.as_slice() else {
        return None;
    };
    let (land, mana) = tap_bonus(operation)?;
    land_change(Some(land), None, mana)
}

pub(super) fn tap_bonus(
    operation: &ir::Operation,
) -> Option<(crate::BasicLandType, &ir::ManaProduction)> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    let ir::Operation::CreateTrigger {
        event,
        intervening_if: None,
        announcement,
        body,
        duration: ir::Duration::EndOfTurn,
        once: false,
    } = operation
    else {
        return None;
    };
    if announcement.modes.is_some() || !announcement.targets.is_empty() {
        return None;
    }
    let ir::EventSpec::Player {
        event: ir::PlayerEvent::TapsForMana,
        players: PlayerSet::All,
        objects: Some(ObjectFilter::Subtype(subtype)),
    } = event.as_ref()
    else {
        return None;
    };
    let land = crate::compiler_clause_parts::basic_land_subtype(
        super::vocabulary::basic_land_type_name(subtype)?,
    )?;
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::AddMana {
                    players: PlayerSet::One(PlayerRef::EventSubject),
                    mana,
                    restriction: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    Some((land, mana))
}

/// Fixed mana per unit of a live count, in a targetless activation.
/// A counter query reads the source target. A characteristic query needs
/// the source object so it can determine its controller at evaluation.
fn measured_activation(mana: &ir::ManaProduction) -> Option<vizier_rules::Program> {
    use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet::One};
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ManaProduction::Repeat {
        amount,
        choice: ir::ManaChoiceTiming::Once,
        production,
    } = mana
    else {
        return None;
    };
    let color = vocabulary::fixed_color(one_unit(production)?)?;
    if let ir::Expr::CountCounters {
        kind: Some(counter),
        recipients,
        information: ir::Information::CurrentOrLastKnown,
    } = amount
        && matches!(
            recipients.as_ref(),
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
    {
        return Some(crate::compiler_mana::source_counter_mana(
            vocabulary::resolved_counter(counter)?,
            color,
        ));
    }
    let ir::Expr::CountObjects(objects) = amount else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    if !matches!(
        filters.as_slice(),
        [
            Filter::CardType(CardType::Artifact),
            Filter::ControlledBy(One(AbilityController))
        ] | [
            Filter::ControlledBy(One(AbilityController)),
            Filter::CardType(CardType::Artifact)
        ]
    ) {
        return None;
    }
    Some(crate::compiler_count_scaled::characteristic_mana(
        crate::CharacteristicCount::SourceControllerArtifacts,
        color,
    ))
}

/// Restrict candidates before taking the union. A two-color permanent
/// contributes neither color to a monocolored set (rule 105.2a).
fn controlled_colors(
    objects: &ir::ObjectSet,
    resolution: super::bindings::Resolution,
) -> Option<vizier_rules::Program> {
    use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet::One};
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    if matches!(filter, Filter::ControlledBy(One(AbilityController))) {
        return Some(vizier_content_magic::vivid::mana());
    }
    if resolution != super::bindings::Resolution::Activated {
        return None;
    }
    let Filter::AllOf(filters) = filter else {
        return None;
    };
    let ([Filter::ControlledBy(One(AbilityController)), quality]
    | [quality, Filter::ControlledBy(One(AbilityController))]) = filters.as_slice()
    else {
        return None;
    };
    matches!(
        quality,
        Filter::Property {
            property: ir::Property::ColorCount,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(1),
            },
        }
    )
    .then(vizier_content_magic::vivid::monocolored_mana)
}

/// Creation does not add mana. The controller of the resolving instruction
/// chooses a fresh color each time they tap a land (rules 605.1a and 614.1a).
pub(super) fn controller_land_tap_choice(program: &ir::Program) -> Option<super::NodeBody> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateReplacement {
                    event:
                        ir::ReplacementEvent::ProduceMana {
                            by: Some(ir::PlayerRef::AbilityController),
                            sources:
                                ir::ObjectFilter::CardType(
                                    oracle_ir_grammar::model::mtg_types::CardType::Land,
                                ),
                        },
                    duration: ir::Duration::EndOfTurn,
                    limit: ir::ReplacementLimit::UntilExpired,
                    body,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ModifyEvent {
                    change: ir::EventChange::AddMana(production),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let production: &ir::ManaProduction = production;
    let ir::ManaProduction::ChooseOne(options) = production else {
        return None;
    };
    // colors rejects duplicate, colorless, variable and non-unit options.
    if mana_choice::colors(options)?.len() != 5 {
        return None;
    }
    let (resolution, contribution) = crate::compiler_mana_replacement::choose_land_tap_color();
    Some(super::NodeBody {
        continuous: vec![contribution],
        ..super::NodeBody::from_program(resolution)
    })
}

/// Read the controller from the production or the replacement event,
/// independently of which player controls the activation's source.
pub(super) fn controlled_production(
    program: &ir::Program,
    resolution: super::bindings::Resolution,
) -> Option<super::NodeBody> {
    use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet::One};
    let [instruction] = program.instructions.as_slice() else {
        return None;
    };
    if let Some(program) = controller_production(instruction).and_then(measured_activation) {
        return Some(super::NodeBody::from_program(program));
    }
    if let Some(ir::ManaProduction::ColorsAmong {
        objects,
        each: true,
    }) = controller_production(instruction)
        && let Some(program) = controlled_colors(objects, resolution)
    {
        return Some(super::NodeBody::from_program(program));
    }
    let ir::Instruction::Effect {
        operation:
            ir::Operation::CreateReplacement {
                event:
                    ir::ReplacementEvent::ProduceMana {
                        sources: Filter::AllOf(filters),
                        by,
                    },
                duration: ir::Duration::EndOfTurn,
                limit: ir::ReplacementLimit::UntilExpired,
                body,
            },
        ..
    } = instruction
    else {
        return None;
    };
    let land = |filter: &Filter| {
        matches!(
            filter,
            Filter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)
        )
    };
    let own = |filter: &Filter| matches!(filter, Filter::ControlledBy(One(AbilityController)));
    let nonbasic = |filter: &Filter| {
        matches!(filter, Filter::Not(inner) if matches!(
            inner.as_ref(),
            Filter::Supertype(oracle_ir_grammar::model::mtg_types::SuperType::Basic)
        ))
    };
    if filters.len() != 2 || !filters.iter().any(land) {
        return None;
    }
    // The lands that the controller taps, or the nonbasic lands of everyone.
    let marker = match by {
        Some(AbilityController) if filters.iter().any(own) => None,
        None if filters.iter().any(nonbasic) => {
            Some(vizier_content_magic::NONBASIC_LAND_MANA_MARKER_CAPTURE)
        }
        Some(_) | None => return None,
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ModifyEvent {
                    change:
                        ir::EventChange::ReplaceMana {
                            units: ir::ManaUnitFilter::All,
                            replacement: ir::ManaUnitReplacement::Production(mana),
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    land_change(None, marker, mana)
}

fn land_change(
    land: Option<crate::BasicLandType>,
    marker: Option<u16>,
    mana: &ir::ManaProduction,
) -> Option<super::NodeBody> {
    use crate::compiler_mana_replacement::{
        ACTIVATED_MANA_REPLACE_MARKER_CAPTURE, TEMPORARY_BASIC_LAND_MANA_ADD_MARKER_CAPTURE,
        temporary_program,
    };
    use vizier_rules::ContributionKind;
    let output = super::vocabulary::fixed_color(one_unit(mana)?)?;
    let (kind, tag, amount) = if land.is_some() {
        (
            ContributionKind::AddManaOnTap,
            TEMPORARY_BASIC_LAND_MANA_ADD_MARKER_CAPTURE,
            Some(1),
        )
    } else {
        (
            ContributionKind::ReplaceManaProduction,
            marker.unwrap_or(ACTIVATED_MANA_REPLACE_MARKER_CAPTURE),
            None,
        )
    };
    let contribution = crate::compiler_continuous_effect::parity::mana_production_contribution(
        kind, tag, land, output, amount,
    );
    Some(super::NodeBody {
        continuous: vec![contribution],
        ..super::NodeBody::from_program(temporary_program(tag))
    })
}

pub(super) fn one_unit(production: &ir::ManaProduction) -> Option<&ir::ManaColor> {
    let ir::ManaProduction::Amount {
        color,
        amount: ir::Expr::Constant(1),
    } = production
    else {
        return None;
    };
    Some(color)
}

/// Rule 106.12. A tap produces one event for the total of consecutive
/// units of a single kind. Distinct colors or timings need separate bindings.
pub(crate) fn counter_units(
    body: &ir::Program,
    paid_component: u32,
) -> Option<(&ir::ManaColor, bool)> {
    use ir::ManaProduction::{All, Repeat};
    let (last, earlier) = body.instructions.split_last()?;
    let (base, repeated) = match (earlier, controller_production(last)?) {
        ([], All(parts)) => {
            let [base, repeated] = parts.as_slice() else {
                return None;
            };
            (Some(one_unit(base)?), repeated)
        }
        ([], repeated) => (None, repeated),
        ([first], repeated) => (Some(one_unit(controller_production(first)?)?), repeated),
        _ => return None,
    };
    let Repeat {
        amount,
        production,
        choice: ir::ManaChoiceTiming::Once,
    } = repeated
    else {
        return None;
    };
    // The removed number, and "that much plus one".
    let (removed, one_more) = if let ir::Expr::Add(left, right) = amount
        && matches!(right.as_ref(), ir::Expr::Constant(1))
    {
        (left.as_ref(), true)
    } else {
        (amount, false)
    };
    // The only X of a cost that removes X counters is the number removed.
    let paid = matches!(removed, ir::Expr::AnnouncedX)
        || matches!(removed, ir::Expr::PaidCountersRemoved {
            payment: ir::PaymentRef::Activation,
            component,
        } if component.as_slice() == [paid_component]);
    let color = one_unit(production)?;
    (paid && !(one_more && base.is_some()) && base.is_none_or(|base| base == color))
        .then_some((color, base.is_some() || one_more))
}

/// The engine chooses the payment before this immediate resolution runs.
/// The integer input is the number actually removed, including zero.
pub(super) fn counter_mana(
    lowering: &mut Lowering,
    counter: &oracle_ir::counter::CounterKind,
    color: &ir::ManaColor,
    base: bool,
) -> Lowered<super::NodeBody> {
    let counter = vocabulary::counter_kind(lowering, counter)?;
    let kind = vocabulary::mana_kind(lowering, color)?;
    let mut scope = Scope::default();
    let player = scope.controller();
    let variable = scope.emitter.parameter(ValueType::Int);
    let resource = scope
        .emitter
        .constant(crate::compiler_mana::mana_kind_tag(kind));
    let count = if base {
        let one = scope.emitter.constant(1);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedAdd {
            out,
            left: one,
            right: variable,
        });
        out
    } else {
        variable
    };
    add(&mut scope, player, resource, count);
    Ok(super::NodeBody {
        payment: Some(Box::new(crate::compiler_storage_counters::counter_payment(
            counter,
        ))),
        ..super::NodeBody::from_program(scope.emitter.finish(vizier_rules::ProgramKind::Resolution))
    })
}

/// The tap ability granted by one basic land type (rule 305.6). Its
/// controller adds one mana without a choice or an additional cost.
pub(crate) fn intrinsic(color: ManaColor) -> super::NodeAbility {
    let mut scope = Scope::default();
    let player = scope.controller();
    let kind = crate::catalog_builder::mana_color_kind(color);
    let kind = scope
        .emitter
        .constant(crate::compiler_mana::mana_kind_tag(kind));
    let count = scope.emitter.constant(1);
    add(&mut scope, player, kind, count);
    super::NodeAbility::Activated(super::NodeActivated {
        activation: super::NodeActivation {
            taps_source: true,
            ..super::activation::empty()
        },
        body: super::NodeBody::from_program(
            scope
                .emitter
                .finish(vizier_rules::ProgramKind::ActivatedCost),
        ),
        mana_ability: true,
        keyword: None,
        equip: false,
    })
}

fn add(scope: &mut Scope, player: Register, kind: Register, count: Register) {
    super::operation::apply(scope, ActionKind::AddResource, vec![player, kind, count], 1);
}

pub(super) fn lower_addition(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::AddMana {
        players,
        mana,
        restriction,
    } = operation
    else {
        unreachable!("dispatched mana addition")
    };
    let restriction = restriction.as_ref();
    // The deployed targeted production procedure reads activation component 0.
    // Its conversion consumer and frame validate the remaining slots.
    if scope.resolution == super::bindings::Resolution::Activated
        && scope.extent == super::bindings::Extent::Step
        && !scope.final_step
        && scope.emitter.body_is_empty()
        && scope.counter_mana_conversion.is_none()
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            })
        )
        && let ir::ManaProduction::Repeat {
            amount:
                ir::Expr::PaidCountersRemoved {
                    payment: ir::PaymentRef::Activation,
                    component,
                },
            production,
            choice: ir::ManaChoiceTiming::Once,
        } = mana
        && component.as_slice() == [0]
        && let Some(color) = one_unit(production).and_then(vocabulary::fixed_color)
        && let Some(restriction) = restriction.and_then(spend_restriction)
        && crate::PermanentType::ALL.into_iter().any(|kind| {
            restriction
                == ManaSpendRestrictionSpec::cast_card_type_or_non_spell_costs(
                    crate::RegionCardType::Permanent(kind),
                )
        })
    {
        scope.counter_mana_conversion = Some((color, restriction, false));
        return Ok(());
    }
    if matches!(mana, ir::ManaProduction::LastNoted { amount: true }) {
        let linked = matches!(
            restriction,
            Some(ir::ManaUse::CastSpell(ir::ObjectFilter::SameObject(
                ir::ObjectRef::Earlier {
                    what: ir::EarlierObjects::LastExiled,
                    by: None
                }
            )))
        ) && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        );
        if !linked
            || scope.resolution != super::bindings::Resolution::Activated
            || scope.extent != super::bindings::Extent::Whole
            || !scope.whole_step
            || !scope.final_step
            || !scope.emitter.body_is_empty()
            || scope.bindings.announces()
        {
            return Err(lowering.refuse(
                "ManaProduction",
                mana,
                NodeCapability::Engine("linked exile mana beside another effect"),
            ));
        }
        scope.controller();
        let Some(source) = scope.source_object() else {
            return Err(lowering.refuse(
                "ManaProduction",
                mana,
                NodeCapability::Engine("linked exile mana of a departed source"),
            ));
        };
        let target = scope.emitter.register(ValueType::Target);
        scope.emitter.push(Operation::AsTarget {
            out: target,
            input: source,
        });
        super::continuous::apply_rule(
            scope,
            vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
            target,
            vizier_rules::DurationKind::Permanent,
        );
        scope.restores_linked_exile_mana = true;
        return Ok(());
    }
    if let Some(payment) = scope.tap_mana_payment {
        let valid_production = if let ir::ManaProduction::Repeat {
            amount:
                ir::Expr::ObjectProperty {
                    information: ir::Information::CurrentOrLastKnown,
                    object: ir::ObjectRef::Target { slot, index },
                    property: ir::Property::ManaValue,
                },
            choice: ir::ManaChoiceTiming::Once,
            production,
        } = mana
        {
            if scope
                .bindings
                .target(slot.0, *index)
                .is_some_and(|target| target.register == payment.target)
            {
                if let ir::ManaProduction::Amount {
                    color,
                    amount: ir::Expr::Constant(1),
                } = production.as_ref()
                {
                    vocabulary::fixed_color(color)
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        if payment.in_branch
            && restriction.is_none()
            && super::players::is_controller(players)
            && let Some(color) = valid_production
        {
            let controller = scope.controller();
            let kind = scope.emitter.constant(color as i64);
            super::operation::apply(
                scope,
                ActionKind::TapTargetForManaValue,
                vec![payment.target, controller, kind],
                1,
            );
            scope.tap_mana_payment = None;
            return Ok(());
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("this mana from a tapped payment"),
        ));
    }
    if matches!(
        scope.event_player,
        super::bindings::EventPlayer::ManaActivator { .. }
    ) && restriction.is_none()
    {
        return trigger_mana::bonus(lowering, scope, players, mana);
    }
    let (restriction, kept) = resolution::kept(lowering, restriction);
    if let Some(restriction) = restriction {
        let waits = matches!(restriction, ir::ManaUse::WhenSpent { .. });
        let spent = match spend_restriction(restriction) {
            Some(spent) => spent,
            None if waits && scope.resolution == super::bindings::Resolution::Activated => {
                spent::lower(lowering, scope, operation, restriction)?
            }
            None => {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine(restriction::restriction_gap(restriction)),
                ));
            }
        };
        let gap = if !matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) {
            Some("restricted mana for another player")
        } else if !restriction::carries(scope, mana) {
            Some("restricted mana outside the ability's own program")
        } else {
            None
        };
        if let Some(gap) = gap {
            return Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)));
        }
        let restriction = spent;
        restriction::check_chosen_type(lowering, operation, &restriction)?;
        scope.mana_restriction = Some(restriction);
    }
    if let Some(lifetime) = kept {
        return resolution::turn_lived(lowering, scope, operation, players, mana, lifetime);
    }
    let player = lowering.field("players", |lowering| {
        super::players::lower_single_player(lowering, scope, players)
    })?;
    lowering.field("mana", |lowering| {
        lower_production(lowering, scope, player, mana)
    })
}

/// A single resolution choice followed by one production can resume at the
/// scalar decision cursor. Earlier instructions must be pure reads.
pub(super) fn resolution_color_choice(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{DecisionKind, SelectorKind};
    let [
        prefix @ ..,
        Operation::Select {
            out: options,
            selector: SelectorKind::ColorOptions,
            inputs,
            maximum: 5,
        },
        Operation::Choose {
            out: color,
            player,
            options: selected,
            kind: DecisionKind::Color,
            continuation_slot: 0,
            maximum: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::ProduceColoredMana,
            inputs: mana,
            continuation_slot: None,
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    inputs.is_empty()
        && options == selected
        && ((matches!(mana.as_slice(), [recipient, chosen, _] if recipient == player && chosen == color)
            && *item_bound == 1)
            || matches!(mana.as_slice(), [recipient, chosen, _, lifetime] if recipient == player && chosen == color
                && prefix.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if out == lifetime && *value == i64::from(vizier_rules::ResourceLifetime::Turn.tag())))
                && prefix.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if *out == mana[2] && *value == i64::from(*item_bound) && *value > 0))))
        && prefix.iter().all(|op| {
            matches!(
                op,
                Operation::ConstInt { .. }
                    | Operation::Query { .. }
                    | Operation::CheckedAdd { .. }
                    | Operation::CheckedSubtract { .. }
                    | Operation::CheckedSubtractFloorZero { .. }
                    | Operation::CheckedMultiply { .. }
                    | Operation::CheckedDivide { .. }
            )
        })
}

/// Rule 106.7. The choice is validated against producible types in
/// the requested domain at activation. A color choice excludes colorless.
pub(crate) fn land_scope(
    objects: &ir::ObjectSet,
    colors_only: bool,
) -> Option<vizier_rules::LandManaScope> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::{CardType, SubType, SuperType};
    use vizier_rules::LandManaScope;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    // Gate is a land type, so the words name lands (rule 205.3i).
    let gate = |item: &Filter| matches!(item, Filter::Subtype(SubType::Gate));
    if let [first, second] = filters.as_slice()
        && filters.iter().any(|item| {
            matches!(
                item,
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        && (gate(first) || gate(second))
    {
        return Some(LandManaScope::ControllerGate);
    }
    if !filters
        .iter()
        .any(|item| matches!(item, Filter::CardType(CardType::Land)))
    {
        return None;
    }
    if filters.iter().any(|item| {
        matches!(
            item,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    }) {
        return match filters.len() {
            2 => Some(LandManaScope::Controller),
            3 if filters
                .iter()
                .any(|item| matches!(item, Filter::Supertype(SuperType::Basic))) =>
            {
                Some(LandManaScope::ControllerBasic)
            }
            _ => None,
        };
    }
    (colors_only
        && filters.len() == 2
        && filters.iter().any(|item| {
            matches!(
                item,
                Filter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
            )
        }))
    .then_some(LandManaScope::Opponent)
}

/// Rule 106.5. A color recorded on entry belongs to this source.
/// With a fixed alternative the activation makes a separate choice,
/// which the program validates against the source's actual value.
fn chosen_color(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
    fixed: Option<&ir::ManaColor>,
) -> Lowered<()> {
    if !lowering.single_entry_value().is_some_and(|kind| {
        kind == crate::EntryValueKind::Color || kind.excluded_color_index().is_some()
    }) {
        return Err(lowering.refuse(
            "ManaColor",
            &ir::ManaColor::Chosen,
            NodeCapability::Engine("mana of a chosen color that nothing records"),
        ));
    }
    if scope.resolution != super::bindings::Resolution::Activated
        || scope.extent != super::bindings::Extent::Whole
        || scope.mana_productions != 1
        || scope.mana_choice.is_some()
        || scope.mana_restriction.is_some()
        || player != scope.controller()
    {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("recorded color mana beside another effect"),
        ));
    }
    let program = if let Some(fixed) = fixed {
        let kind = vocabulary::mana_kind(lowering, fixed)?;
        scope.mana_choice = Some(
            ManaColor::ALL
                .into_iter()
                .chain([ManaColor::Colorless])
                .gather(),
        );
        scope.emitter.parameter(ValueType::Int);
        vizier_content_magic::chosen_color_mana_choice::program(kind)
    } else {
        crate::compiler_mana::chosen_color::lower()
    };
    if scope.source_object().is_none() || !scope.emitter.emit_sole_program(program) {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("recorded color of a departed source"),
        ));
    }
    Ok(())
}

/// Whether the production adds at least one mana whatever the game state is.
fn always_adds(production: &ir::ManaProduction) -> bool {
    match production {
        ir::ManaProduction::Amount { color: _, amount } => {
            matches!(amount, ir::Expr::Constant(1..))
        }
        ir::ManaProduction::All(parts) => parts.iter().any(always_adds),
        ir::ManaProduction::ChooseOne(parts) => !parts.is_empty() && parts.iter().all(always_adds),
        ir::ManaProduction::Repeat {
            amount,
            production,
            choice: _,
        } => matches!(amount, ir::Expr::Constant(1..)) && always_adds(production),
        ir::ManaProduction::Primitive { .. }
        | ir::ManaProduction::SameTypeAsProduced
        | ir::ManaProduction::CouldProduce { .. }
        | ir::ManaProduction::CommanderIdentity
        | ir::ManaProduction::ColorsAmong { .. }
        | ir::ManaProduction::ManaCostOf(_)
        | ir::ManaProduction::SymbolsOf(_)
        | ir::ManaProduction::DifferentColors(_)
        | ir::ManaProduction::OtherColor
        | ir::ManaProduction::LostThisWay(_)
        | ir::ManaProduction::LastNoted { .. }
        | ir::ManaProduction::DraftNotedColor(_) => false,
    }
}

/// Add the mana of one production to `player`'s pool. An amount of one
/// fixed kind is one `AddResource` action.
fn lower_production(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
) -> Lowered<()> {
    use ir::{Expr::Constant, ManaColor::Chosen, ManaProduction::Amount};
    scope.mana_productions = scope.mana_productions.saturating_add(1);
    if scope.emitter.depth() == 0 && always_adds(production) {
        scope.mana_result = scope.result;
    }
    if let ir::ManaProduction::ChooseOne(alternatives) = production
        && let [
            Amount {
                color: Chosen,
                amount: Constant(1),
            },
            Amount {
                color,
                amount: Constant(1),
            },
        ]
        | [
            Amount {
                color,
                amount: Constant(1),
            },
            Amount {
                color: Chosen,
                amount: Constant(1),
            },
        ] = alternatives.as_slice()
    {
        return chosen_color(lowering, scope, player, production, Some(color));
    }
    if let Some(amount) = mana_choice::chosen_amount(production)
        && (scope.choice.is_some() || !matches!(amount, Constant(1)))
    {
        return mana_choice::chosen_color_mana(lowering, scope, player, production, amount);
    }
    if scope.mana_choice.is_none()
        && resolution::resolves(lowering, scope)
        && let Some(choice) = resolution::choice(production)
    {
        // A computed number of separate choices has no loop to run in. The
        // player states how many are of each color. Of two colors, an amount
        // that is a mana value has its split below.
        if !choice.each
            || choice.colors.len() != 2
            || !matches!(
                choice.amount,
                ir::Expr::ObjectProperty {
                    property: ir::Property::ManaValue,
                    ..
                }
            )
        {
            return resolution::lower_choice(lowering, scope, player, &choice, None);
        }
    }
    if let Some(amount) = resolution::multiplied(production) {
        return resolution::fixed_multiple(lowering, scope, player, &amount);
    }
    match production {
        Amount {
            color: Chosen,
            amount: Constant(1),
        } => chosen_color(lowering, scope, player, production, None),
        ir::ManaProduction::Amount { color, amount } => {
            fixed_amount(lowering, scope, player, color, amount)
        }
        ir::ManaProduction::CouldProduce {
            objects,
            colors_only,
        } => {
            let Some(domain) = land_scope(objects, *colors_only) else {
                return Err(lowering.refuse(
                    "ManaProduction",
                    production,
                    NodeCapability::Engine("mana that these objects could produce"),
                ));
            };
            if scope.resolution != super::bindings::Resolution::Activated
                || scope.extent != super::bindings::Extent::Whole
                || scope.mana_choice.is_some()
                || scope.mana_restriction.is_some()
                || player != scope.controller()
            {
                return Err(lowering.refuse(
                    "ManaProduction",
                    production,
                    NodeCapability::Engine("a second or restricted choice of land mana"),
                ));
            }
            let mut choices = ManaColor::ALL.to_vec();
            if !colors_only {
                choices.push(ManaColor::Colorless);
            }
            scope.mana_choice = Some(choices);
            let choice = scope.emitter.parameter(ValueType::Int);
            let one = scope.emitter.constant(1);
            let validation = scope.emitter.constant(domain as i64);
            super::operation::apply(
                scope,
                ActionKind::AddValidatedResource,
                vec![player, choice, one, validation],
                1,
            );
            Ok(())
        }
        ir::ManaProduction::ChooseOne(alternatives) => {
            choose(lowering, scope, player, production, alternatives, 1)
        }
        // Repeating one fixed unit has no choice to make, regardless of
        // choice timing. Evaluate the count once at this instruction.
        ir::ManaProduction::Repeat {
            amount,
            production: repeated,
            choice: ir::ManaChoiceTiming::Once | ir::ManaChoiceTiming::EachUnit,
        } if one_unit(repeated).is_some() => {
            let color = one_unit(repeated).expect("guard checked the fixed unit");
            fixed_amount(lowering, scope, player, color, amount)
        }
        // A mana ability names one color for a computed amount, or the
        // division of that amount among the colors (rule 605.3b).
        ir::ManaProduction::Repeat {
            amount,
            production: repeated,
            choice: choice @ (ir::ManaChoiceTiming::Once | ir::ManaChoiceTiming::EachUnit),
        } if !matches!(amount, ir::Expr::Constant(_))
            && matches!(repeated.as_ref(), ir::ManaProduction::ChooseOne(..))
            && scope.resolution == super::bindings::Resolution::Activated
            && !scope.bindings.announces() =>
        {
            let ir::ManaProduction::ChooseOne(options) = repeated.as_ref() else {
                unreachable!("the guard names a choice");
            };
            let Some(colors) = mana_choice::colors(options) else {
                return Err(lowering.refuse(
                    "ManaProduction",
                    production,
                    NodeCapability::Engine("color choice among these productions"),
                ));
            };
            if matches!(choice, ir::ManaChoiceTiming::EachUnit) {
                mana_choice::activation_division(
                    lowering, scope, player, production, colors, amount,
                )
            } else {
                mana_choice::activation_color(lowering, scope, player, production, colors, amount)
            }
        }
        // One choice made once and repeated: "two mana of any one color".
        ir::ManaProduction::Repeat {
            amount: ir::Expr::Constant(amount),
            production: repeated,
            choice: ir::ManaChoiceTiming::Once,
        } if matches!(repeated.as_ref(), ir::ManaProduction::ChooseOne(..)) => {
            let ir::ManaProduction::ChooseOne(alternatives) = repeated.as_ref() else {
                unreachable!("the guard names a choice");
            };
            match bounded(*amount) {
                Some(repeats) => choose(lowering, scope, player, production, alternatives, repeats),
                None => Err(lowering.refuse(
                    "ManaProduction",
                    production,
                    NodeCapability::Engine("mana amount that one action does not bound"),
                )),
            }
        }
        // A choice for each mana is a mode of the ability in the catalog.
        ir::ManaProduction::Repeat {
            production: repeated,
            choice: ir::ManaChoiceTiming::EachUnit,
            ..
        } if matches!(repeated.as_ref(), ir::ManaProduction::ChooseOne(..)) => {
            mana_choice::paid_split(lowering, scope, player, production)
        }
        ir::ManaProduction::All(parts) if resolution::computed_parts(parts) => {
            resolution::fixed_parts(lowering, scope, player, parts)
        }
        ir::ManaProduction::All(parts) => {
            if resolution::resolves(lowering, scope)
                && resolution::distinct_parts(scope, player, parts)
            {
                return Ok(());
            }
            // Fixed symbols have no separate choices between units.
            let mut units = Vec::new();
            lowering.each("parts", parts, |lowering, part| {
                part_units(lowering, part, &mut units)
            })?;
            if units.is_empty() {
                return Err(lowering.refuse(
                    "ManaProduction",
                    production,
                    NodeCapability::Engine("mana amount that one action does not bound"),
                ));
            }
            if let Some(display) = lowering.display.and_then(|read| read()) {
                order_units(&symbol_runs(display), &mut units);
            }
            for color in units {
                let kind = scope.emitter.constant(color as i64);
                let count = scope.emitter.constant(1);
                add(scope, player, kind, count);
            }
            Ok(())
        }
        ir::ManaProduction::Repeat { .. } => Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("color distribution of a computed amount"),
        )),
        ir::ManaProduction::ColorsAmong {
            objects,
            each: false,
        } => mana_choice::color_among(lowering, scope, player, production, objects),
        ir::ManaProduction::CommanderIdentity => {
            mana_choice::commander_identity(lowering, scope, player, production)
        }
        ir::ManaProduction::ColorsAmong { objects, each } => {
            if !*each
                || lowering.origin != super::context::AbilityOrigin::Printed
                || !super::objects::cards_exiled_with_source(objects)
                || scope.resolution != super::bindings::Resolution::Activated
                || scope.extent != super::bindings::Extent::Whole
                || scope.mana_productions != 1
                || scope.mana_choice.is_some()
                || scope.mana_restriction.is_some()
                || player != scope.controller()
                || scope.source_object().is_none()
                || !scope
                    .emitter
                    .emit_sole_program(vizier_content_magic::craft::colors_mana())
            {
                return Err(lowering.refuse(
                    "ManaProduction",
                    production,
                    NodeCapability::Engine("a mana color among the colors of objects"),
                ));
            }
            lowering.crafted_materials = Some(super::context::CraftInput::Mana);
            Ok(())
        }
        ir::ManaProduction::LastNoted { amount: false } => {
            if scope.resolution != super::bindings::Resolution::Activated
                || scope.extent != super::bindings::Extent::Whole
                || scope.mana_productions != 1
                || scope.mana_choice.is_some()
                || scope.mana_restriction.is_some()
                || player != scope.controller()
                || scope.source_object().is_none()
                || !scope
                    .emitter
                    .emit_sole_program(crate::compiler_mana::lower_stored(
                        crate::ManaKindSource::NotedInteger(super::bindings::PAID_MANA_KIND_SLOT),
                    ))
            {
                return Err(lowering.refuse(
                    "ManaProduction",
                    production,
                    NodeCapability::Engine("noted mana kind of the source"),
                ));
            }
            scope.reads_noted_mana_kind = true;
            Ok(())
        }
        ir::ManaProduction::Primitive { .. }
        | ir::ManaProduction::SameTypeAsProduced
        | ir::ManaProduction::ManaCostOf(..)
        | ir::ManaProduction::SymbolsOf(..)
        | ir::ManaProduction::DifferentColors(..)
        | ir::ManaProduction::OtherColor
        | ir::ManaProduction::LostThisWay(..)
        | ir::ManaProduction::LastNoted { amount: true }
        | ir::ManaProduction::DraftNotedColor(..) => Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("mana production of this kind"),
        )),
    }
}

fn fixed_amount(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    color: &ir::ManaColor,
    amount: &ir::Expr,
) -> Lowered<()> {
    let kind = lowering.field("color", |lowering| vocabulary::mana_kind(lowering, color))?;
    let kind = scope
        .emitter
        .constant(crate::compiler_mana::mana_kind_tag(kind));
    let count = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, amount)
    })?;
    add(scope, player, kind, count);
    Ok(())
}

/// A count the engine bounds for one action.
fn bounded(count: i64) -> Option<u16> {
    u16::try_from(count)
        .ok()
        .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
}

/// The mana of one alternative, in printed order: "{R}" or "{R}{G}".
fn alternative_units(
    lowering: &mut Lowering,
    production: &ir::ManaProduction,
) -> Lowered<Vec<ManaColor>> {
    let mut units = Vec::new();
    match production {
        ir::ManaProduction::Amount { .. } => part_units(lowering, production, &mut units)?,
        ir::ManaProduction::All(parts) => {
            lowering
                .each("parts", parts, |lowering, part| {
                    part_units(lowering, part, &mut units)
                })
                .map(drop)?;
        }
        ir::ManaProduction::Primitive { .. }
        | ir::ManaProduction::ChooseOne(..)
        | ir::ManaProduction::Repeat { .. }
        | ir::ManaProduction::SameTypeAsProduced
        | ir::ManaProduction::CouldProduce { .. }
        | ir::ManaProduction::CommanderIdentity
        | ir::ManaProduction::ColorsAmong { .. }
        | ir::ManaProduction::ManaCostOf(..)
        | ir::ManaProduction::SymbolsOf(..)
        | ir::ManaProduction::DifferentColors(..)
        | ir::ManaProduction::OtherColor
        | ir::ManaProduction::LostThisWay(..)
        | ir::ManaProduction::LastNoted { .. }
        | ir::ManaProduction::DraftNotedColor(..) => {
            return Err(lowering.refuse(
                "ManaProduction",
                production,
                NodeCapability::Engine("this production within a combination"),
            ));
        }
    }
    if units.is_empty() {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("mana amount that one action does not bound"),
        ));
    }
    if let Some(display) = lowering.display.and_then(|read| read()) {
        order_units(&symbol_runs(display), &mut units);
    }
    Ok(units)
}

/// Find a distinct produced kind to identify each alternative at activation.
/// The complete output remains in the program; the kind is only its choice key.
fn choice_keys(outputs: &[Vec<ManaColor>]) -> Option<Vec<ManaColor>> {
    fn assign(outputs: &[Vec<ManaColor>], keys: &mut Vec<ManaColor>) -> bool {
        let Some(output) = outputs.get(keys.len()) else {
            return true;
        };
        for (index, color) in output.iter().enumerate() {
            if output[..index].contains(color) {
                continue;
            }
            if !keys.contains(color) {
                keys.push(*color);
                if assign(outputs, keys) {
                    return true;
                }
                keys.pop();
            }
        }
        false
    }
    let mut keys = Vec::with_capacity(outputs.len());
    assign(outputs, &mut keys).then_some(keys)
}

/// A fixed amount of one kind within an alternative.
fn part_units(
    lowering: &mut Lowering,
    production: &ir::ManaProduction,
    units: &mut Vec<ManaColor>,
) -> Lowered<()> {
    // A repeated fixed unit inside a simultaneous production has no
    // independent choice. Keep the same bounded unit representation used
    // by the enclosing All and by fixed alternatives.
    if let ir::ManaProduction::Repeat {
        production: repeated,
        amount: ir::Expr::Constant(amount),
        choice: ir::ManaChoiceTiming::Once | ir::ManaChoiceTiming::EachUnit,
    } = production
        && let Some(color) = one_unit(repeated)
    {
        let kind = lowering.field("color", |lowering| vocabulary::mana_kind(lowering, color))?;
        let Some(count) = bounded(*amount) else {
            return Err(lowering.refuse(
                "ManaProduction",
                production,
                NodeCapability::Engine("mana amount that one action does not bound"),
            ));
        };
        if units.len() + usize::from(count) > usize::from(MAXIMUM_BOUNDED_ITEMS) {
            return Err(lowering.refuse(
                "ManaProduction",
                production,
                NodeCapability::Engine("mana amount that one action does not bound"),
            ));
        }
        units.extend(std::iter::repeat_n(unit_color(kind), usize::from(count)));
        return Ok(());
    }
    let ir::ManaProduction::Amount { color, amount } = production else {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("this production within a combination"),
        ));
    };
    let kind = lowering.field("color", |lowering| vocabulary::mana_kind(lowering, color))?;
    let count = if let ir::Expr::Constant(amount) = amount {
        bounded(*amount)
    } else {
        None
    };
    let Some(count) = count else {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("mana amount that one action does not bound"),
        ));
    };
    if units.len() + usize::from(count) > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("mana amount that one action does not bound"),
        ));
    }
    units.extend(std::iter::repeat_n(unit_color(kind), usize::from(count)));
    Ok(())
}

pub(super) fn unit_color(kind: ManaKind) -> ManaColor {
    match kind {
        ManaKind::White => ManaColor::White,
        ManaKind::Blue => ManaColor::Blue,
        ManaKind::Black => ManaColor::Black,
        ManaKind::Red => ManaColor::Red,
        ManaKind::Green => ManaColor::Green,
        ManaKind::Colorless => ManaColor::Colorless,
    }
}

/// Contiguous runs of fixed mana symbols in the attributed clause.
fn symbol_runs(display: &crate::SourceDisplay) -> Vec<Vec<ManaColor>> {
    use vizier_content_magic::{ManaSymbol, RulesTextToken};
    let mut runs = Vec::new();
    let mut run = Vec::new();
    for token in &display.tokens {
        if let crate::SourceToken::Fixed(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind))) = token
        {
            run.push(unit_color(*kind));
        } else if !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs
}

/// Oracle IR orders a fixed combination by color. Use the last matching
/// printed run (after the activation cost) only if its multiset agrees.
fn order_units(runs: &[Vec<ManaColor>], units: &mut [ManaColor]) {
    let mut expected = units.to_vec();
    expected.sort_unstable();
    for run in runs.iter().rev().filter(|run| run.len() == units.len()) {
        let mut sorted = run.clone();
        sorted.sort_unstable();
        if sorted == expected {
            units.copy_from_slice(run);
            break;
        }
    }
}

/// The controller of a mana ability chooses one of two to six alternatives
/// as it is activated, and the ability adds that alternative's mana (rule
/// 605.3a: no target, no stack). Each alternative must have a distinct
/// produced kind to identify it in the activation's choice domain. The
/// program receives that kind as a parameter after the controller.
///
/// Alternatives of the same amount of one kind add through one validated
/// resource action, which reads the chosen kind. Alternatives of different
/// amounts compare the chosen kind with each alternative's kind in turn and
/// add that alternative's complete mana output.
fn choose(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    production: &ir::ManaProduction,
    alternatives: &[ir::ManaProduction],
    repeats: u16,
) -> Lowered<()> {
    let outputs = lowering.each("alternatives", alternatives, |lowering, alternative| {
        let units = alternative_units(lowering, alternative)?;
        let total = units.len() * usize::from(repeats);
        if total > usize::from(MAXIMUM_BOUNDED_ITEMS) {
            return Err(lowering.refuse(
                "ManaProduction",
                alternative,
                NodeCapability::Engine("mana amount that one action does not bound"),
            ));
        }
        Ok(units.repeat(usize::from(repeats)))
    });
    let outputs = outputs?;
    // The kind is picked as an ability is activated, which a resolving spell
    // or trigger cannot do (rule 608.2d).
    if scope.resolution != super::bindings::Resolution::Activated
        && resolution::resolves(lowering, scope)
    {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("color choice among these productions"),
        ));
    }
    if !(2..=ManaColor::ALL.len() + 1).contains(&outputs.len()) {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("more than six mana alternatives"),
        ));
    }
    let Some(kinds) = choice_keys(&outputs).filter(|_| scope.mana_choice.is_none()) else {
        return Err(lowering.refuse(
            "ManaProduction",
            production,
            NodeCapability::Engine("mana choice kinds"),
        ));
    };
    scope.mana_choice = Some(kinds.clone());
    let chosen = scope.emitter.parameter(ValueType::Int);
    let uniform = outputs.iter().all(|output| {
        output.len() == outputs[0].len() && output.iter().all(|unit| *unit == output[0])
    });
    if uniform {
        // Only a uniform colored output has one color. For mixed outputs
        // the key merely identifies the chosen alternative (rule 106.1a).
        if scope.resolution == super::bindings::Resolution::Activated
            && !kinds.contains(&ManaColor::Colorless)
            && let Some(result) = scope.result.filter(|&id| id != u32::MAX)
        {
            scope.produced_color = Some((result, chosen));
        }
        let amount = scope
            .emitter
            .constant(i64::try_from(outputs[0].len()).expect("a bounded amount"));
        let validation = scope.emitter.constant(RESOURCE_VALIDATION_NONE);
        super::operation::apply(
            scope,
            ActionKind::AddValidatedResource,
            vec![player, chosen, amount, validation],
            1,
        );
        return Ok(());
    }
    let maximum = outputs.iter().map(Vec::len).max().expect("alternatives");
    let stride = maximum * 2 + 2;
    // Each alternative owns a block of registers: the kind it is chosen by,
    // the comparison, then a kind and an amount for each unit it adds.
    let bases = outputs
        .iter()
        .map(|_| {
            let first = scope.emitter.register(ValueType::Int).index;
            for _ in 1..stride {
                scope.emitter.register(ValueType::Int);
            }
            first
        })
        .collect::<Vec<_>>();
    let mut tail = Vec::new();
    for ((output, key), base) in outputs.iter().zip(kinds).zip(bases).rev() {
        let discriminator = Register::new(base, ValueType::Int);
        let condition = Register::new(base + 1, ValueType::Bool);
        let mut then_operations = Vec::with_capacity(output.len() * 3);
        for (offset, color) in (0_u16..).step_by(2).zip(output) {
            let kind = Register::new(base + 2 + offset, ValueType::Int);
            let amount = Register::new(base + 3 + offset, ValueType::Int);
            then_operations.extend([
                Operation::ConstInt {
                    out: kind,
                    value: *color as i64,
                },
                Operation::ConstInt {
                    out: amount,
                    value: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    inputs: vec![player, kind, amount],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ]);
        }
        tail = vec![
            Operation::ConstInt {
                out: discriminator,
                value: key as i64,
            },
            Operation::CompareInt {
                out: condition,
                left: chosen,
                right: discriminator,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition,
                then_operations,
                else_operations: tail,
            },
        ];
    }
    scope.emitter.require(vizier_rules::Capability::CoreAction(
        ActionKind::AddResource,
    ));
    for operation in tail {
        scope.emitter.push(operation);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        ManaColor::{Blue, Green, White},
        order_units,
    };

    #[test]
    fn controlled_colors_requires_the_exact_monocolored_filter() {
        use super::{controlled_colors, ir};
        use crate::oracle_node::bindings::Resolution;
        use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet::One};
        let own = Filter::ControlledBy(One(AbilityController));
        let exact = |n| Filter::Property {
            property: ir::Property::ColorCount,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(n),
            },
        };
        let objects = |filter| ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter,
        };
        let query = |filter| controlled_colors(&objects(filter), Resolution::Activated);
        assert_eq!(
            query(own.clone()),
            Some(vizier_content_magic::vivid::mana())
        );
        let filtered = objects(Filter::AllOf(vec![own.clone(), exact(1)]));
        assert!(controlled_colors(&filtered, Resolution::Spell).is_none());
        for filters in [vec![own.clone(), exact(1)], vec![exact(1), own.clone()]] {
            assert_eq!(
                query(Filter::AllOf(filters)),
                Some(vizier_content_magic::vivid::monocolored_mana())
            );
        }
        assert!(query(exact(1)).is_none());
        assert!(query(Filter::AllOf(vec![own.clone(), exact(2)])).is_none());
        assert!(query(Filter::AllOf(vec![own, exact(1), exact(0)])).is_none());
    }

    #[test]
    fn crafted_color_production_requires_the_source_link_and_each_color() {
        use super::{Lowering, Scope, ir, lower_production};
        use crate::oracle_node::bindings::{Bindings, Extent, Resolution};
        use vizier_rules::ProgramKind;

        let production: ir::ManaProduction = serde_json::from_value(serde_json::json!({
            "ColorsAmong":{"each":true,"objects":{"kind":"Zone","args":{
                "scope":{"Shared":"Exile"},"kind":"Card",
                "filter":{"kind":"ExiledWith","args":{"kind":"Source"}}
            }}}
        }))
        .unwrap();
        let scope = || Scope {
            resolution: Resolution::Activated,
            extent: Extent::Whole,
            bindings: Bindings::with_source(),
            ..Scope::default()
        };
        let mut state = scope();
        let player = state.controller();
        let mut lowering = Lowering::default();
        lower_production(&mut lowering, &mut state, player, &production).unwrap();
        assert_eq!(
            lowering.crafted_materials,
            Some(crate::oracle_node::context::CraftInput::Mana)
        );
        assert_eq!(
            state.emitter.finish(ProgramKind::ActivatedCost),
            vizier_content_magic::craft::colors_mana()
        );

        let ir::ManaProduction::ColorsAmong { objects, .. } = production else {
            panic!("expected colors among");
        };
        // One mana of one of those colors is a choice of the activation, and
        // the cost records no materials for it (rules 106.7 and 605.3b).
        let one = ir::ManaProduction::ColorsAmong {
            objects,
            each: false,
        };
        let mut state = scope();
        let player = state.controller();
        let mut lowering = Lowering::default();
        lower_production(&mut lowering, &mut state, player, &one).unwrap();
        assert_eq!(lowering.crafted_materials, None);
        assert!(state.mana_colors_among.is_some());

        // Each color of another zone has no program.
        let elsewhere: ir::ManaProduction = serde_json::from_value(serde_json::json!({
            "ColorsAmong":{"each":true,"objects":{"kind":"Zone","args":{
                "scope":{"Shared":"Graveyard"},"kind":"Card","filter":{"kind":"Any"}
            }}}
        }))
        .unwrap();
        let mut state = scope();
        let player = state.controller();
        assert!(
            lower_production(&mut Lowering::default(), &mut state, player, &elsewhere).is_err()
        );
    }

    #[test]
    fn turn_lived_choice_compiles_and_preserves_its_operands() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_rules::{ActionKind, DecisionKind, Operation, ResourceLifetime};

        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = probe_source(
            "Land",
            "When this land is turned face up, add two mana of any one color. Until end of turn, you don't lose this mana as steps and phases end.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        let (player, color) = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::Choose {
                    player,
                    out,
                    kind: DecisionKind::Color,
                    ..
                } = op
                {
                    Some((*player, *out))
                } else {
                    None
                }
            })
            .expect("color choice");
        let inputs = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::ApplyAction {
                    kind: ActionKind::ProduceColoredMana,
                    inputs,
                    ..
                } = op
                {
                    Some(inputs)
                } else {
                    None
                }
            })
            .expect("mana production");
        assert_eq!(inputs.len(), 4);
        assert_eq!((inputs[0], inputs[1]), (player, color));
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::ConstInt { out, value: 2 } if *out == inputs[2]))
        );
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if *out == inputs[3] && *value == i64::from(ResourceLifetime::Turn.tag()))));
        rules.verify(program).unwrap();
    }

    #[test]
    fn turn_lived_choice_takes_two_colors_and_refuses_colorless() {
        use super::{Lowering, Scope, ir};
        use crate::oracle_node::bindings::Resolution;
        let unit = |color| ir::ManaProduction::Amount {
            color,
            amount: ir::Expr::Constant(1),
        };
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            ..Scope::default()
        };
        let operation = ir::Operation::AddMana {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            mana: ir::ManaProduction::Repeat {
                amount: ir::Expr::Constant(2),
                production: Box::new(ir::ManaProduction::ChooseOne(vec![
                    unit(ir::ManaColor::Blue),
                    unit(ir::ManaColor::Green),
                ])),
                choice: ir::ManaChoiceTiming::Once,
            },
            restriction: Some(ir::ManaUse::Persists(ir::Duration::EndOfTurn)),
        };
        crate::oracle_node::operation::lower_operation(
            &mut Lowering::default(),
            &mut scope,
            &operation,
        )
        .unwrap();
        // Colorless is no color to choose among.
        let colorless = ir::Operation::AddMana {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            mana: ir::ManaProduction::ChooseOne(vec![
                unit(ir::ManaColor::Blue),
                unit(ir::ManaColor::Colorless),
            ]),
            restriction: Some(ir::ManaUse::Persists(ir::Duration::EndOfTurn)),
        };
        assert!(
            crate::oracle_node::operation::lower_operation(
                &mut Lowering::default(),
                &mut scope,
                &colorless
            )
            .is_err()
        );
    }

    #[test]
    fn branch_turn_lived_mana_reaches_the_catalog() {
        use crate::oracle_node::CompilePath;
        use vizier_rules::{ActionKind, Operation, ResourceLifetime};
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id": "7a30316b-dcd5-4a4b-b959-eecde7ca92e7",
            "name": "Branch of Vitu-Ghazi", "layout": "normal", "type_line": "Land",
            "oracle_text": "{T}: Add {C}.\nDisguise {3} (You may cast this card face down for {3} as a 2/2 creature with ward {2}. Turn it face up any time for its disguise cost.)\nWhen this land is turned face up, add two mana of any one color. Until end of turn, you don't lose this mana as steps and phases end.",
            "keywords": ["Disguise"]
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        assert!(card.abilities.iter().any(|ability| {
            let ops = &ability.program.operations;
            ops.iter().any(|op| if let Operation::ApplyAction { kind: ActionKind::ProduceColoredMana, inputs, .. } = op {
                inputs.len() == 4 && ops.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if *out == inputs[3] && *value == i64::from(ResourceLifetime::Turn.tag())))
            } else { false })
        }));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn fixed_repeat_inside_all_emits_bounded_units() {
        use super::{Lowering, Scope, ir, lower_production};
        use vizier_rules::{ActionKind, Operation, ProgramKind};

        let unit = ir::ManaProduction::Amount {
            color: ir::ManaColor::Blue,
            amount: ir::Expr::Constant(1),
        };
        let repeat = |amount| ir::ManaProduction::Repeat {
            amount,
            production: Box::new(unit.clone()),
            choice: ir::ManaChoiceTiming::Once,
        };
        let production = ir::ManaProduction::All(vec![unit.clone(), repeat(ir::Expr::Constant(2))]);
        let mut scope = Scope::default();
        let player = scope.controller();
        lower_production(&mut Lowering::default(), &mut scope, player, &production).unwrap();
        let program = scope.emitter.finish(ProgramKind::ActivatedCost);
        assert_eq!(
            program
                .operations
                .iter()
                .filter(|op| matches!(
                    op,
                    Operation::ApplyAction {
                        kind: ActionKind::AddResource,
                        ..
                    }
                ))
                .count(),
            3
        );
        crate::default_ruleset().unwrap().verify(&program).unwrap();

        for amount in [
            ir::Expr::Constant(0),
            ir::Expr::Constant(1024),
            ir::Expr::AnnouncedX,
        ] {
            let mut scope = Scope::default();
            let player = scope.controller();
            let invalid = ir::ManaProduction::All(vec![unit.clone(), repeat(amount)]);
            assert!(
                lower_production(&mut Lowering::default(), &mut scope, player, &invalid).is_err()
            );
        }
    }

    #[test]
    fn fixed_mana_normal_compile_has_executable_and_catalog() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_rules::{ActionKind, Operation};

        let source = probe_source("Artifact", "{T}: Add {U}{U}.");
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.spec.activation.as_ref().unwrap().mana_ability);
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                ..
            }
        )));
        rules.verify(&ability.program).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = &catalog.abilities[0];
        assert!(ability.activation.as_ref().unwrap().is_mana_ability);
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                ..
            }
        )));
    }

    #[test]
    fn mixed_mana_alternatives_keep_outputs_and_upkeep_restriction() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_rules::{ActionKind, Operation};

        let mut source = probe_source(
            "Creature — Unicorn",
            "{T}: Add {U} or {C}{U}. Spend this mana only to pay cumulative upkeep costs.",
        );
        source.power = Some("2".to_owned());
        source.toughness = Some("2".to_owned());
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let activation = ability.spec.activation.as_ref().unwrap();
        assert_eq!(
            activation.mana_kind_choices,
            vec![Blue, super::ManaColor::Colorless]
        );
        assert_eq!(
            activation.mana_spend_restrictions,
            vec![crate::ManaSpendRestrictionSpec::cumulative_upkeep()]
        );
        rules.verify(&ability.program).unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        let ability = &catalog.abilities[0];
        assert_eq!(
            ability.activation.as_ref().unwrap().mana_spend_restrictions,
            vec![vizier_content_magic::ManaSpendRestrictionDefinition::cumulative_upkeep()]
        );
        let program = catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        let branch = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } = op
                {
                    Some((then_operations, else_operations))
                } else {
                    None
                }
            })
            .unwrap();
        let count_adds = |ops: &[Operation]| {
            ops.iter()
                .filter(|op| {
                    matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::AddResource,
                            ..
                        }
                    )
                })
                .count()
        };
        assert_eq!(count_adds(branch.0), 1);
        let second = branch
            .1
            .iter()
            .find_map(|op| {
                if let Operation::If {
                    then_operations, ..
                } = op
                {
                    Some(then_operations)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(count_adds(second), 2);
        let constants = |ops: &[Operation]| {
            ops.iter()
                .filter_map(|op| {
                    if let Operation::ConstInt { value, .. } = op {
                        Some(*value)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(constants(branch.0), vec![Blue as i64, 1]);
        assert_eq!(
            constants(second),
            vec![super::ManaColor::Colorless as i64, 1, Blue as i64, 1]
        );
    }

    #[test]
    fn mixed_mana_choice_keys_require_distinct_produced_kinds() {
        use super::{ManaColor::Colorless, choice_keys};
        assert_eq!(
            choice_keys(&[vec![Blue], vec![Blue, Colorless]]),
            Some(vec![Blue, Colorless])
        );
        assert_eq!(choice_keys(&[vec![Blue], vec![Blue, Blue]]), None);
        assert_eq!(
            choice_keys(&[vec![Blue, Green], vec![Blue]]),
            Some(vec![Green, Blue])
        );
    }

    #[test]
    fn next_untap_restriction_belongs_to_its_mana_ability() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = probe_source(
            "Land",
            "{T}: Add {C}.\n{T}: Add {W} or {U}. This land doesn't untap during your next untap step.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let [ordinary, restricted] = card.abilities.as_slice() else {
            panic!("two printed abilities");
        };
        assert!(ordinary.spec.activation.as_ref().unwrap().mana_ability);
        assert!(restricted.spec.activation.as_ref().unwrap().mana_ability);
        assert_eq!(restricted.program.kind, ProgramKind::Resolution);
        assert_eq!(
            restricted
                .spec
                .activation
                .as_ref()
                .unwrap()
                .mana_kind_choices,
            vec![White, Blue]
        );
        assert!(!ordinary.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: ActionKind::RestrictObjectUntap,
                ..
            }
        )));
        let source_parameter = restricted
            .program
            .parameters
            .iter()
            .find(|parameter| parameter.value_type == ValueType::Target)
            .expect("source parameter");
        assert!(restricted.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction { kind: ActionKind::RestrictObjectUntap, inputs, .. }
                if inputs.first() == Some(source_parameter)
        )));
    }

    #[test]
    fn turn_lived_fixed_mana_keeps_event_amount_and_refuses_other_lifetimes() {
        use super::{Lowering, Scope, ir};
        use crate::oracle_node::bindings::{EventAmount, Resolution};
        use crate::oracle_node::operation::lower_operation;
        use vizier_rules::{ActionKind, Operation, ProgramKind, ResourceLifetime, ValueType};

        let production = ir::ManaProduction::Repeat {
            amount: ir::Expr::EventAmount,
            production: Box::new(ir::ManaProduction::Amount {
                color: ir::ManaColor::Green,
                amount: ir::Expr::Constant(1),
            }),
            choice: ir::ManaChoiceTiming::Once,
        };
        let make = |mana, duration| ir::Operation::AddMana {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            mana,
            restriction: Some(ir::ManaUse::Persists(duration)),
        };
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            damage_amount: EventAmount::Available,
            ..Scope::default()
        };
        lower_operation(
            &mut Lowering::default(),
            &mut scope,
            &make(production.clone(), ir::Duration::EndOfTurn),
        )
        .unwrap();
        assert!(scope.mana_restriction.is_none());
        assert_eq!(scope.mana_productions, 1);
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        crate::default_ruleset().unwrap().verify(&program).unwrap();
        let amount = program
            .parameters
            .iter()
            .find(|p| p.value_type == ValueType::Int)
            .unwrap();
        let inputs = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    inputs,
                    ..
                } = op
                {
                    Some(inputs)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(inputs.len(), 4);
        assert_eq!(inputs[2], *amount);
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ConstInt { out, value }
                if *out == inputs[3] && *value == i64::from(ResourceLifetime::Turn.tag()))));
        assert!(scope_mana_refused(
            &make(production.clone(), ir::Duration::EndOfCombat),
            Resolution::Triggered
        ));
        assert!(scope_mana_refused(
            &make(production.clone(), ir::Duration::EndOfTurn),
            Resolution::Activated
        ));
        // A captured amount is only available when the trigger supplies it.
        assert!(scope_mana_refused(
            &make(production, ir::Duration::EndOfTurn),
            Resolution::Triggered
        ));
        let choice = ir::ManaProduction::ChooseOne(vec![ir::ManaProduction::Amount {
            color: ir::ManaColor::Green,
            amount: ir::Expr::Constant(1),
        }]);
        assert!(scope_mana_refused(
            &make(choice, ir::Duration::EndOfTurn),
            Resolution::Triggered
        ));
    }

    fn scope_mana_refused(
        operation: &super::ir::Operation,
        resolution: super::super::bindings::Resolution,
    ) -> bool {
        let mut scope = super::Scope {
            resolution,
            ..super::Scope::default()
        };
        super::super::operation::lower_operation(
            &mut super::Lowering::default(),
            &mut scope,
            operation,
        )
        .is_err()
    }

    #[test]
    fn measured_mana_activations_bind_the_correct_source() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_rules::{Operation, ProgramKind, QueryKind, ValueType};
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (kind, text, source_kind, query) in [
            (
                "Land",
                "{T}: Add {U} for each artifact you control.",
                ValueType::Object,
                QueryKind::ObjectCharacteristicCount,
            ),
            (
                "Artifact",
                "{T}: Add {G} for each charge counter on this artifact.",
                ValueType::Target,
                QueryKind::ObjectCounterCount,
            ),
        ] {
            let source = probe_source(kind, text);
            let (path, result) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text} {result:?}");
            let card = result.unwrap();
            let ability = &card.abilities[0];
            let p = &ability.program;
            assert_eq!(p.kind, ProgramKind::ActivatedCost);
            assert_eq!(p.parameters[1].value_type, source_kind);
            assert!(ability.spec.effects.is_empty());
            assert!(
                matches!(&p.operations[1], Operation::Query{kind, inputs, ..}
                if *kind == query && inputs[0] == p.parameters[1])
            );
        }
    }

    #[test]
    fn fixed_counter_production_uses_normal_node_path() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_rules::{ActionKind, Operation, QueryKind};
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = probe_source(
            "Enchantment",
            "At the beginning of your first main phase, add {B} for each charge counter on this enchantment.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node);
        let card = result.unwrap();
        let operations = &card.abilities[0].program.operations;
        let count = operations
            .iter()
            .find_map(|op| {
                if let Operation::Query {
                    kind: QueryKind::ObjectReferenceCounterCount,
                    out,
                    ..
                } = op
                {
                    Some(*out)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::AddResource, inputs, .. } if inputs.len() == 3 && inputs[2] == count)));
    }

    #[test]
    fn spending_unions_do_not_widen_nonpermanent_activations_or_mismatched_types() {
        use super::{ManaSpendRestrictionSpec as Restriction, spend_restriction};
        use crate::{
            ManaPayments, ManaSpendAtom, ManaSpendQualitySpec, PermanentType, RegionCardType,
        };
        use oracle_ir_grammar::model::{
            ir::{ManaUse, ObjectFilter},
            mtg_types::CardType,
        };
        let spell = |kind| ManaUse::CastSpell(ObjectFilter::CardType(kind));
        let activated = |kind, permanents_only| ManaUse::ActivateAbility {
            sources: ObjectFilter::CardType(kind),
            permanents_only,
        };
        let either = |a, b| spend_restriction(&ManaUse::Either(vec![a, b]));
        // The payments and the card types of each predicate term.
        let found = |restriction: Option<Restriction>| {
            let Some(Restriction::Predicate(spec)) = restriction else {
                panic!("expected a predicate");
            };
            spec.terms
                .into_iter()
                .flatten()
                .map(|term| (term.group, term.payments, term.atom))
                .collect::<Vec<_>>()
        };
        let artifact = RegionCardType::Permanent(PermanentType::Artifact);
        let creature = RegionCardType::Permanent(PermanentType::Creature);
        let card = |kind| ManaSpendAtom::Quality(ManaSpendQualitySpec::CardType(kind));
        assert_eq!(
            found(either(
                activated(CardType::Artifact, true),
                spell(CardType::Artifact)
            )),
            [(
                0,
                ManaPayments::CAST | ManaPayments::ACTIVATE_PERMANENT,
                card(artifact)
            )]
        );
        // Sources in any zone are a wider permission.
        assert_eq!(
            found(either(
                spell(CardType::Artifact),
                activated(CardType::Artifact, false)
            )),
            [(
                0,
                ManaPayments::CAST | ManaPayments::ACTIVATE,
                card(artifact)
            )]
        );
        // Different types stay two separate alternatives.
        assert_eq!(
            found(either(
                spell(CardType::Creature),
                activated(CardType::Artifact, true)
            )),
            [
                (0, ManaPayments::ACTIVATE_PERMANENT, card(artifact)),
                (1, ManaPayments::CAST, card(creature)),
            ]
        );
        let union = |terms| spend_restriction(&ManaUse::CastSpell(ObjectFilter::AnyOf(terms)));
        let instant = || ObjectFilter::CardType(CardType::Instant);
        let sorcery = || ObjectFilter::CardType(CardType::Sorcery);
        assert_eq!(
            found(union(vec![instant(), sorcery()])),
            [
                (0, ManaPayments::CAST, card(RegionCardType::Instant)),
                (1, ManaPayments::CAST, card(RegionCardType::Sorcery)),
            ]
        );
        assert_eq!(union(vec![instant(), instant()]), None);
        assert_eq!(
            union(vec![instant(), sorcery(), ObjectFilter::Tapped]),
            None
        );
        assert_eq!(union(vec![instant(), ObjectFilter::Tapped]), None);
    }

    #[test]
    fn spending_rules_only_attach_to_a_complete_mana_activation() {
        use super::{Lowering, ManaSpendRestrictionSpec, Scope, ir};
        use crate::oracle_node::bindings::{Extent, Resolution};
        use crate::oracle_node::operation::lower_operation;
        let lower = |resolution, extent, restriction| {
            let mut scope = Scope {
                resolution,
                extent,
                ..Scope::default()
            };
            lower_operation(
                &mut Lowering::default(),
                &mut scope,
                &ir::Operation::AddMana {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    mana: ir::ManaProduction::Amount {
                        color: ir::ManaColor::Blue,
                        amount: ir::Expr::Constant(1),
                    },
                    restriction: Some(restriction),
                },
            )
            .map(|()| scope.mana_restriction)
        };
        let only_spells = || ir::ManaUse::CastSpell(ir::ObjectFilter::Any);
        assert_eq!(
            lower(Resolution::Activated, Extent::Whole, only_spells()).unwrap(),
            Some(ManaSpendRestrictionSpec::cast_any())
        );
        for (resolution, extent) in [
            (Resolution::Activated, Extent::Step),
            (Resolution::Activated, Extent::Branch),
            (Resolution::Spell, Extent::Whole),
            (Resolution::Triggered, Extent::Whole),
        ] {
            assert!(lower(resolution, extent, only_spells()).is_err());
        }
        // A payment records whether its cost has {X} (rule 107.3).
        let has_x = lower(
            Resolution::Activated,
            Extent::Whole,
            ir::ManaUse::Purpose(ir::ManaPurpose::XCost),
        )
        .unwrap();
        assert!(format!("{has_x:?}").contains("CostHasX"), "{has_x:?}");
    }

    #[test]
    fn printed_order_cannot_add_or_replace_any_mana() {
        let mut units = [White, Green, Green];
        order_units(
            &[
                vec![Green, White, White],
                vec![Green, Blue, White],
                vec![Green, White],
            ],
            &mut units,
        );
        assert_eq!(units, [White, Green, Green]);
        order_units(
            &[vec![Green, White, Green], vec![Green, Green, White]],
            &mut units,
        );
        assert_eq!(units, [Green, Green, White]);
    }

    #[test]
    fn repeat_fixed_unit_shares_amount_lowering_and_refuses_other_productions() {
        use super::{Lowering, Scope, ir, lower_production};
        use vizier_rules::{ActionKind, Operation, ProgramKind};

        let unit = |color, amount| ir::ManaProduction::Amount { color, amount };
        let repeat = |production, amount, choice| ir::ManaProduction::Repeat {
            amount,
            production: Box::new(production),
            choice,
        };
        for choice in [ir::ManaChoiceTiming::Once, ir::ManaChoiceTiming::EachUnit] {
            let mut scope = Scope::default();
            let player = scope.controller();
            let production = repeat(
                unit(ir::ManaColor::Black, ir::Expr::Constant(1)),
                ir::Expr::Constant(-2),
                choice,
            );
            lower_production(&mut Lowering::default(), &mut scope, player, &production).unwrap();
            assert_eq!(scope.mana_productions, 1);
            let program = scope.emitter.finish(ProgramKind::Resolution);
            assert!(matches!(program.operations.as_slice(), [
                Operation::ConstInt { .. },
                Operation::ConstInt { value: -2, out: value },
                Operation::ConstInt { value: 0, out: zero },
                Operation::CheckedSubtractFloorZero { left, right, out: count },
                Operation::ApplyAction { kind: ActionKind::AddResource, inputs, .. },
                Operation::Return,
            ] if left == value && right == zero && inputs.len() == 3
                && inputs[0] == player && inputs[2] == *count));
        }
        let mut scope = Scope::default();
        let player = scope.controller();
        let count = scope.emitter.constant(4);
        scope
            .bound_numbers
            .push(crate::oracle_node::bindings::BoundNumber {
                result: 7,
                value: count,
                signed: false,
                revealed: None,
            });
        let production = repeat(
            unit(ir::ManaColor::Colorless, ir::Expr::Constant(1)),
            ir::Expr::BoundValue(ir::ResultId(7)),
            ir::ManaChoiceTiming::Once,
        );
        lower_production(&mut Lowering::default(), &mut scope, player, &production).unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::AddResource, inputs, .. }
                if inputs.len() == 3 && inputs[0] == player && inputs[2] == count
        )));
        // Two printed units, three times, are one action for six mana.
        let mut scope = Scope::default();
        let player = scope.controller();
        let production = repeat(
            unit(ir::ManaColor::Black, ir::Expr::Constant(2)),
            ir::Expr::Constant(3),
            ir::ManaChoiceTiming::Once,
        );
        lower_production(&mut Lowering::default(), &mut scope, player, &production).unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(matches!(program.operations.as_slice(), [
            Operation::ConstInt { .. },
            Operation::ConstInt { value: 3, out: amount },
            Operation::ConstInt { value: 2, out: times },
            Operation::CheckedMultiply { left, right, out: count },
            Operation::ApplyAction { kind: ActionKind::AddResource, inputs, .. },
            Operation::Return,
        ] if left == amount && right == times && inputs.len() == 3
            && inputs[0] == player && inputs[2] == *count));
        for production in [
            repeat(
                unit(ir::ManaColor::Chosen, ir::Expr::Constant(1)),
                ir::Expr::Constant(3),
                ir::ManaChoiceTiming::Once,
            ),
            repeat(
                unit(ir::ManaColor::Black, ir::Expr::Constant(1)),
                ir::Expr::BoundValue(ir::ResultId(7)),
                ir::ManaChoiceTiming::Once,
            ),
        ] {
            let mut scope = Scope::default();
            let player = scope.controller();
            assert!(
                lower_production(&mut Lowering::default(), &mut scope, player, &production)
                    .is_err()
            );
        }
    }

    #[test]
    fn repeat_graveyard_count_compiles_through_normal_node_path() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_rules::{ActionKind, Operation, QueryKind};
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = probe_source(
            "Instant",
            "Add {B} for each creature card in your graveyard.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node);
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.spec.effects.is_empty());
        let program = &ability.program;
        let count = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::Query {
                    kind: QueryKind::ObjectSetSize,
                    out,
                    ..
                } = op
                {
                    Some(*out)
                } else {
                    None
                }
            })
            .expect("graveyard selection is counted");
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::AddResource, inputs, .. }
                if inputs.len() == 3 && inputs[2] == count
        )));
    }

    #[test]
    fn repeat_counter_trigger_preserves_source_and_count() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = probe_source(
            "Enchantment",
            "At the beginning of your first main phase, add {B} for each charge counter on this enchantment.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node);
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.spec.effects.is_empty());
        let program = &ability.program;
        let (source, count) = program
            .operations
            .iter()
            .find_map(|op| {
                if let Operation::Query {
                    kind: QueryKind::ObjectReferenceCounterCount,
                    inputs,
                    out,
                } = op
                {
                    Some((inputs[0], *out))
                } else {
                    None
                }
            })
            .expect("source counters are counted");
        assert_eq!(source.value_type, ValueType::Object);
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::AddResource, inputs, .. }
                if inputs.len() == 3 && inputs[0].value_type == ValueType::Player && inputs[2] == count
        )));
    }

    #[test]
    fn repeat_bound_graveyard_count_is_reused_for_life() {
        use crate::oracle_node::{CompilePath, tests::probe_source};
        use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = probe_source(
            "Sorcery",
            "For each artifact or creature card in target opponent's graveyard, add {C} and you gain 1 life.",
        );
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node);
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.spec.effects.is_empty());
        assert_eq!(ability.spec.targets.len(), 1);
        let operations = &ability.program.operations;
        let count = operations
            .iter()
            .find_map(|op| {
                if let Operation::Query {
                    kind: QueryKind::ObjectSetSize,
                    out,
                    ..
                } = op
                {
                    Some(*out)
                } else {
                    None
                }
            })
            .expect("target graveyard is counted");
        assert!(operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::AddResource, inputs, .. }
                if inputs.len() == 3 && inputs[2] == count
        )));
        assert!(operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs }
                if inputs.len() == 2 && inputs[1] == count
        )));
    }
}

#[cfg(test)]
#[test]
fn counter_units_require_the_paid_component_and_one_mana_kind() {
    use ir::{ManaColor, ManaProduction};
    let unit = |color| ManaProduction::Amount {
        color,
        amount: ir::Expr::Constant(1),
    };
    let repeat = ManaProduction::Repeat {
        production: Box::new(unit(ManaColor::Blue)),
        amount: ir::Expr::PaidCountersRemoved {
            payment: ir::PaymentRef::Activation,
            component: vec![1],
        },
        choice: ir::ManaChoiceTiming::Once,
    };
    let body = |mana| ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(0),
            operation: ir::Operation::AddMana {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                mana,
                restriction: None,
            },
        }],
    };
    let single = body(repeat.clone());
    assert_eq!(counter_units(&single, 1), Some((&ManaColor::Blue, false)));
    assert!(counter_units(&single, 0).is_none());
    let combined = |color| body(ManaProduction::All(vec![unit(color), repeat.clone()]));
    assert_eq!(
        counter_units(&combined(ManaColor::Blue), 1),
        Some((&ManaColor::Blue, true))
    );
    assert!(counter_units(&combined(ManaColor::Black), 1).is_none());
}

#[cfg(test)]
#[test]
fn land_tap_output_is_distinct_from_unit_type_and_validates_in_catalog() {
    use super::{CompilePath, tests::probe_source};
    use vizier_content_magic::{ManaKind, StaticOperation, decode_static_operation};

    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, expected) in [
        (
            "If a land is tapped for mana, it produces {B} instead of any other type.",
            StaticOperation::LandManaProduction(ManaKind::Black),
        ),
        (
            "If a land is tapped for mana, it produces {B} instead of any other type and amount.",
            StaticOperation::LandTapManaUnit(ManaKind::Black),
        ),
        (
            "{G}, {T}, Discard a card: Until end of turn, if you tap a land for mana, it produces one mana of a color of your choice instead of any other type and amount.",
            StaticOperation::ChooseLandTapColor {
                marker_capture:
                    crate::compiler_mana_replacement::ACTIVATED_MANA_REPLACE_MARKER_CAPTURE,
            },
        ),
    ] {
        let source = probe_source("Enchantment", text);
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let operation = match ability.continuous_programs.as_slice() {
            [] => &ability.program,
            [contribution] => contribution,
            _ => panic!("one replacement effect"),
        };
        assert_eq!(decode_static_operation(operation), Ok(expected));
        assert!(ability.display.is_some());
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
#[test]
fn controller_tap_replacement_requires_a_full_color_domain() {
    let choice = |colors: &[&str]| {
        let options = colors
            .iter()
            .map(|color| {
                serde_json::json!({
                    "Amount": {"amount":{"kind":"Constant","args":1}, "color":color}
                })
            })
            .collect::<Vec<_>>();
        let body: ir::Program = serde_json::from_value(serde_json::json!({
            "instructions":[{"kind":"Effect","args":{"result":4_294_967_294_u32,
                "operation":{"kind":"CreateReplacement","args":{
                    "event":{"ProduceMana":{"by":{"kind":"AbilityController"},
                        "sources":{"kind":"CardType","args":"Land"}}},
                    "duration":"EndOfTurn","limit":"UntilExpired",
                    "body":{"instructions":[{"kind":"Effect","args":{"result":4_294_967_295_u32,
                        "operation":{"kind":"ModifyEvent","args":{
                            "change":{"AddMana":{"ChooseOne":options}}
                        }}
                    }}]}
                }}
            }}]
        }))
        .unwrap();
        controller_land_tap_choice(&body).is_some()
    };
    assert!(choice(&["White", "Blue", "Black", "Red", "Green"]));
    assert!(!choice(&["White", "Blue", "Black", "Red"]));
    assert!(!choice(&["White", "Blue", "Black", "Red", "Red"]));
    assert!(!choice(&["White", "Blue", "Black", "Red", "Colorless"]));
}

#[cfg(test)]
#[test]
fn temporary_land_mana_links_one_continuous_contribution() {
    use super::{CompilePath, tests::probe_source};
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (kind, text) in [
        (
            "Instant",
            "Until end of turn, whenever a player taps an Island for mana, that player adds an additional {U}.",
        ),
        (
            "Sorcery",
            "Until end of turn, whenever a player taps a Swamp for mana, that player adds an additional {B}.",
        ),
        (
            "Enchantment",
            "{U}: Until end of turn, if you tap a land you control for mana, it produces {U} instead of any other type.",
        ),
    ] {
        let source = probe_source(kind, text);
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}");
        let current = result.unwrap();
        let ability = &current.abilities[0];
        assert_eq!(ability.continuous_programs.len(), 1);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&current)).unwrap();
        let catalog = crate::build_catalog(vec![current], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

/// Operand of an immediate mana follow-up. The payment executor can only
/// apply a fixed change to the activating source.
fn mana_source_counter(operation: &ir::Operation) -> Option<(crate::CounterKind, i64)> {
    if let ir::Operation::RemoveCounters { removals } = operation {
        return mana_source_removal(removals);
    }
    let ir::Operation::PutCounters { placements } = operation else {
        return None;
    };
    let [placement] = placements.as_slice() else {
        return None;
    };
    if placement.selection.is_some()
        || !matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
    {
        return None;
    }
    let ir::Expr::Constant(amount) = placement.amount else {
        return None;
    };
    (amount > 0).then_some((vocabulary::resolved_counter(&placement.kind)?, amount))
}

/// "Remove a time counter from this land." A removal takes what is there
/// (rule 609.3).
fn mana_source_removal(removals: &[ir::CounterRemoval]) -> Option<(crate::CounterKind, i64)> {
    let [removal] = removals else {
        return None;
    };
    if removal.selection.is_some()
        || !matches!(removal.player, ir::PlayerRef::AbilityController)
        || !matches!(
            removal.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
    {
        return None;
    }
    let ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(amount @ 1..))) =
        removal.amount
    else {
        return None;
    };
    let kind = removal.kind.as_ref()?;
    Some((vocabulary::resolved_counter(kind)?, -amount))
}

pub(super) fn note(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if matches!(
        operation,
        ir::Operation::Note(ir::NoteKind::ManaSpent { amount: false })
    ) && scope.resolution == super::bindings::Resolution::Activated
        && scope.whole_step
        && scope.final_step
        && !scope.notes_paid_mana_kind
        && scope.bindings.has_source()
        && !scope.bindings.announces()
    {
        scope.notes_paid_mana_kind = true;
        Ok(())
    } else {
        Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("note of more than one paid mana kind"),
        ))
    }
}

#[cfg(test)]
#[test]
fn targeted_counter_mana_binds_only_the_first_activation_component() {
    let restriction: ir::ManaUse = serde_json::from_value(serde_json::json!({
        "Not":{"CastSpell":{"args":{"args":"Artifact","kind":"CardType"},"kind":"Not"}}
    }))
    .unwrap();
    let production = |component| ir::ManaProduction::Repeat {
        amount: ir::Expr::PaidCountersRemoved {
            payment: ir::PaymentRef::Activation,
            component: vec![component],
        },
        production: Box::new(ir::ManaProduction::Amount {
            amount: ir::Expr::Constant(1),
            color: ir::ManaColor::Colorless,
        }),
        choice: ir::ManaChoiceTiming::Once,
    };
    let player = ir::PlayerSet::One(ir::PlayerRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    });
    for (component, accepted) in [(0, true), (1, false)] {
        let mana = production(component);
        let operation = ir::Operation::AddMana {
            players: player.clone(),
            mana: mana.clone(),
            restriction: Some(restriction.clone()),
        };
        let mut scope = Scope {
            resolution: super::bindings::Resolution::Activated,
            extent: super::bindings::Extent::Step,
            ..Scope::default()
        };
        let result = lower_addition(&mut Lowering::default(), &mut scope, &operation);
        assert_eq!(result.is_ok(), accepted);
        assert_eq!(scope.counter_mana_conversion.is_some(), accepted);
    }
}
