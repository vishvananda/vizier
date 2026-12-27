//! A cost that opens every mode of the announced mode choice: entwine
//! (rule 702.42a) and an optional additional cost that reads the same.
use oracle_ir_grammar::model::ir;
use vizier_rules::ActionKind;

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, CastingForm, NodeAbility, NodeBody, NodeMode};
use super::group::{GroupKind, NodeGroup, NodePart};
use crate::EntwineCostSpec;

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    keyword: &str,
    cost: &ir::Cost,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    let refuse = |lowering: &mut Lowering| {
        let gap = NodeCapability::Engine("an entwine that does more than open every mode");
        lowering.refuse("Ability", ability, gap)
    };
    if keyword != "Entwine" {
        return Err(refuse(lowering));
    }
    if !all_modes_when_paid(paid, unpaid, Paid::Every) {
        return Err(refuse(lowering));
    }
    let (mana_cost, additional_costs) = super::mechanic_cast::nonmana_cost::lower(lowering, cost)?;
    if !matches!(
        additional_costs.as_slice(),
        [] | [crate::AdditionalCostSpec::Sacrifice(_)
            | crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificePermanents { .. }
            )]
    ) {
        return Err(refuse(lowering));
    }
    let mut spell = every_mode(lowering, ability, unpaid)?;
    if let Some(modes) = &mut spell.modes {
        modes.entwine = Some(EntwineCostSpec {
            mana_cost,
            additional_costs,
        });
    }
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Entwine",
        listed: false,
        declaration: None,
        parts: vec![NodePart::new(
            NodeAbility::Spell(spell),
            "modal.entwine",
            "modal.entwine",
        )],
        catalog: None,
    })))
}

/// "You may [pay]. Choose one. If you paid, choose both instead." The caster
/// elects the payment by the choice of every mode, as with entwine
/// (rules 601.2b and 700.2).
pub(super) fn optional_both(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    cost: EntwineCostSpec,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeAbility> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("mode choice that depends on a casting branch"),
        )
    };
    // The catalog admits one component beside the mana of this cost.
    if !all_modes_when_paid(paid, unpaid, Paid::Every) || cost.additional_costs.len() > 1 {
        return Err(refuse(lowering));
    }
    let mut spell = every_mode(lowering, ability, unpaid)?;
    if let Some(modes) = &mut spell.modes {
        modes.entwine = Some(cost);
    }
    Ok(NodeAbility::Spell(spell))
}

/// "Choose one. If this spell was cast using teamwork, choose both instead."
/// The caster elects teamwork by the choice of both modes (rules 601.2b and
/// 700.2).
pub(super) fn teamwork_both(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeBody> {
    let mut spell = if all_modes_when_paid(paid, unpaid, Paid::Every) {
        every_mode(lowering, ability, unpaid)?
    } else {
        return Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("mode choice that depends on a casting branch"),
        ));
    };
    match &mut spell.modes {
        Some(modes) if (modes.minimum, modes.maximum) == (1, 2) => {
            modes.casting_form = Some(CastingForm::Branch(crate::CastingBranchSpec::TeamworkBoth));
        }
        Some(_) | None => {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("teamwork that opens more than two modes"),
            ));
        }
    }
    Ok(spell)
}

/// "Choose one. If this spell was kicked, choose any number instead." The
/// caster elects the kicker by the number of modes (rules 601.2b, 601.4 and
/// 700.2).
pub(super) fn kicker_modes(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    paid: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeBody> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("mode choice that depends on a casting branch"),
        )
    };
    if !all_modes_when_paid(paid, unpaid, Paid::AnyNumber) {
        return Err(refuse(lowering));
    }
    let mut spell = every_mode(lowering, ability, unpaid)?;
    match &mut spell.modes {
        Some(modes) if (modes.minimum, modes.maximum >= 2) == (1, true) => {
            modes.minimum = 0;
            modes.casting_form = Some(CastingForm::Branch(crate::CastingBranchSpec::KickerModes));
        }
        Some(_) | None => return Err(refuse(lowering)),
    }
    Ok(spell)
}

/// The number of modes that the paid reading takes.
#[derive(Clone, Copy)]
enum Paid {
    /// Exactly every mode.
    Every,
    /// None, some or every mode.
    AnyNumber,
}

