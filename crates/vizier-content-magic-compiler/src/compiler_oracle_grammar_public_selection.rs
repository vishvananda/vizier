//! Bind each public choice result and lower effects that read that binding.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::public_object_selection::{
    ChoiceActor, Destination, Filter, SelectedEffect, Selection, TargetedPrefix,
};

use crate::{AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerStep};

use super::{
    Lowered, Source, color, spell_program, target_move, trigger_alternatives::SourceEvent,
};

#[path = "compiler_oracle_grammar_public_choice_events.rs"]
mod events;

pub(super) fn triggered(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    let actor = events::actor(event);
    let (actor, effect) = match resolution(&body.instructions, actor) {
        Some(effect) => (actor, effect),
        None if actor == ChoiceActor::DefendingPlayer => (
            ChoiceActor::Controller,
            resolution(&body.instructions, ChoiceActor::Controller)?,
        ),
        None => return None,
    };
    let mechanic = match &effect {
        EffectSpec::PublicObjectChoice {
            effect: SelectedEffect::SetTapped(_),
            ..
        } => "trigger.public_object_tap_state",
        _ => "trigger.public_object_move",
    };
    let ast = match actor {
        ChoiceActor::Controller => controller_trigger(event, effect)?,
        ChoiceActor::ActivePlayer
        | ChoiceActor::SpellCaster
        | ChoiceActor::DefendingPlayer
        | ChoiceActor::BattlefieldEntryActor => events::trigger(actor, effect)?,
    };
    Some((ast, mechanic, mechanic))
}

fn controller_trigger(event: &ir::EventSpec, effect: EffectSpec) -> Option<AbilityAst> {
    if let ir::EventSpec::Turn {
        point: ir::TurnPoint::UpkeepBegins,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
    } = event
    {
        return Some(crate::ability_spec::trigger_ast(
            crate::ability_spec::step_trigger_spec(
                TriggerStep::Upkeep,
                TriggerControllerScope::SourceController,
                SourceTapCondition::Any,
            ),
            vec![effect],
        ));
    }
    let event = SourceEvent::classify(event)?;
    Some(if let Some((from, to)) = event.zones() {
        crate::compiler_triggers::source_zone_change_effect_ast(from, to, effect)
    } else {
        crate::compiler_ordered_zones::source_attack(effect)
    })
}

pub(super) fn spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    let [
        ir::Instruction::Effect {
            operation: primary @ (ir::Operation::Counter { .. } | ir::Operation::Move { .. }),
            ..
        },
        rest @ ..,
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (AbilityAst::SpellEffects(mut spell), _, _) =
        (if matches!(primary, ir::Operation::Move { .. }) {
            target_move::battlefield_owner_hand(announcement, primary)?
        } else {
            super::spell(announcement, primary, reminder, source)?
        })
    else {
        return None;
    };
    let [primary] = spell.effects.as_slice() else {
        return None;
    };
    if spell.targets.len() != 1 {
        return None;
    }
    let (syntax, mechanic) = match crate::compiler_public_object_move::targeted_prefix(primary)? {
        TargetedPrefix::Counter => (
            "spell.counter_then_public_choice",
            "stack.counter_then_public_choice",
        ),
        TargetedPrefix::ReturnToOwnerHand => (
            "spell.return_then_public_choice",
            "zone.return_then_public_choice",
        ),
    };
    spell
        .effects
        .push(resolution(rest, ChoiceActor::Controller)?);
    Some((AbilityAst::SpellEffects(spell), syntax, mechanic))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !super::unannounced(announcement)
        || !super::activation_costs::unrestricted_activation(limits)
    {
        return None;
    }
    let effect = resolution(&body.instructions, ChoiceActor::Controller)?;
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        "activated.public_object_choice",
        "activated.public_object_choice",
    ))
}

fn resolution(instructions: &[ir::Instruction], actor: ChoiceActor) -> Option<EffectSpec> {
    let (instructions, may) = if let [
        ir::Instruction::Optional {
            body,
            decider: ir::PlayerRef::AbilityController,
        },
    ] = instructions
    {
        (body.instructions.as_slice(), true)
    } else {
        (instructions, false)
    };
    let mut binding = None;
    let mut consumer = None;
    for instruction in instructions {
        let ir::Instruction::Effect { operation, result } = instruction else {
            return None;
        };
        match operation {
            ir::Operation::ChooseObjects { .. } if binding.is_none() => {
                binding = Some((result, choose(operation, actor)?));
            }
            ir::Operation::Move { .. } | ir::Operation::SetTapped { .. } if consumer.is_none() => {
                let (objects, effect) = selected_effect(operation)?;
                let (chosen, _) = binding.as_ref()?;
                if objects.0 != chosen.0 {
                    return None;
                }
                consumer = Some(effect);
            }
            _ => return None,
        }
    }
    let (_, mut selection) = binding?;
    if may {
        // A single required choice and its sole consumer can use one
        // zero-or-one prompt. A declined multi-object choice is different.
        if actor != ChoiceActor::Controller || selection.count != 1 || !selection.required {
            return None;
        }
        selection.required = false;
    }
    Some(EffectSpec::PublicObjectChoice {
        actor,
        selection,
        effect: consumer?,
    })
}

