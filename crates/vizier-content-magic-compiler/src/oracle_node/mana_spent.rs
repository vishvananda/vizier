//! "When you spend this mana to cast a spell, ...". The mana carries a rider,
//! and the ability that waits for the spell is a linked ability of the mana
//! ability (CR 603.2). The engine observes each spell that the mana pays for.
use oracle_ir_grammar::model::ir;

use crate::ManaSpendRestrictionSpec as Restriction;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::frame;
use crate::oracle_node::{NodeAbility, group};

/// Lower the printed body as the linked ability, and give the rider that the
/// mana carries.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    restriction: &ir::ManaUse,
) -> Lowered<Restriction> {
    let refuse = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    let ir::ManaUse::WhenSpent {
        spells,
        abilities: false,
        this_turn: false,
        body,
    } = restriction
    else {
        return Err(refuse(
            lowering,
            "a spending trigger that also watches abilities or one turn",
        ));
    };
    let ir::Operand::Program(body) = body.as_ref() else {
        return Err(refuse(lowering, "a spending trigger without a program"));
    };
    if scope.scheduled.is_some() {
        return Err(refuse(lowering, "second linked payload"));
    }
    let printed = ir::Ability::Triggered {
        event: ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            spells: spells.clone(),
        },
        intervening_if: None,
        limits: ir::TriggerLimits::default(),
        announcement: ir::Announcement {
            targets: Vec::new(),
            modes: None,
        },
        body: body.clone(),
        resolution_exception: None,
    };
    // The linked ability is not an ability of the permanent, so the zones of
    // the mana ability do not restrict what it observes.
    let zones = lowering.zones.take();
    let outer = std::mem::replace(&mut lowering.created_ability, true);
    let lowered = frame::lower_ability(lowering, &printed);
    lowering.created_ability = outer;
    lowering.zones = zones;
    let NodeAbility::Triggered(watcher) = lowered? else {
        return Err(refuse(lowering, "a spending trigger body ability"));
    };
    scope.scheduled = Some(Box::new(group::part(
        NodeAbility::Triggered(watcher),
        group::PartRole::CreatedWatch(vizier_content_magic::MANA_SPENT_LINK_ROLE),
    )));
    super::restriction::spend_trigger().ok_or_else(|| refuse(lowering, "a spending trigger rider"))
}
