//! Count-scaled stats and event roles relative to a source or its attached host.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};
use vizier_content_text::effect::CountBasis;

use crate::{
    BasicLandType, CharacteristicCount as Count, EffectSpec, StaticDamageOutcome,
    StaticDamageRecipient, compiler_count_scaled,
};

use super::{Lowered, aura, graveyard_triggers::aura_equipment_union, single_operation};

pub(super) fn entry(
    ability: &ir::Ability,
    host: Option<aura::Host>,
    clause: Option<&str>,
) -> Option<Lowered> {
    let ir::Ability::Triggered {
        event,
        intervening_if,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = super::without_presentation(ability)
    else {
        return None;
    };
    let host = host?;
    if host.creature()
        && intervening_if.is_none()
        && super::is_source_entry(event)
        && sacrifices_other_creature(announcement, body)
    {
        return Some(
            crate::compiler_triggers::attached_entry_sacrifice::sacrifice_other_creature(),
        );
    }
    if !super::unannounced(announcement) {
        return None;
    }
    if host.equipment()
        && let Some(condition) = intervening_if
        && destroys_equipment_host(event, condition, body)
    {
        return Some(crate::compiler_triggers::attached_triggers::destroy_equipment_host());
    }
    if !super::is_source_entry(event) {
        return None;
    }
    if intervening_if.is_none()
        && let Some(lowered) = entry_resolution(body, host, clause)
    {
        return Some(lowered);
    }
    if host.creature()
        && let Some(condition) = intervening_if
        && let Some(lowered) = entry_keyword_damage_and_loss(condition, body)
    {
        return Some(lowered);
    }
    let ir::Operation::SetTapped {
        objects: ir::ObjectSet::One(holder),
        tapped,
    } = single_operation(body)?
    else {
        return None;
    };
    if !resolution_host(holder) {
        return None;
    }
    match (tapped, intervening_if, clause?) {
        (true, None, "When this Aura enters, tap enchanted creature.") if host.creature() => {
            Some(crate::compiler_triggers::source_entry_tap_attached(false))
        }
        (true, None, "When this Aura enters, tap enchanted permanent.") if !host.player() => {
            Some(crate::compiler_triggers::source_entry_tap_attached(true))
        }
        (
            false,
            Some(ir::Condition::ObjectMatches {
                object: ir::ObjectRef::AttachedTo(attachment),
                filter: ir::ObjectFilter::Tapped,
            }),
            "When this Aura enters, if enchanted permanent is tapped, untap it.",
        ) if !host.player() && matches!(attachment.as_ref(), ir::ObjectRef::Source) => {
            Some(crate::compiler_triggers::untap_attached_if_tapped())
        }
        _ => None,
    }
}

pub(super) fn resolution_host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(source)
        if matches!(source.as_ref(), ir::ObjectRef::Source))
}

fn sacrifices_other_creature(announcement: &ir::Announcement, body: &ir::Program) -> bool {
    use ir::{
        Count, EventZone, Expr, ObjectFilter as Filter, ObjectKind, ObjectSet, Operation,
        PlayerRef, PlayerSet, TargetKind, TargetSlot, TargetSpec, ZoneScope,
    };
    if !matches!(
        super::single_announced_target(announcement),
        Some(TargetSpec {
            kind: TargetKind::Player,
            filter: Filter::Any,
            players: Some(PlayerSet::All),
            ..
        })
    ) {
        return false;
    }
    let Some(Operation::Sacrifice {
        objects:
            ObjectSet::Zone {
                filter: Filter::AllOf(filters),
                kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
            },
        players:
            PlayerSet::One(PlayerRef::Target {
                slot: TargetSlot(0),
                index: 0,
            }),
        choose: Some(Count::AsManyAsCan(Expr::Constant(1))),
    }) = single_operation(body)
    else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [Filter::CardType(CardType::Creature), Filter::Not(other)]
            | [Filter::Not(other), Filter::CardType(CardType::Creature)]
            if matches!(other.as_ref(), Filter::SameObject(host) if resolution_host(host))
    )
}