fn selected_effect(operation: &ir::Operation) -> Option<(&ir::ResultId, SelectedEffect)> {
    if let ir::Operation::SetTapped {
        objects: ir::ObjectSet::Selected(objects),
        tapped,
    } = operation
    {
        Some((objects, SelectedEffect::SetTapped(*tapped)))
    } else {
        let (objects, destination) = move_objects(operation)?;
        Some((objects, SelectedEffect::Move(destination)))
    }
}

fn choose(operation: &ir::Operation, actor: ChoiceActor) -> Option<Selection> {
    use ir::{Count, EventZone, Expr, ObjectKind, ObjectSet, Operation, ZoneScope};
    let Operation::ChooseObjects {
        player,
        objects:
            ObjectSet::Zone {
                kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
                filter,
            },
        count,
        constraints,
    } = operation
    else {
        return None;
    };
    if !constraints.is_empty() || !events::matches_player(actor, player) {
        return None;
    }
    let (count, required) = match count {
        Count::AsManyAsCan(Expr::Constant(count)) => (*count, true),
        Count::UpTo(Expr::Constant(count)) => (*count, false),
        _ => return None,
    };
    let count = spell_program::bounded_count(count)?;
    let mut filters = Vec::new();
    collect_filters(filter, actor, &mut filters)?;
    Some(Selection {
        count,
        required,
        filters,
    })
}

fn collect_filters(
    filter: &ir::ObjectFilter,
    actor: ChoiceActor,
    filters: &mut Vec<Filter>,
) -> Option<()> {
    use ir::{ObjectFilter as F, ObjectRef, PlayerSet};
    let term = match filter {
        F::Any => return Some(()),
        F::AllOf(terms) => {
            for term in terms {
                collect_filters(term, actor, filters)?;
            }
            return Some(());
        }
        F::ControlledBy(PlayerSet::One(player)) if events::matches_player(actor, player) => {
            Filter::ControlledByChooser
        }
        F::CardType(kind) => Filter::CardType(target_move::permanent_type(kind)?),
        F::Tapped => Filter::Tapped(true),
        F::Color(_) | F::AnyOf(_) => Filter::Color(colors(filter)?),
        F::Not(term) => match term.as_ref() {
            F::SameObject(ObjectRef::Source) => Filter::OtherThanSource,
            F::CardType(kind) => Filter::NonCardType(target_move::permanent_type(kind)?),
            F::Token => Filter::Nontoken,
            F::Tapped => Filter::Tapped(false),
            _ => return None,
        },
        _ => return None,
    };
    if !filters.contains(&term) {
        filters.push(term);
    }
    (filters.len() <= 8).then_some(())
}

fn colors(filter: &ir::ObjectFilter) -> Option<vizier_content_magic::ColorSet> {
    use ir::ObjectFilter as F;
    let terms = match filter {
        F::AnyOf(terms) if !terms.is_empty() => terms.as_slice(),
        F::Color(_) => std::slice::from_ref(filter),
        _ => return None,
    };
    let mut bits = 0;
    for term in terms {
        let F::Color(oracle_color) = term else {
            return None;
        };
        let color = color(oracle_color)?;
        if color == crate::ManaColor::Colorless && terms.len() > 1 {
            return None;
        }
        bits |= color.runtime_bit();
    }
    vizier_content_magic::ColorSet::from_bits(bits).ok()
}

fn move_objects(operation: &ir::Operation) -> Option<(&ir::ResultId, Destination)> {
    use ir::MovementDestination;
    let ir::Operation::Move {
        objects: ir::ObjectSet::Selected(result),
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty() {
        return None;
    }
    let destination = match destination {
        MovementDestination::OwnersHand(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            Destination::OwnersHand
        }
        MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => Destination::Exile,
        _ => return None,
    };
    Some((result, destination))
}
