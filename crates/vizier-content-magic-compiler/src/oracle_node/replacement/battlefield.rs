//! Battlefield damage replacements use the catalog's continuous restriction
//! program. Its source and recipient operands are evaluated at each event.
//! A change of the amount that the fixed operand lists cannot state is the
//! typed rule of `damage_rule`.
use oracle_ir_grammar::model::ir;
use vizier_rules::DamageChange;

use super::{
    Lowered, Lowering, NodeAbility, NodeCapability, damage_rule, modification, vocabulary,
};
use crate::{
    StaticDamageCardType, StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
    StaticDamageSource,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    // A program that the fixed lists state stays as it is.
    if let Some(node) = lowering.trial(|lowering| fixed(lowering, event, body)) {
        return Ok(node);
    }
    // The engine runs no program as damage is dealt, so the rule holds one
    // change of the amount and at most a change of the source's counters.
    if let [instruction] = body.instructions.as_slice()
        && let Some(inner) =
            modification(instruction).and_then(|change| damage_rule::raised_to_power(event, change))
    {
        return damage_rule::lower(lowering, inner, DamageChange::RaiseToSourcePower, None);
    }
    if let [instruction] = body.instructions.as_slice()
        && let Some(change) = modification(instruction).and_then(damage_rule::change)
    {
        return damage_rule::lower(lowering, event, change, None);
    }
    if let [first, second] = body.instructions.as_slice()
        && let Some(change) = modification(first).and_then(damage_rule::change)
        && matches!(change, DamageChange::PreventAll | DamageChange::Cancel)
        && let Some(counters) = damage_rule::counters(event, change, second)
    {
        return damage_rule::lower(lowering, event, change, Some(counters));
    }
    if let [first, rest @ ..] = body.instructions.as_slice()
        && !rest.is_empty()
    {
        let change = modification(first).and_then(damage_rule::change);
        if change == Some(DamageChange::PreventAll) {
            return super::event_body::prevented_damage(lowering, event, first, rest);
        }
        if change == Some(DamageChange::Cancel) {
            return super::event_body::cancelled_damage(lowering, event, rest);
        }
    }
    fixed(lowering, event, body)
}

