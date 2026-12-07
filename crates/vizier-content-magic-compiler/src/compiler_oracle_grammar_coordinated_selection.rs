//! All-player tapping, then bounded land choices from the actual tap batch.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use super::{Lowered, unannounced, unrestricted_activation};
use ir::{
    Count, Expr, Instruction, ObjectFilter as Filter, ObjectSet, Operation, PlayerRef, PlayerSet,
};

pub(crate) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unrestricted_activation(limits) || !unannounced(announcement) {
        return None;
    }
    let [
        ir::CostPart::Sacrifice {
            choose: Some(Count::Exactly(Expr::Constant(1))),
            objects,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !matches!(battlefield(objects)?, Filter::Subtype(SubType::Orc)) {
        return None;
    }
    let [
        tap,
        lands,
        Instruction::Effect {
            operation:
                Operation::Destroy {
                    objects,
                    regeneration: true,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    taps(tap)?;
    let chosen = chooses_lands(lands)?;
    let Filter::AllOf(filters) = battlefield(objects)? else {
        return None;
    };
    let [Filter::Subtype(SubType::Plains), Filter::InSet(unchosen)] = filters.as_slice() else {
        return None;
    };
    if !matches!(unchosen.as_ref(), ObjectSet::Unselected(result) if result.0 == chosen.0) {
        return None;
    }
    let (activation, additional) = super::fixed_additional_cost(cost, limits)?;
    Some(crate::compiler_coordinated_land_selection::activated(
        activation,
        vec![additional],
    ))
}

fn taps(instruction: &Instruction) -> Option<()> {
    let (binding, body) = all_players(instruction)?;
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::Bound(chooser),
                    objects,
                    count: Count::AnyNumber,
                    constraints,
                },
            result,
        },
        Instruction::Effect {
            operation:
                Operation::SetTapped {
                    objects: ObjectSet::Selected(selection),
                    tapped: true,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let Filter::AllOf(filters) = battlefield(objects)? else {
        return None;
    };
    let [
        Filter::CardType(CardType::Creature),
        Filter::Color(color),
        Filter::ControlledBy(PlayerSet::One(PlayerRef::Bound(controller))),
        Filter::Not(tapped),
    ] = filters.as_slice()
    else {
        return None;
    };
    (chooser.0 == binding.0
        && controller.0 == binding.0
        && constraints.is_empty()
        && super::super::color(color)? == crate::ManaColor::White
        && matches!(tapped.as_ref(), Filter::Tapped)
        && result.0 == selection.0)
        .then_some(())
}

fn chooses_lands(instruction: &Instruction) -> Option<&ir::ResultId> {
    let (binding, body) = all_players(instruction)?;
    let [
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::Bound(chooser),
                    objects,
                    count: Count::UpTo(Expr::Multiply(ratio, tapped)),
                    constraints,
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (chooser.0 == binding.0
        && constraints.is_empty()
        && matches!(battlefield(objects)?, Filter::Subtype(SubType::Plains))
        && matches!(ratio.as_ref(), Expr::Constant(2))
        && matches!(tapped.as_ref(), Expr::Earlier {
            what: ir::EarlierObjects::Tapped,
            measure: ir::ObjectMeasure::Count,
            result: None,
            filter: None,
            by: Some(PlayerRef::Bound(actor)),
        } if actor.0 == binding.0))
    .then_some(result)
}

fn all_players(instruction: &Instruction) -> Option<(&ir::LoopBinding, &ir::Program)> {
    let Instruction::ForEachPlayer {
        players: PlayerSet::All,
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    Some((binding, body))
}

fn battlefield(objects: &ObjectSet) -> Option<&Filter> {
    let ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return None;
    };
    Some(filter)
}
