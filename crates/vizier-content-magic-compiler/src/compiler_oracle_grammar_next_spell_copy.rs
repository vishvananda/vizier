//! Lower a one-shot cast registration whose payload copies the observed spell.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    DelayedObjectEvent, EffectDuration, EffectRecipient, EffectSpec, SpellCopySpec,
    TargetSpecPredicate, TriggerControllerScope, ability_spec,
};

pub(super) fn lower(announcement: &ir::Announcement, body: &ir::Program) -> Option<super::Lowered> {
    use ir::{ObjectFilter, ObjectRef, Operation, PlayerRef, PlayerSet};
    if !super::unannounced(announcement) {
        return None;
    }
    let Operation::CreateTrigger {
        event,
        intervening_if: None,
        announcement,
        body,
        duration: ir::Duration::EndOfTurn,
        once: true,
    } = super::single_operation(body)?
    else {
        return None;
    };
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: PlayerSet::One(PlayerRef::AbilityController),
        spells: ObjectFilter::AnyOf(types),
    } = event.as_ref()
    else {
        return None;
    };
    if !super::unannounced(announcement)
        || !matches!(
            types.as_slice(),
            [
                ObjectFilter::CardType(CardType::Instant),
                ObjectFilter::CardType(CardType::Sorcery)
            ] | [
                ObjectFilter::CardType(CardType::Sorcery),
                ObjectFilter::CardType(CardType::Instant)
            ]
        )
    {
        return None;
    }
    let Operation::CopyOnStack {
        actor: PlayerSet::One(PlayerRef::AbilityController),
        object: ObjectRef::EventSubject,
        card: None,
        exceptions,
        times: ir::Expr::Constant(1),
        targets: ir::NewTargets::May,
    } = super::single_operation(body)?
    else {
        return None;
    };
    if !exceptions.is_empty() {
        return None;
    }
    Some((
        ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::CreateDelayedZoneChangeTrigger {
                event: DelayedObjectEvent::SpellCast {
                    controller_scope: TriggerControllerScope::SourceController,
                    object_filter: Box::new(TargetSpecPredicate::SpellCardTypes(vec![
                        "Instant".into(),
                        "Sorcery".into(),
                    ])),
                },
                subject: EffectRecipient::Source,
                effect: Box::new(EffectSpec::CopyTargetSpell(SpellCopySpec::SourceOnce)),
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.copy_next_instant_or_sorcery_this_turn",
        "spell.copy_next_instant_or_sorcery_this_turn",
    ))
}