/// The restriction of the fixed source, recipient and outcome operands.
fn fixed(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no replacement from outside the battlefield"),
        ));
    }
    let (source, recipient, condition, combined) = if let ir::ReplacementEvent::Damage(damage) =
        event
    {
        // This catalog restriction is defined over exactly the original permanent
        // or player recipient and each controlled source with odd mana value.
        if super::covers_each_damage(&damage.grouping)
            && matches!(damage.subject, ir::DamageSubject::Recipient)
            && lowering.guards.damage.is_none()
            && matches!(damage.kind, ir::DamageKind::Any)
            && matches!(damage.source_kind, ir::ObjectKind::Any)
            && super::super::filter::controlled_odd_mana_value(&damage.sources)
            && matches!(
                &damage.recipients,
                ir::DamageRecipients::ObjectsAndPlayers {
                    objects: ir::ObjectFilter::Any,
                    players: ir::PlayerSet::All
                }
            )
            && let [instruction] = body.instructions.as_slice()
            && let Some(ir::EventChange::SetAmount(amount)) = modification(instruction)
            && super::super::values::doubled_event_amount(amount)
        {
            let program = super::super::mechanic_cast::restriction(
                vizier_rules::RestrictionKind::DoubleDamageFromControlledOddManaSources,
                &[],
            );
            return Ok(NodeAbility::Static(super::super::NodeStatic {
                contribution: None,
                effects: Vec::new(),
                zones: None,
                program,
                grant: None,
                additional_costs: Vec::new(),
                event_body: None,
            }));
        }
        let (source, recipient, condition) = damage_operands(lowering, damage)?;
        (source, recipient, condition, false)
    } else if let ir::ReplacementEvent::Either(events) = event {
        let [
            ir::ReplacementEvent::Damage(first),
            ir::ReplacementEvent::Damage(second),
        ] = events.as_slice()
        else {
            return Err(lowering.refuse(
                "ReplacementEvent",
                event,
                NodeCapability::Engine("no static damage change of these alternative events"),
            ));
        };
        let (first_source, first_recipient, first_condition) = damage_operands(lowering, first)?;
        let (second_source, second_recipient, second_condition) =
            damage_operands(lowering, second)?;
        let to = |source: &StaticDamageSource, recipient| {
            matches!(source, StaticDamageSource::Any)
                && matches!(recipient, StaticDamageRecipient::AttachedObject)
        };
        let by = |source: &StaticDamageSource, recipient| {
            matches!(source, StaticDamageSource::AttachedObject)
                && matches!(recipient, StaticDamageRecipient::All)
        };
        if first_condition != second_condition
            || !((to(&first_source, first_recipient) && by(&second_source, second_recipient))
                || (by(&first_source, first_recipient) && to(&second_source, second_recipient)))
        {
            return Err(lowering.refuse(
                "ReplacementEvent",
                event,
                NodeCapability::Engine("no static damage change of these alternative events"),
            ));
        }
        (
            StaticDamageSource::Any,
            StaticDamageRecipient::AttachedObjectAndSource,
            first_condition,
            true,
        )
    } else {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no static damage change of this event"),
        ));
    };
    let [instruction] = body.instructions.as_slice() else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no body run as damage is replaced"),
        ));
    };
    let change = modification(instruction);
    let outcome = if matches!(
        change,
        Some(ir::EventChange::PreventDamage(ir::DamagePrevention::All))
    ) {
        StaticDamageOutcome::Prevent
    } else if matches!(change, Some(ir::EventChange::DamageAsInfect)) {
        StaticDamageOutcome::AsInfect
    } else if let Some(ir::EventChange::RedirectDamage {
        amount: ir::DamageRedirectAmount::All,
        recipients,
    }) = change
    {
        redirect(lowering, recipients).ok_or_else(|| {
            lowering.refuse(
                "Recipients",
                recipients,
                NodeCapability::Engine("no static redirection to this recipient"),
            )
        })?
    } else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no static damage change of this kind"),
        ));
    };
    if combined && !matches!(outcome, StaticDamageOutcome::Prevent) {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no alternative damage events but for prevention"),
        ));
    }
    if matches!(outcome, StaticDamageOutcome::Prevent)
        && matches!(recipient, StaticDamageRecipient::All)
        && !matches!(
            source,
            StaticDamageSource::AttachedObject | StaticDamageSource::CardTypes(_)
        )
    {
        return Err(lowering.refuse(
            "DamageEvent",
            event,
            NodeCapability::Engine("no static prevention for every recipient from this source"),
        ));
    }
    // Validate exactly the restriction that admission and the runtime decode.
    let program = crate::compiler_static_damage::program(&source, recipient, condition, outcome)
        .ok_or_else(|| {
            lowering.refuse(
                "DamageEvent",
                event,
                NodeCapability::Engine("no static damage rule with these operands"),
            )
        })?;
    if crate::decode_static_restriction(&program).is_err() {
        return Err(lowering.refuse(
            "DamageEvent",
            event,
            NodeCapability::Engine("no static damage rule with these operands"),
        ));
    }
    Ok(NodeAbility::Static(super::super::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

fn damage_operands(
    lowering: &mut Lowering,
    damage: &ir::DamageEvent,
) -> Lowered<(
    StaticDamageSource,
    StaticDamageRecipient,
    StaticDamageCondition,
)> {
    if !super::covers_each_damage(&damage.grouping)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
    {
        return Err(lowering.refuse(
            "DamageEvent",
            damage,
            NodeCapability::Engine("no damage rule for grouped damage"),
        ));
    }
    let condition = if matches!(damage.kind, ir::DamageKind::Any) {
        lowering
            .guards
            .damage
            .unwrap_or(StaticDamageCondition::Always)
    } else if matches!(damage.kind, ir::DamageKind::Combat) && lowering.guards.damage.is_none() {
        StaticDamageCondition::CombatOnly
    } else if matches!(damage.kind, ir::DamageKind::Combat)
        && lowering.guards.damage == Some(StaticDamageCondition::SourceUntapped)
    {
        StaticDamageCondition::SourceUntappedCombat
    } else {
        return Err(lowering.refuse(
            "DamageEvent",
            damage,
            NodeCapability::Engine("no static damage change limited to this damage kind"),
        ));
    };
    let source =
        damage_source(lowering, &damage.source_kind, &damage.sources).ok_or_else(|| {
            lowering.refuse(
                "ObjectFilter",
                &damage.sources,
                NodeCapability::Engine("no static damage change for this source"),
            )
        })?;
    let recipient = damage_recipient(lowering, &damage.recipients).ok_or_else(|| {
        lowering.refuse(
            "DamageRecipients",
            &damage.recipients,
            NodeCapability::Engine("no static damage change for this recipient"),
        )
    })?;
    Ok((source, recipient, condition))
}

fn attached(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

fn damage_source(
    lowering: &Lowering,
    kind: &ir::ObjectKind,
    filter: &ir::ObjectFilter,
) -> Option<StaticDamageSource> {
    use ir::ObjectFilter as F;
    if matches!(kind, ir::ObjectKind::Spell) {
        let parts = if let F::AnyOf(parts) = filter {
            parts.as_slice()
        } else {
            std::slice::from_ref(filter)
        };
        if parts.is_empty() {
            return None;
        }
        // "An instant or sorcery spell of the chosen color".
        let chosen = if let F::AllOf(parts) = filter
            && let [F::Chosen(ir::ValueKind::Color), types] = parts.as_slice()
            && lowering.single_entry_value() == Some(crate::EntryValueKind::Color)
        {
            Some(types)
        } else {
            None
        };
        let parts = match chosen {
            Some(F::AnyOf(types)) => types.as_slice(),
            Some(types) => std::slice::from_ref(types),
            None => parts,
        };
        let mut instant = false;
        let mut sorcery = false;
        for part in parts {
            if matches!(
                part,
                F::CardType(oracle_ir_grammar::model::mtg_types::CardType::Instant)
            ) && !instant
            {
                instant = true;
            } else if matches!(
                part,
                F::CardType(oracle_ir_grammar::model::mtg_types::CardType::Sorcery)
            ) && !sorcery
            {
                sorcery = true;
            } else {
                return None;
            }
        }
        let mut types = Vec::new();
        if instant {
            types.push(StaticDamageCardType::Instant);
        }
        if sorcery {
            types.push(StaticDamageCardType::Sorcery);
        }
        return Some(if chosen.is_some() {
            StaticDamageSource::ChosenColorSpells(types)
        } else {
            StaticDamageSource::CardTypes(types)
        });
    }
    if matches!(kind, ir::ObjectKind::Permanent)
        && matches!(filter, F::SameObject(object) if attached(object))
    {
        return lowering
            .host_type()
            .is_some()
            .then_some(StaticDamageSource::AttachedObject);
    }
    if matches!(kind, ir::ObjectKind::Any) && matches!(filter, F::Any) {
        return Some(StaticDamageSource::Any);
    }
    if matches!(kind, ir::ObjectKind::Any)
        && matches!(filter, F::Chosen(ir::ValueKind::Color))
        && lowering.single_entry_value() == Some(crate::EntryValueKind::Color)
    {
        return Some(StaticDamageSource::ChosenColor);
    }
    if matches!(kind, ir::ObjectKind::Permanent)
        && super::super::filter::unblocked_creatures(filter)
    {
        return Some(StaticDamageSource::UnblockedCreature);
    }
    if !matches!(kind, ir::ObjectKind::Any | ir::ObjectKind::Permanent) {
        return None;
    }
    if let F::Subtype(subtype) = filter {
        let subtype = vocabulary::permanent_subtype_name(subtype)?.to_owned();
        return Some(if matches!(kind, ir::ObjectKind::Permanent) {
            StaticDamageSource::BattlefieldSubtype(subtype)
        } else {
            StaticDamageSource::Subtype(subtype)
        });
    }
    let parts = if let F::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    if parts.is_empty() {
        return None;
    }
    let mut types = parts
        .iter()
        .map(|part| {
            if let F::CardType(kind) = part {
                vocabulary::permanent_type(kind)
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>()?;
    types.sort_by_key(|kind| kind.runtime_bit());
    if types.windows(2).any(|pair| pair[0] == pair[1]) {
        return None;
    }
    Some(if matches!(kind, ir::ObjectKind::Permanent) {
        StaticDamageSource::BattlefieldTypes(types)
    } else {
        StaticDamageSource::PermanentTypes(types)
    })
}

fn damage_recipient(
    lowering: &Lowering,
    recipient: &ir::DamageRecipients,
) -> Option<StaticDamageRecipient> {
    if let ir::DamageRecipients::Objects(filter) = recipient
        && super::super::filter::controlled_creatures(filter)
    {
        Some(StaticDamageRecipient::ControllerCreatures)
    } else if let ir::DamageRecipients::Objects(filter) = recipient
        && lowering.guards.damage == Some(StaticDamageCondition::SourceAttacking)
        && super::super::filter::source_and_banded_creatures(filter)
    {
        Some(StaticDamageRecipient::SourceAndCreaturesBandedWithSource)
    } else if matches!(recipient, ir::DamageRecipients::Any) {
        Some(StaticDamageRecipient::All)
    } else if matches!(
        recipient,
        ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    ) {
        Some(StaticDamageRecipient::Source)
    } else if let ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(object)) = recipient {
        (attached(object) && lowering.host_type().is_some())
            .then_some(StaticDamageRecipient::AttachedObject)
    } else if matches!(
        recipient,
        ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) {
        Some(StaticDamageRecipient::Controller)
    } else if you_and_other_permanents(recipient) {
        Some(StaticDamageRecipient::ControllerAndOtherPermanents)
    } else {
        None
    }
}

/// "You and other permanents you control".
fn you_and_other_permanents(recipient: &ir::DamageRecipients) -> bool {
    use ir::ObjectFilter as F;
    let ir::DamageRecipients::ObjectsAndPlayers { objects, players } = recipient else {
        return false;
    };
    let ir::PlayerSet::One(ir::PlayerRef::AbilityController) = players else {
        return false;
    };
    let F::AllOf(parts) = objects else {
        return false;
    };
    let yours = |part: &F| {
        matches!(
            part,
            F::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    let other = |part: &F| {
        matches!(part, F::Not(inner)
            if matches!(inner.as_ref(), F::SameObject(ir::ObjectRef::Source)))
    };
    parts.len() == 2 && parts.iter().any(yours) && parts.iter().any(other)
}

fn redirect(lowering: &Lowering, recipients: &ir::Recipients) -> Option<StaticDamageOutcome> {
    if matches!(
        recipients,
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) {
        Some(StaticDamageOutcome::RedirectToSource)
    } else if let ir::Recipients::Objects(ir::ObjectSet::One(object)) = recipients {
        (attached(object) && lowering.host_type().is_some())
            .then_some(StaticDamageOutcome::RedirectToAttachedObject)
    } else if let ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))) =
        recipients
        && matches!(
            object.as_ref(),
            ir::ObjectRef::Damage(ir::DamageSubject::Source)
        )
    {
        Some(StaticDamageOutcome::RedirectToSourceController)
    } else if let ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))) =
        recipients
    {
        (attached(object) && lowering.host_type().is_some())
            .then_some(StaticDamageOutcome::RedirectToAttachedObjectController)
    } else {
        None
    }
}
