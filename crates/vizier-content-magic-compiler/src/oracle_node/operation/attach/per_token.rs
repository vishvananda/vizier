//! Rule 701.3. Each resulting object gets a separate, optional Equipment choice.
use super::{
    ActionKind, Lowered, Lowering, Scope, apply, controls_candidates, each_player_choice, ir,
    object_set, objects, players,
};
use oracle_ir_grammar::model::mtg_types::SubType;
use vizier_rules::{IterationAuthority, Operation, ValueType};

fn controlled_equipment(candidate: &ir::ObjectSet) -> bool {
    matches!(candidate, ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    } if parts.len() == 2
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::Subtype(SubType::Equipment)))
        && controls_candidates(candidate, &ir::PlayerRef::AbilityController))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::AttachEach {
        actor: ir::PlayerSet::One(actor @ ir::PlayerRef::AbilityController),
        attachments,
        count: Some(ir::Count::UpTo(ir::Expr::Constant(1))),
        hosts: ir::Recipients::Objects(hosts @ ir::ObjectSet::Created(_)),
        each_host: true,
    } = operation
    else {
        return None;
    };
    if !controlled_equipment(attachments)
        || !scope.final_step
        || scope.resolution != super::Resolution::Spell
        || scope.optional_resolution
        || scope.payment.is_some()
        || !scope.selections.is_empty()
        || scope.loop_player.is_some()
        || each_player_choice::holds_joint_choice(scope)
    {
        return None;
    }
    Some(emit(lowering, scope, actor, attachments, hosts))
}

fn emit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerRef,
    attachments: &ir::ObjectSet,
    hosts: &ir::ObjectSet,
) -> Lowered<()> {
    let chooser = lowering.field("actor", |cx| players::lower_player(cx, scope, actor))?;
    // A creation receipt names the actual tokens, including replacement changes.
    let (collection, maximum) = lowering.field("hosts", |cx| object_set(cx, scope, hosts))?;
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let candidates = lowering.field("attachments", |cx| object_set(cx, scope, attachments));
    let (candidates, _) = match candidates {
        Ok(value) => value,
        Err(reason) => {
            let _ = scope.emitter.close_block();
            return Err(reason);
        }
    };
    let target = objects::as_target(scope, item);
    // An Equipment may move between tokens. Read the battlefield and
    // capture a fresh set, possibly empty, on every visit.
    let chosen = crate::oracle_node::choose::select(scope, chooser, candidates, 1, false);
    apply(scope, ActionKind::AttachObjects, vec![chosen, target], 1);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}
