//! "This effect doesn't remove ..." (rules 702.16n and 702.16p): the
//! protection is the usual contribution of its quality, and one contribution
//! beside it names the attachments that it leaves in place.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::SubType};
use vizier_content_magic::{KeptAttachments, ManaColor};
use vizier_rules::{ContributionKind, Operation, ProgramKind};

use super::super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::super::group::{self, NodePart, PartRole};
use super::super::super::{NodeAbility, keyword};
use crate::StaticPermanentSelector;
use crate::oracle_node::emit::Emitter;

/// Whether `change` gives a protection with an exception.
pub(super) fn excepts(change: &ir::Change) -> bool {
    matches!(
        change,
        ir::Change::GrantAbility(granted)
            if matches!(granted.as_ref(), ir::Ability::ProtectionExcept { .. })
    )
}

/// The protection parts of one excepting grant, and the part that names what
/// stays.
pub(super) fn parts(
    lowering: &mut Lowering,
    selector: &StaticPermanentSelector,
    granted: &ir::Ability,
) -> Lowered<Vec<NodePart>> {
    let Some((from, kept)) = exception(granted) else {
        return Err(refuse(lowering, granted));
    };
    let mut parts = quality(lowering, selector, granted, from)?;
    let mut emitter = Emitter::default();
    let code = emitter.constant(kept.code());
    emitter.push(Operation::EmitContribution {
        kind: ContributionKind::ProtectionKeepsAttachments,
        inputs: vec![code],
    });
    let node = super::super::selected_contribution(
        selector.clone(),
        emitter.finish(ProgramKind::ContinuousContribution),
        Vec::new(),
        false,
    );
    parts.push(group::part(NodeAbility::Static(node), PartRole::Printed));
    Ok(parts)
}

fn refuse(lowering: &mut Lowering, granted: &ir::Ability) -> super::super::super::context::Refused {
    lowering.refuse(
        "Ability",
        granted,
        NodeCapability::Slot("protection exemption"),
    )
}

/// The quality and the attachments that stay.
fn exception(granted: &ir::Ability) -> Option<(&ir::Operand, KeptAttachments)> {
    let ir::Ability::ProtectionExcept { from, keeps } = granted else {
        return None;
    };
    if matches!(keeps, ir::ObjectSet::One(ir::ObjectRef::Source)) {
        return Some((from, KeptAttachments::GrantingAura));
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = keeps
    else {
        return None;
    };
    if matches!(filter, ir::ObjectFilter::Subtype(SubType::Aura)) {
        return Some((from, KeptAttachments::Auras));
    }
    let ir::ObjectFilter::AllOf(filters) = filter else {
        return None;
    };
    let [
        ir::ObjectFilter::AnyOf(kinds),
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
    ] = filters.as_slice()
    else {
        return None;
    };
    matches!(
        kinds.as_slice(),
        [
            ir::ObjectFilter::Subtype(SubType::Aura),
            ir::ObjectFilter::Subtype(SubType::Equipment),
        ]
    )
    .then_some((from, KeptAttachments::ControllersAurasAndEquipment))
}

fn quality(
    lowering: &mut Lowering,
    selector: &StaticPermanentSelector,
    granted: &ir::Ability,
    from: &ir::Operand,
) -> Lowered<Vec<NodePart>> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = from
    else {
        return Err(refuse(lowering, granted));
    };
    if family != "Protectable" {
        return Err(refuse(lowering, granted));
    }
    let filter = match (form.as_str(), operands.as_slice()) {
        ("FromTypes", [ir::Operand::Filter(filter)]) => filter.clone(),
        (
            "FromColor",
            [
                ir::Operand::Term {
                    family,
                    form,
                    operands,
                },
            ],
        ) if family == "ProtectableColor" => match (form.as_str(), operands.as_slice()) {
            ("TheChosenColor", []) => ir::ObjectFilter::Chosen(ir::ValueKind::Color),
            ("ColorsOfPermanents", [ir::Operand::Objects(objects)]) => {
                ir::ObjectFilter::SharesColorWithAny(Box::new(objects.clone()))
            }
            // Protection from each color is one protection from each
            // (rule 702.16h).
            ("AnyColor", []) => {
                return Ok([
                    ManaColor::White,
                    ManaColor::Blue,
                    ManaColor::Black,
                    ManaColor::Red,
                    ManaColor::Green,
                ]
                .into_iter()
                .map(|color| keyword::fixed_color_protection(color, Some(selector)))
                .collect());
            }
            _ => return Err(refuse(lowering, granted)),
        },
        _ => return Err(refuse(lowering, granted)),
    };
    let quality = ir::Protection::Objects {
        kind: ir::ObjectKind::Any,
        filter,
    };
    keyword::protection(lowering, &quality, Some(selector))
}