/// Whether the two readings differ only in how many modes the paid one takes.
fn all_modes_when_paid(paid: &ir::Ability, unpaid: &ir::Ability, takes: Paid) -> bool {
    let (
        ir::Ability::Spell { announcement, body },
        ir::Ability::Spell {
            announcement: paid_announcement,
            body: paid_body,
        },
    ) = (unpaid, paid)
    else {
        return false;
    };
    let Some(original) = announcement.modes.as_ref() else {
        return false;
    };
    let Some(paid_modes) = paid_announcement.modes.as_ref() else {
        return false;
    };
    let Ok(all) = i64::try_from(original.options.len()) else {
        return false;
    };
    let least = match takes {
        Paid::Every => all,
        Paid::AnyNumber => 0,
    };
    if original.rules.repetition != ir::ModeRepetition::OnceEach
        || original.rules.surcharge.is_some()
        || !matches!(paid_modes.count, ir::ModeCount { minimum: ir::Expr::Constant(min), maximum: ir::Expr::Constant(max) } if min == least && max == all)
        || !body.instructions.is_empty()
        || !paid_body.instructions.is_empty()
    {
        return false;
    }
    let mut paid_shape = paid_announcement.clone();
    paid_shape.modes.as_mut().expect("checked modes").count = original.count.clone();
    matches!(
        (serde_json::to_vec(&paid_shape), serde_json::to_vec(announcement)),
        (Ok(paid_bytes), Ok(unpaid_bytes)) if paid_bytes == unpaid_bytes
    )
}

/// The spell whose maximum is every mode. The caller states what a choice of
/// every mode costs.
fn every_mode(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    unpaid: &ir::Ability,
) -> Lowered<NodeBody> {
    let refuse = |lowering: &mut Lowering| {
        let gap = NodeCapability::Engine("an entwine that does more than open every mode");
        lowering.refuse("Ability", ability, gap)
    };
    let NodeAbility::Spell(mut spell) = frame::lower_ability(lowering, unpaid)? else {
        return Err(refuse(lowering));
    };
    // Each of these asks no decision, or one that the evaluation of a mode
    // resumes: it keeps the mode position for recipient-root reconstruction.
    // Other keyword actions have an owner outside that evaluation.
    if spell.keyword_actions.iter().any(|action| {
        !matches!(
            *action,
            "Detain"
                | "Double"
                | "Fight"
                | "Goad"
                | "Heal"
                | "Investigate"
                | "Mill"
                | "Proliferate"
                | "Regenerate"
                | "Scry"
                | "Surveil"
                | "Transform"
        )
    }) {
        return Err(refuse(lowering));
    }
    // Modes that run together keep a created trigger only when none of them
    // does anything that it could miss.
    let creation_only = spell.modes.as_ref().is_some_and(|modes| {
        modes
            .modes
            .iter()
            .all(|mode| frame::creates_only(&mode.program))
    });
    if spell
        .scheduled
        .as_ref()
        .is_some_and(|part| !(part.is_created_watch() && creation_only))
    {
        return Err(refuse(lowering));
    }
    let Some(modes) = &mut spell.modes else {
        return Err(refuse(lowering));
    };
    let Ok(maximum) = u16::try_from(modes.modes.len()) else {
        return Err(refuse(lowering));
    };
    if modes.minimum != modes.maximum
        || modes.maximum >= maximum
        || modes.allow_repetition
        || modes.modes.iter().any(|mode| mode.object_choice.is_some())
        || modes.modes.iter().any(one_mode_only)
    {
        return Err(refuse(lowering));
    }
    modes.maximum = maximum;
    Ok(spell)
}

/// Whether a mode can be chosen only alone: its continuation or its X serves
/// one selected mode.
fn one_mode_only(mode: &NodeMode) -> bool {
    mode.program.required_capabilities.iter().any(|capability| {
        matches!(
            capability,
            vizier_rules::Capability::CoreAction(
                ActionKind::InspectLibraryTop
                    | ActionKind::RevealHandDiscardByChooser
                    | ActionKind::RevealHandSpellDiscardByChooser
            )
        )
    }) || mode
        .targets
        .iter()
        .any(|target| target.count_binding == crate::TargetCountBinding::ExactlyChosenX)
}