fn destroys_equipment_host(
    event: &ir::EventSpec,
    condition: &ir::Condition,
    body: &ir::Program,
) -> bool {
    use ir::{
        Condition, EventSpec, EventZone, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, Operation,
        PlayerRef, PlayerSet, TurnPoint, ZoneScope,
    };
    matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::UpkeepBegins,
            players: PlayerSet::One(PlayerRef::AbilityController),
        }
    ) && matches!(condition, Condition::ObjectMatches {
        object,
        filter: ObjectFilter::AttachedTo(filter),
    } if resolution_host(object)
        && matches!(filter.as_ref(), ObjectFilter::InSet(objects)
            if matches!(objects.as_ref(), ObjectSet::Zone {
                filter: ObjectFilter::CardType(CardType::Creature), kind: ObjectKind::Permanent,
                scope: ZoneScope::Shared(EventZone::Battlefield),
            })))
        && matches!(single_operation(body), Some(Operation::Destroy {
            objects: ObjectSet::One(ObjectRef::AttachedTo(equipment)), regeneration: true,
        }) if resolution_host(equipment))
}

fn entry_resolution(body: &ir::Program, host: aura::Host, clause: Option<&str>) -> Option<Lowered> {
    use crate::compiler_triggers::{
        aura_entry_tap_token, entry_attached_power_damage, entry_tap_remove_all_counters,
        entry_unattach_equipment,
    };
    use ir::{
        CounterAmount, CounterRemoval, Expr, Information, Instruction::Effect, KeywordAction,
        ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One, Property, Recipients,
    };

    if host.equipment()
        && let Some(Operation::Keyword {
            actor: One(AbilityController),
            action: KeywordAction::Unattach { object },
            ..
        }) = single_operation(body)
        && resolution_host(object)
    {
        return Some(entry_unattach_equipment::unattach_equipment());
    }

    let [
        Effect {
            operation:
                Operation::SetTapped {
                    objects: ObjectSet::One(tapped),
                    tapped: true,
                },
            ..
        },
        Effect { operation, .. },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !host.creature() || !resolution_host(tapped) {
        return None;
    }
    match operation {
        Operation::DealDamage {
            source,
            recipients: Recipients::Players(One(AbilityController)),
            amount:
                Expr::ObjectProperty {
                    object,
                    property: Property::Power,
                    information: Information::CurrentOrLastKnown,
                },
            preventable: true,
            rider: None,
            additional: additional_damage,
        } if additional_damage.is_empty() && resolution_host(source) && resolution_host(object) => {
            Some(entry_attached_power_damage::tap_and_power_damage())
        }
        Operation::RemoveCounters { removals }
            if matches!(
                removals.as_slice(),
                [CounterRemoval {
                    player: AbilityController, recipients: Recipients::Objects(ObjectSet::One(object)),
                    kind: None, amount: CounterAmount::All, selection: None,
                }] if resolution_host(object)
            ) =>
        {
            Some(entry_tap_remove_all_counters::tap_and_remove_counters())
        }
        Operation::CreateTokens { .. } => {
            let (token, super::tokens::Recipe::Creature, _) =
                super::tokens::creation(operation, clause)?
            else {
                return None;
            };
            Some(aura_entry_tap_token::tap_and_create_token(token))
        }
        _ => None,
    }
}

fn entry_keyword_damage_and_loss(condition: &ir::Condition, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Change, EffectEvaluation, EffectSubjects, Expr, Instruction::Effect, ObjectFilter,
        ObjectRef, ObjectSet, Operation, Recipients,
    };
    let attached = |object: &ObjectRef| matches!(object, ObjectRef::AttachedTo(attachment) if matches!(attachment.as_ref(), ObjectRef::Source));
    let ir::Condition::ObjectMatches {
        object,
        filter: ObjectFilter::HasKeyword(keyword),
    } = condition
    else {
        return None;
    };
    if !attached(object) {
        return None;
    }
    let keyword = super::super::keywords::granted_flag(keyword)?;
    let [
        Effect {
            operation:
                Operation::DealDamage {
                    source: ObjectRef::Source,
                    recipients: Recipients::Objects(ObjectSet::One(recipient)),
                    amount: Expr::Constant(amount),
                    preventable: true,
                    rider: None,
                    additional: additional_damage,
                },
            ..
        },
        Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: ObjectRef::Source,
                    affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
                    changes,
                    duration: ir::Duration::Indefinite,
                    evaluation: EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    if *amount <= 0 || !resolution_host(recipient) {
        return None;
    }
    let [Change::GrantAbility(granted)] = changes.as_slice() else {
        return None;
    };
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: EffectSubjects::Objects(ObjectSet::One(affected)),
        changes,
    } = super::without_presentation(granted)
    else {
        return None;
    };
    let [Change::LosesAbility(removed)] = changes.as_slice() else {
        return None;
    };
    (attached(affected) && super::super::keywords::removed_flag(removed)? == keyword)
        .then(|| crate::compiler_triggers::source_entry_attached_keyword_damage(keyword, *amount))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Measure {
    ControllerSwamps,
    ControllerCreatures,
    ControllerEnchantments,
    AttachedAurasAndEquipment,
    ControllerHand,
    ControllerGraveyard,
    HostControllerHand,
    HostControllerGraveyardCreatures,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceMeasure {
    ControlledArtifacts,
    BasicLandTypes,
}

pub(super) fn source_scaled(changes: &[ir::Change]) -> Option<Lowered> {
    let (power, toughness, measure) = scaled_stats(changes, |expr| match expr {
        ir::Expr::CountObjects(objects)
            if matches!(
                controller_permanent_filter(objects),
                Some(ir::ObjectFilter::CardType(CardType::Artifact))
            ) =>
        {
            Some(SourceMeasure::ControlledArtifacts)
        }
        _ if matches!(
            basic_land_type_controller(expr),
            Some(ir::PlayerRef::AbilityController)
        ) =>
        {
            Some(SourceMeasure::BasicLandTypes)
        }
        _ => None,
    })?;
    Some(match measure {
        SourceMeasure::ControlledArtifacts => (
            compiler_count_scaled::power_toughness_ast(
                compiler_count_scaled::source_creature_selector(),
                CountBasis::Measure(Count::SourceControllerArtifacts),
                power,
                toughness,
            ),
            "static.artifact_count_power_toughness",
            "continuous.artifact_count_power_toughness",
        ),
        SourceMeasure::BasicLandTypes => {
            crate::compiler_domain::source_power_toughness(power, toughness)
        }
    })
}

pub(super) fn basic_land_type_controller(expr: &ir::Expr) -> Option<&ir::PlayerRef> {
    let ir::Expr::CountDistinct {
        objects,
        property: ir::DistinctProperty::BasicLandTypes,
    } = expr
    else {
        return None;
    };
    let (controller, filter) = controlled_permanent_parts(objects)?;
    matches!(filter, ir::ObjectFilter::CardType(CardType::Land)).then_some(controller)
}

pub(super) fn basic_land_type_coefficient(
    expr: &ir::Expr,
    matches_controller: impl Fn(&ir::PlayerRef) -> bool,
) -> Option<i64> {
    let (factor, count) = coefficient(expr, |count| {
        matches_controller(basic_land_type_controller(count)?).then_some(())
    })?;
    count.map(|()| factor)
}

pub(super) fn scaled(host: aura::Host, changes: &[ir::Change]) -> Option<Lowered> {
    use CountBasis::{Measure as Source, SubjectMeasure as Subject};

    let [ir::Change::Pump { power, toughness }] = changes else {
        return None;
    };
    if !host.creature() {
        return None;
    }
    let selector = crate::compiler_static::attached_creature_selector(Vec::new());
    if let Some((power, toughness, counter)) = scaled_stats(changes, |expression| {
        let ir::Expr::CountCounters {
            recipients,
            kind: Some(counter),
            information: ir::Information::CurrentOrLastKnown,
        } = expression
        else {
            return None;
        };
        if !matches!(
            recipients.as_ref(),
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        ) {
            return None;
        }
        super::permanents::counter(counter)
    }) {
        return Some(compiler_count_scaled::attached::by_source_counter(
            selector, counter, power, toughness,
        ));
    }
    if half_forests(power, false) && half_forests(toughness, true) {
        return Some((
            crate::ability_spec::static_effect_ast(
                EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands {
                    land_type: BasicLandType::Forest,
                    selector,
                },
            ),
            "static.attached_power_toughness_half_controller_basic_lands",
            "continuous.attached_half_basic_land_count_power_toughness",
        ));
    }
    let (power, toughness, measure) = scaled_stats(changes, |expr| match expr {
        ir::Expr::CountObjects(objects) => measure(objects),
        _ => None,
    })?;
    let (count, syntax, mechanic) = match (measure, power, toughness) {
        (Measure::ControllerSwamps, _, _) => (
            Source(Count::SourceControllerSwamps),
            "static.attached_swamp_count",
            "continuous.attached_swamp_count",
        ),
        (Measure::ControllerCreatures, _, _) => (
            Source(Count::SourceControllerCreatures),
            "static.attached_controlled_creature_count_power_toughness",
            "continuous.attached_creature_count_power_toughness",
        ),
        (Measure::ControllerEnchantments, _, _) => (
            Source(Count::SourceControllerEnchantments),
            "static.attached_enchantment_count",
            "continuous.attached_enchantment_count",
        ),
        (Measure::AttachedAurasAndEquipment, _, _) => (
            Subject(Count::AttachedAurasAndEquipment),
            "static.attached_aura_equipment_count",
            "continuous.attached_aura_equipment_count",
        ),
        (Measure::ControllerHand, -1, -1) => (
            Source(Count::SourceControllerHandSize),
            "static.attached_hand_size_power_toughness",
            "continuous.attached_hand_size_power_toughness",
        ),
        (Measure::ControllerGraveyard, -1, 0) => (
            Source(Count::SourceControllerGraveyardCards),
            "static.attached_power_minus_graveyard_count",
            "continuous.attached_power_minus_graveyard_count",
        ),
        (Measure::HostControllerHand, 1, 1) => (
            Subject(Count::SourceControllerHandSize),
            "static.attached_controller_hand_size_power_toughness",
            "continuous.attached_controller_hand_size_power_toughness",
        ),
        (Measure::HostControllerGraveyardCreatures, -1, -1) => (
            Subject(Count::SourceControllerGraveyardCreatureCards),
            "static.attached_controller_graveyard_creature_count_power_toughness",
            "continuous.attached_controller_graveyard_creature_count_power_toughness",
        ),
        _ => return None,
    };
    Some((
        compiler_count_scaled::power_toughness_ast(selector, count, power, toughness),
        syntax,
        mechanic,
    ))
}

pub(super) fn scaled_stats<T: Eq>(
    changes: &[ir::Change],
    measure: impl Fn(&ir::Expr) -> Option<T>,
) -> Option<(i64, i64, T)> {
    let [ir::Change::Pump { power, toughness }] = changes else {
        return None;
    };
    let (power, power_measure) = coefficient(power, &measure)?;
    let (toughness, toughness_measure) = coefficient(toughness, &measure)?;
    if let (Some(power), Some(toughness)) = (&power_measure, &toughness_measure)
        && power != toughness
    {
        return None;
    }
    Some((power, toughness, power_measure.or(toughness_measure)?))
}

fn coefficient<T>(
    expr: &ir::Expr,
    measure: impl Fn(&ir::Expr) -> Option<T>,
) -> Option<(i64, Option<T>)> {
    use ir::Expr::{Constant, Multiply};
    match expr {
        Constant(0) => Some((0, None)),
        Multiply(left, right) => match (left.as_ref(), right.as_ref()) {
            (Constant(factor), expr) | (expr, Constant(factor)) => {
                Some((*factor, Some(measure(expr)?)))
            }
            _ => None,
        },
        _ => Some((1, Some(measure(expr)?))),
    }
}

fn measure(objects: &ir::ObjectSet) -> Option<Measure> {
    use ir::{EventZone, ObjectFilter as Filter, ObjectKind, PlayerRef, PlayerSet::One, ZoneScope};
    if let ir::ObjectSet::Zone {
        scope: ZoneScope::Players {
            zone,
            players: One(player),
        },
        kind: ObjectKind::Card,
        filter,
    } = objects
    {
        match (player, zone, filter) {
            (PlayerRef::AbilityController, EventZone::Hand, Filter::Any) => {
                Some(Measure::ControllerHand)
            }
            (PlayerRef::AbilityController, EventZone::Graveyard, Filter::Any) => {
                Some(Measure::ControllerGraveyard)
            }
            (PlayerRef::ControllerOf(object), EventZone::Hand, Filter::Any) if host(object) => {
                Some(Measure::HostControllerHand)
            }
            (
                PlayerRef::ControllerOf(object),
                EventZone::Graveyard,
                Filter::CardType(CardType::Creature),
            ) if host(object) => Some(Measure::HostControllerGraveyardCreatures),
            _ => None,
        }
    } else {
        if let Some(filter) = controller_permanent_filter(objects) {
            return match filter {
                Filter::CardType(CardType::Creature) => Some(Measure::ControllerCreatures),
                Filter::CardType(CardType::Enchantment) => Some(Measure::ControllerEnchantments),
                Filter::Subtype(SubType::Swamp) => Some(Measure::ControllerSwamps),
                _ => None,
            };
        }
        let ir::ObjectSet::Zone {
            scope: ZoneScope::Shared(EventZone::Battlefield),
            kind: ObjectKind::Permanent,
            filter: Filter::AllOf(filters),
        } = objects
        else {
            return None;
        };
        let ([types, Filter::AttachedTo(attached)] | [Filter::AttachedTo(attached), types]) =
            filters.as_slice()
        else {
            return None;
        };
        (aura_equipment_union(types)
            && matches!(attached.as_ref(), Filter::SameObject(object) if host(object)))
        .then_some(Measure::AttachedAurasAndEquipment)
    }
}

fn controller_permanent_filter(objects: &ir::ObjectSet) -> Option<&ir::ObjectFilter> {
    let (controller, filter) = controlled_permanent_parts(objects)?;
    matches!(controller, ir::PlayerRef::AbilityController).then_some(filter)
}

fn controlled_permanent_parts(
    objects: &ir::ObjectSet,
) -> Option<(&ir::PlayerRef, &ir::ObjectFilter)> {
    use ir::{EventZone::Battlefield, ObjectFilter as Filter, PlayerSet::One};
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    match filters.as_slice() {
        [Filter::ControlledBy(One(controller)), filter]
        | [filter, Filter::ControlledBy(One(controller))] => Some((controller, filter)),
        _ => None,
    }
}

fn half_forests(expr: &ir::Expr, round_up: bool) -> bool {
    let ir::Expr::Divide {
        numerator,
        denominator,
        rounding,
    } = expr
    else {
        return false;
    };
    matches!(denominator.as_ref(), ir::Expr::Constant(2))
        && matches!(
            (rounding, round_up),
            (ir::Rounding::Down, false) | (ir::Rounding::Up, true)
        )
        && matches!(numerator.as_ref(), ir::Expr::CountObjects(objects)
            if matches!(controller_permanent_filter(objects), Some(ir::ObjectFilter::Subtype(SubType::Forest))))
}

fn host(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

pub(super) fn draw_step(
    host_kind: aura::Host,
    event: &ir::EventSpec,
    operation: &ir::Operation,
) -> Option<Lowered> {
    use ir::{Expr::Constant, PlayerRef, PlayerSet::One};
    (host_kind.creature()
        && matches!(event, ir::EventSpec::Turn { point: ir::TurnPoint::DrawStepBegins, players: One(PlayerRef::ControllerOf(object)) } if host(object))
        && matches!(operation, ir::Operation::Draw { players: One(PlayerRef::EventSubject), amount: Constant(1) }))
        .then(crate::compiler_triggers::attached_controller_draw_step::additional_draw)
}

pub(super) fn upkeep_discard(
    event: &ir::EventSpec,
    body: &ir::Program,
    host_kind: Option<aura::Host>,
) -> Option<Lowered> {
    use ir::{
        Condition, CostPart, Instruction, ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef,
    };

    let ir::EventSpec::Turn {
        players: ir::PlayerSet::One(PlayerRef::ControllerOf(object)),
        point: ir::TurnPoint::UpkeepBegins,
    } = event
    else {
        return None;
    };
    // This Turn shape binds both the player and the permanent they control.
    if !host_kind?.creature() || !host(object) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player: PlayerRef::EventSubject,
                    cost,
                    optional: true,
                },
            result: paid,
        },
        Instruction::If {
            condition: Condition::PaymentChosen(result),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if paid.0 != result.0
        || !otherwise.instructions.is_empty()
        || !matches!(
            cost.parts.as_slice(),
            [CostPart::Discard {
                count: ir::Expr::Constant(1),
                filter: ObjectFilter::Any,
                random: true,
            }]
        )
        || !matches!(
            single_operation(then)?,
            Operation::SetTapped {
                objects: ObjectSet::One(ObjectRef::EventSubject),
                tapped: false,
            }
        )
    {
        return None;
    }
    Some(crate::compiler_triggers::attached_upkeep_random_discard_untap::attached_upkeep_random_discard_untap())
}

pub(super) fn redirect_damage(
    host_kind: aura::Host,
    event: &ir::DamageEvent,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{DamageRecipients, ObjectFilter, ObjectSet, PlayerRef, PlayerSet::One, Recipients};
    if !host_kind.creature()
        || !matches!(
            event,
            ir::DamageEvent {
                source_kind: ir::ObjectKind::Any,
                sources: ObjectFilter::Any,
                kind: ir::DamageKind::Any,
                grouping: ir::DamageGrouping::SourceRecipient,
                subject: ir::DamageSubject::Recipient,
                ..
            }
        )
    {
        return None;
    }
    let ir::Operation::ModifyEvent {
        change:
            ir::EventChange::RedirectDamage {
                recipients: target,
                amount: ir::DamageRedirectAmount::All,
            },
    } = single_operation(body)?
    else {
        return None;
    };
    let (recipient, outcome) = match (&event.recipients, target) {
        (
            DamageRecipients::Players(One(PlayerRef::AbilityController)),
            Recipients::Objects(ObjectSet::One(object)),
        ) if host(object) => (
            StaticDamageRecipient::Controller,
            StaticDamageOutcome::RedirectToAttachedObject,
        ),
        (
            DamageRecipients::Objects(ObjectFilter::SameObject(object)),
            Recipients::Players(One(PlayerRef::ControllerOf(controller_of))),
        ) if host(object) && host(controller_of) => (
            StaticDamageRecipient::AttachedObject,
            StaticDamageOutcome::RedirectToAttachedObjectController,
        ),
        _ => return None,
    };
    Some(crate::compiler_static_damage::attached_redirect_ast(
        recipient, outcome,
    ))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttachedDamage {
    To,
    By,
}

pub(super) fn prevent_damage(
    host: aura::Host,
    events: &[&ir::DamageEvent],
    body: &ir::Program,
) -> Option<Lowered> {
    use crate::{
        StaticDamageCondition as Condition, StaticDamageRecipient as Recipient,
        StaticDamageSource as Source,
    };
    if !host.creature()
        || !matches!(
            single_operation(body)?,
            ir::Operation::ModifyEvent {
                change: ir::EventChange::PreventDamage(ir::DamagePrevention::All)
            }
        )
    {
        return None;
    }
    let (source, recipient, condition, syntax, mechanic) = match events {
        [event] => match attached_damage(event)? {
            (AttachedDamage::By, true) => (
                Source::AttachedObject,
                Recipient::All,
                Condition::CombatOnly,
                "static.prevent_attached_object_combat_damage",
                "damage.attached_object_combat_prevention",
            ),
            (AttachedDamage::By, false) => (
                Source::AttachedObject,
                Recipient::All,
                Condition::Always,
                "static.prevent_damage_by_attached_object",
                "damage.attached_object_prevention",
            ),
            (AttachedDamage::To, false) => (
                Source::Any,
                Recipient::AttachedObject,
                Condition::Always,
                "static.prevent_damage_to_attached_object",
                "damage.attached_object_prevention",
            ),
            (AttachedDamage::To, true) => return None,
        },
        [first, second] => {
            let (direction, combat) = attached_damage(first)?;
            let (other, other_combat) = attached_damage(second)?;
            if direction == other || combat != other_combat {
                return None;
            }
            let (condition, syntax, mechanic) = if combat {
                (
                    Condition::CombatOnly,
                    "static.damage_interception",
                    "damage.static_interception",
                )
            } else {
                (
                    Condition::Always,
                    "static.prevent_damage_to_and_by_attached_object",
                    "damage.attached_object_prevention",
                )
            };
            (
                Source::Any,
                Recipient::AttachedObjectAndSource,
                condition,
                syntax,
                mechanic,
            )
        }
        _ => return None,
    };
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticDamageInterception {
            source,
            recipient,
            condition,
            outcome: StaticDamageOutcome::Prevent,
        }),
        syntax,
        mechanic,
    ))
}

fn attached_damage(event: &ir::DamageEvent) -> Option<(AttachedDamage, bool)> {
    use ir::{DamageKind, DamageRecipients, ObjectFilter, ObjectKind, ObjectRef};
    if !matches!(event.grouping, ir::DamageGrouping::SourceRecipient)
        || !matches!(event.subject, ir::DamageSubject::Recipient)
    {
        return None;
    }
    let direction = match (&event.source_kind, &event.sources, &event.recipients) {
        (
            ObjectKind::Permanent,
            ObjectFilter::SameObject(ObjectRef::AttachedTo(source)),
            DamageRecipients::Any,
        ) if matches!(source.as_ref(), ObjectRef::Source) => AttachedDamage::By,
        (
            ObjectKind::Any,
            ObjectFilter::Any,
            DamageRecipients::Objects(ObjectFilter::SameObject(ObjectRef::AttachedTo(source))),
        ) if matches!(source.as_ref(), ObjectRef::Source) => AttachedDamage::To,
        _ => return None,
    };
    let combat = match event.kind {
        DamageKind::Any => false,
        DamageKind::Combat => true,
        _ => return None,
    };
    Some((direction, combat))
}
