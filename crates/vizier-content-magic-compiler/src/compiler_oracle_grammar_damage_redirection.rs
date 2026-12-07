//! Bind the original damage recipient, source filter, and new recipient separately.

use oracle_ir_grammar::model::ir;

use crate::{
    DamageReplacementAmount, DamageReplacementOutcome, DamageSourceSpec, EffectDuration,
    EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, TargetSpecControllerRelation,
    TargetSpecPredicate,
};

use super::{
    Shield, controller_damage, damage_replacement, has_creature_filter, single_announced_target,
    single_target, target_domain, unannounced,
};

pub(super) fn shield(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
    creature_host: bool,
) -> Option<Shield> {
    use ir::{DamageKind, DamageRecipients, ObjectFilter, ObjectKind, ObjectRef, ObjectSet};
    let (
        event,
        limit,
        ir::EventChange::RedirectDamage {
            recipients: destination,
            amount: ir::DamageRedirectAmount::All,
        },
    ) = damage_replacement(operation)?
    else {
        return None;
    };
    match (
        limit,
        &event.kind,
        &event.source_kind,
        &event.sources,
        destination,
    ) {
        (
            ir::ReplacementLimit::TotalDamage(ir::Expr::Constant(1)),
            DamageKind::Any,
            ObjectKind::Any,
            ObjectFilter::Any,
            ir::Recipients::Targets(ir::TargetSlot(0)),
        ) if creature_host
            && matches!(&event.recipients, DamageRecipients::Objects(ObjectFilter::SameObject(host))
                if super::super::attached_effects::resolution_host(host)) =>
        {
            let target = single_announced_target(announcement)?;
            if !matches!(target.kind, ir::TargetKind::DamageRecipient)
                || !matches!(target.filter, ObjectFilter::Any)
                || target.players.is_some()
            {
                return None;
            }
            Some(Shield {
                effect: EffectSpec::Primitive(EffectPrimitive::ReplaceDamage {
                    amount: DamageReplacementAmount::Next(NumberExpr::Constant(1)),
                    recipient: EffectRecipient::AttachedObject,
                    source: DamageSourceSpec::Any,
                    outcome: DamageReplacementOutcome::RedirectToTarget,
                }),
                target: Some(TargetSpecPredicate::Any),
                spell_presentation: None,
                activation_syntax: "activated.attached_damage_redirection_to_target",
                mechanic: "damage.redirection.attached_damage_to_any_target",
                duration: None,
            })
        }
        (
            ir::ReplacementLimit::UntilExpired,
            kind,
            ObjectKind::Permanent,
            sources,
            ir::Recipients::Objects(ObjectSet::One(ObjectRef::Source)),
        ) if controller_damage(event) => redirect_to_source(announcement, kind, sources),
        _ => None,
    }
}

fn redirect_to_source(
    announcement: &ir::Announcement,
    kind: &ir::DamageKind,
    sources: &ir::ObjectFilter,
) -> Option<Shield> {
    use ir::{DamageKind, ObjectFilter as Filter, ObjectRef};
    let (source, target, activation_syntax, mechanic) = match (kind, sources) {
        (
            DamageKind::Any,
            Filter::SameObject(ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            }),
        ) => {
            let target = single_target(announcement)?;
            if !target_domain(
                target,
                &ir::ObjectKind::Permanent,
                ir::EventZone::Battlefield,
            ) || !has_creature_filter(&target.filter, |filter| {
                matches!(filter, Filter::Attacking)
            }) {
                return None;
            }
            let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                Vec::new(),
                TargetSpecControllerRelation::Any,
            );
            let TargetSpecPredicate::PermanentCharacteristics { attacking, .. } = &mut predicate
            else {
                return None;
            };
            *attacking = Some(true);
            (
                DamageSourceSpec::Target,
                Some(predicate),
                "activated.target_attacking_damage_redirection",
                "damage.redirection.target_attacking_to_source",
            )
        }
        (DamageKind::Combat, filter)
            if unannounced(announcement)
                && has_creature_filter(filter, |filter| {
                    matches!(filter, Filter::State(ir::ObjectState::Unblocked))
                }) =>
        {
            (
                DamageSourceSpec::UnblockedCombatCreatures,
                None,
                "activated.unblocked_combat_damage_redirection",
                "damage.redirection.unblocked_combat_to_source",
            )
        }
        _ => return None,
    };
    Some(Shield {
        effect: EffectSpec::Primitive(EffectPrimitive::ReplaceDamage {
            amount: DamageReplacementAmount::All,
            recipient: EffectRecipient::AbilityController,
            source,
            outcome: DamageReplacementOutcome::RedirectToSource,
        }),
        target,
        spell_presentation: None,
        activation_syntax,
        mechanic,
        duration: Some(EffectDuration::UntilEndOfTurn),
    })
}
