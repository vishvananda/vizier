//! Cached pure Layer-7 anthem summaries and battlefield trigger-kind masks
//! for static-free boards.
use std::sync::Arc;

use vizier_content_magic::{
    AbilityKind, AbilityTrait, AbilityZone, ActivationTiming, CardTypeId, ColorSet,
    DefinitionCatalog, ManaColor, StaticControllerScope, StaticObjectRelation, StaticOperation,
    SubtypeId, TriggerEventKind, TypeLine,
};
use vizier_core::{ObjectId, PlayerId};

use super::super::{
    AffectedSetPolicy, CardSubstrate, CharacteristicEffectOperation, CharacteristicRules,
    ComponentArrangement, ContinuousLayer, EffectKind, GameInstanceId, MagicState, ObjectReference,
    ObjectRole, PowerToughnessLayer, TypedValue, ZoneKind,
};

/// Lightweight shared slice of pure Layer-7 P/T anthems (16 bytes inline,
/// zero allocation when empty, O(1) `Arc::clone` when non-empty).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Layer7AnthemSlice {
    #[default]
    Empty,
    Shared(Arc<[Layer7Anthem]>),
}

impl Layer7AnthemSlice {
    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &[Layer7Anthem] {
        match self {
            Self::Empty => &[],
            Self::Shared(slice) => slice,
        }
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::Shared(slice) => slice.is_empty(),
        }
    }
}

/// Bitmask of printed trigger categories present on the battlefield when
/// `has_static_free_battlefield()` holds.
pub mod battlefield_trigger_bits {
    pub const ZONE_CHANGE: u32 = 1 << 0;
    pub const PERMANENT_TAP: u32 = 1 << 1;
    pub const LIFE_CHANGE: u32 = 1 << 2;
    pub const DAMAGE: u32 = 1 << 3;
    pub const STEP_OR_PHASE: u32 = 1 << 4;
    pub const WARD_OR_TARGET: u32 = 1 << 5;
    pub const SPELL_OR_ABILITY: u32 = 1 << 6;
    pub const COMBAT: u32 = 1 << 7;
    pub const STATE_TRIGGER: u32 = 1 << 8;
    pub const LAND_PLAYED: u32 = 1 << 9;
    pub const OTHER: u32 = 1 << 10;
}

/// An unconditional Layer-7 power/toughness anthem on a static-free battlefield
/// (such as Crusade, Bad Moon, or Glorious Anthem).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Color, controller and source restrictions combine independently"
)]
pub struct Layer7Anthem {
    pub source: ObjectId,
    pub source_controller: PlayerId,
    pub card_type: Option<CardTypeId>,
    pub subtype: Option<SubtypeId>,
    pub color: Option<ManaColor>,
    pub color_negated: bool,
    pub controller_must_match_source: bool,
    pub only_self: bool,
    pub exclude_self: bool,
    pub dp: i64,
    pub dt: i64,
}

/// A pure Layer-7c power/toughness continuous effect (such as Giant Growth)
/// locked onto one live permanent with no duration conditions or other layers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layer7PtEffect {
    pub target: ObjectId,
    pub dp: i64,
    pub dt: i64,
    pub until_end_of_turn: bool,
}

/// Whether one continuous effect is a pure unconditional Layer-7c P/T
/// modification with non-negative toughness delta (`dt >= 0`, such as Giant
/// Growth), so creating it cannot break static-free invariants or cause SBA.
#[inline]
#[must_use]
pub fn is_nonnegative_pure_layer7_pt_effect(
    state: &MagicState,
    game: GameInstanceId,
    effect: &super::super::EffectState,
    rules: &CharacteristicRules,
) -> bool {
    let mut out = smallvec::SmallVec::<[Layer7PtEffect; 4]>::new();
    collect_pure_layer7_pt_effect(state, game, effect, rules, &mut out)
        && out.iter().all(|entry| entry.dt >= 0)
}

fn collect_pure_layer7_pt_effect(
    state: &MagicState,
    game: GameInstanceId,
    effect: &super::super::EffectState,
    rules: &CharacteristicRules,
    out: &mut smallvec::SmallVec<[Layer7PtEffect; 4]>,
) -> bool {
    if effect.game != game {
        return false;
    }
    if !matches!(
        effect.duration,
        super::super::Duration::Permanent
            | super::super::Duration::UntilEndOfTurn(_)
            | super::super::Duration::UntilEndOfCombat(_)
    ) || !super::super::characteristics::duration_active(state, &effect.duration)
    {
        return false;
    }
    let EffectKind::Continuous(cont) = &effect.kind else {
        return false;
    };
    if !cont.duration_conditions.is_empty() || cont.parts.is_empty() {
        return false;
    }
    let AffectedSetPolicy::Locked(targets) = &cont.affected else {
        return false;
    };
    if targets.is_empty() {
        return false;
    }
    for part in &cont.parts {
        if part.layer != ContinuousLayer::PowerToughness(PowerToughnessLayer::Modify) {
            return false;
        }
        let Some(CharacteristicEffectOperation::AddPowerToughness {
            target_capture,
            power_capture,
            toughness_capture,
        }) = rules.effect_operation(part.operation)
        else {
            return false;
        };
        let start = usize::from(part.capture_range.start);
        let end = usize::from(part.capture_range.end);
        let Some(captures) = effect.captured.get(start..end) else {
            return false;
        };
        let Some(TypedValue::Object(ObjectReference::Live(target))) = captures.get(target_capture)
        else {
            return false;
        };
        if !targets.contains(&ObjectReference::Live(*target)) {
            return false;
        }
        let Some(TypedValue::Integer(dp)) = captures.get(power_capture) else {
            return false;
        };
        let Some(TypedValue::Integer(dt)) = captures.get(toughness_capture) else {
            return false;
        };
        let until_end_of_turn =
            !super::super::characteristics::lasts_past_this_turn(&effect.duration);
        out.push(Layer7PtEffect {
            target: *target,
            dp: dp.get(),
            dt: dt.get(),
            until_end_of_turn,
        });
    }
    true
}

/// Summarizes all active effects in `state` when every single effect is a pure
/// unconditional Layer-7c `AddPowerToughness` continuous effect locked onto a
/// live object. Returns `Some(empty)` when `state.effects().is_empty()`, and
/// `None` if any effect touches another layer, query, replacement, prevention,
/// or dynamic selector.
#[inline]
#[must_use]
pub fn summarize_pure_layer7_pt_effects(
    state: &MagicState,
    game: GameInstanceId,
    rules: &CharacteristicRules,
) -> Option<smallvec::SmallVec<[Layer7PtEffect; 4]>> {
    if state.effects().is_empty() {
        return Some(smallvec::SmallVec::new());
    }
    let mut out = smallvec::SmallVec::with_capacity(state.effects().len());
    for (_, effect) in state.effects().iter() {
        if !collect_pure_layer7_pt_effect(state, game, effect, rules, &mut out) {
            return None;
        }
    }
    Some(out)
}

/// Whether `object` is a battlefield permanent that may carry combat-relevant
/// keywords or non-plain representation (copy, face-down, non-empty keywords).
pub(super) fn permanent_has_combat_keywords(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    object: ObjectId,
) -> bool {
    let Some(state_obj) = state.objects().get(object) else {
        return false;
    };
    let ObjectRole::Permanent(permanent) = &state_obj.role else {
        return false;
    };
    if permanent.phased_out {
        return false;
    }
    let Some(card) = state_obj.representation.card_like() else {
        return true;
    };
    if card.copy.is_some() || card.face.face_down.is_some() {
        return true;
    }
    let Some(face) = catalog.face(card.face.face) else {
        return true;
    };
    !face.keywords.is_empty()
}

/// Whether `object` is a battlefield permanent that may carry any non-mana
/// activated ability (or a mana ability that requires ordinary activation, or
/// a non-plain representation such as copy, face-down, or split/multi-face).
pub(super) fn permanent_has_activated_ability(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    object: ObjectId,
) -> bool {
    let Some(state_obj) = state.objects().get(object) else {
        return false;
    };
    let ObjectRole::Permanent(permanent) = &state_obj.role else {
        return false;
    };
    if permanent.phased_out {
        return false;
    }
    let Some(card) = state_obj.representation.card_like() else {
        return true;
    };
    if card.copy.is_some() || card.face.face_down.is_some() {
        return true;
    }
    let CardSubstrate::Components {
        definition,
        arrangement: ComponentArrangement::Single { .. },
        ..
    } = &card.substrate
    else {
        return true;
    };
    let Some(card_def) = catalog.card(*definition) else {
        return true;
    };
    if card_def.layout == vizier_content_magic::Layout::Split || card_def.faces.len() != 1 {
        return true;
    }
    let Some(face) = catalog.face(card.face.face) else {
        return true;
    };
    face.abilities.iter().any(|id| {
        catalog.ability(*id).is_none_or(|a| {
            if a.kind != AbilityKind::Activated {
                return false;
            }
            let is_plain_mana = a.traits.contains(&AbilityTrait::ManaAbility)
                && a.activation.as_ref().is_some_and(|act| {
                    act.is_mana_ability
                        && a.additional_costs.is_empty()
                        && a.mode_choice.is_none()
                        && a.activation_time_source_counter_payment().is_none()
                        && act.timing != ActivationTiming::Instant
                });
            !is_plain_mana
        })
    })
}

/// Whether `object` resides in a non-battlefield, non-library region of `game`
/// and may carry a non-battlefield triggered ability (or a non-plain/non-card
/// representation that requires full scanning).
pub(super) fn object_has_non_battlefield_trigger(
    state: &MagicState,
    game: GameInstanceId,
    catalog: &DefinitionCatalog,
    object: ObjectId,
) -> bool {
    let Some(state_obj) = state.objects().get(object) else {
        return false;
    };
    let Some(runtime) = state.instances.runtime(game) else {
        return true;
    };
    let Some(region) = runtime.state.regions.get(state_obj.location.region) else {
        return true;
    };
    if matches!(region.kind, ZoneKind::Battlefield | ZoneKind::Library) {
        return false;
    }
    if matches!(
        state_obj.role,
        ObjectRole::StackAbility(_) | ObjectRole::InherentAbility(_)
    ) {
        return false;
    }
    let Some(card) = state_obj.representation.card_like() else {
        return true;
    };
    if card.copy.is_some() || card.face.face_down.is_some() {
        return true;
    }
    let CardSubstrate::Components {
        definition,
        arrangement: ComponentArrangement::Single { .. },
        ..
    } = &card.substrate
    else {
        return true;
    };
    let Some(card_def) = catalog.card(*definition) else {
        return true;
    };
    card_def.faces.iter().any(|face_id| {
        catalog.face(*face_id).is_none_or(|face| {
            face.abilities.iter().any(|ability_id| {
                catalog.ability(*ability_id).is_none_or(|ability| {
                    ability.trigger.is_some()
                        && ability.kind == AbilityKind::Triggered
                        && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                        && ability.programs.resolution.is_some()
                        && ability
                            .active_zones
                            .zones
                            .iter()
                            .any(|zone| *zone != AbilityZone::Battlefield)
                })
            })
        })
    })
}

/// Whether `observer_sources` on a static-free battlefield contain at most one
/// simple untargeted, unconditional `ZoneChange` triggered ability on plain
/// single-face permanents (e.g., Dingus Egg).
pub(super) fn is_simple_zone_change_triggers_only(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    observer_sources: &[ObjectId],
) -> bool {
    let mut zone_change_abilities = 0_usize;
    for &id in observer_sources {
        let Some(object) = state.objects().get(id) else {
            return false;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            return false;
        };
        if permanent.phased_out
            || !object.counters.is_empty()
            || object.keyword_counter_stamps.is_some()
            || object
                .designations
                .iter()
                .any(|d| !rules.history_only(d.kind))
        {
            return false;
        }
        let Some(card) = object.representation.card_like() else {
            return false;
        };
        if card.copy.is_some() || card.face.face_down.is_some() || card.face.cast_method.is_some() {
            return false;
        }
        let CardSubstrate::Components {
            definition,
            arrangement: ComponentArrangement::Single { .. },
            ..
        } = &card.substrate
        else {
            return false;
        };
        if catalog.card(*definition).is_none_or(|c| c.faces.len() != 1) {
            return false;
        }
        let Some(face) = catalog.face(card.face.face) else {
            return false;
        };
        for &ability_id in &face.abilities {
            let Some(ability) = catalog.ability(ability_id) else {
                return false;
            };
            let Some(trigger) = &ability.trigger else {
                continue;
            };
            if trigger.event != TriggerEventKind::ZoneChange {
                continue;
            }
            if ability.kind != AbilityKind::Triggered
                || !ability.targets.is_empty()
                || ability.announcement_mode_choice().is_some()
                || ability.trigger_rule.is_some()
                || ability.programs.event_body.is_some()
                || trigger.intervening_condition.is_some()
                || trigger.observation_condition.is_some()
                || vizier_content_magic::trigger_use_limit(ability).is_some()
            {
                return false;
            }
            zone_change_abilities += 1;
            if zone_change_abilities > 1 {
                return false;
            }
        }
    }
    zone_change_abilities <= 1
}

impl Layer7Anthem {
    #[inline]
    #[must_use]
    pub fn matches(
        &self,
        object: ObjectId,
        controller: PlayerId,
        type_line: &TypeLine,
        colors: ColorSet,
    ) -> bool {
        if self.only_self && object != self.source {
            return false;
        }
        if self.exclude_self && object == self.source {
            return false;
        }
        if self.controller_must_match_source && controller != self.source_controller {
            return false;
        }
        if let Some(card_type) = self.card_type
            && !type_line.card_types.contains(&card_type)
        {
            return false;
        }
        if let Some(subtype) = self.subtype
            && !type_line.subtypes.contains(&subtype)
        {
            return false;
        }
        if let Some(color) = self.color {
            let has = colors.contains(color);
            if self.color_negated == has {
                return false;
            }
        }
        true
    }
}

/// Builds the exact list of unconditional Layer-7 P/T anthems for a static-free
/// battlefield. Returns `None` if any static source uses a selector shape outside
/// the summary (callers fall back to full layer derivation).
pub(super) fn summarize_layer7_anthems(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    sources: &[ObjectId],
) -> Option<Layer7AnthemSlice> {
    if sources.is_empty() {
        return Some(Layer7AnthemSlice::Empty);
    }
    let mut anthems = Vec::with_capacity(sources.len());
    for &source in sources {
        let object = state.objects().get(source)?;
        let ObjectRole::Permanent(permanent) = &object.role else {
            return None;
        };
        if permanent.phased_out {
            continue;
        }
        let card = object.representation.card_like()?;
        let face = catalog.face(card.face.face)?;
        for &ability_id in &face.abilities {
            let ability = catalog.ability(ability_id)?;
            if ability.kind != AbilityKind::Static {
                continue;
            }
            if !ability
                .active_zones
                .zones
                .contains(&AbilityZone::Battlefield)
            {
                continue;
            }
            for contribution in &ability.static_contributions {
                if contribution.condition.is_some() || contribution.value.is_some() {
                    return None;
                }
                let sel = &contribution.selector;
                if !sel.excluded_permanent_types.is_empty()
                    || sel.supertype.is_some()
                    || sel.tapped.is_some()
                    || sel.source_tapped.is_some()
                    || sel.object_filter.is_some()
                    || sel.attacking
                    || sel.blocking
                    || sel.predicate.is_some()
                    || sel.permanent_types.len() > 1
                    || sel.subtypes.len() > 1
                {
                    return None;
                }
                let controller_must_match_source = match sel.controller {
                    StaticControllerScope::Any => false,
                    StaticControllerScope::SourceController => true,
                    StaticControllerScope::EnchantedPlayer
                    | StaticControllerScope::OpponentOfSourceController => return None,
                };
                let (only_self, exclude_self) = match sel.object_relation {
                    StaticObjectRelation::Any => (false, false),
                    StaticObjectRelation::Source => (true, false),
                    StaticObjectRelation::OtherThanSource => (false, true),
                    _ => return None,
                };
                let operations = catalog.static_operations(contribution.program).ok()?;
                if operations.is_empty() {
                    return None;
                }
                for op in operations {
                    let StaticOperation::ModifyPowerToughness {
                        power,
                        toughness,
                        keyword: None,
                    } = *op
                    else {
                        return None;
                    };
                    anthems.push(Layer7Anthem {
                        source,
                        source_controller: permanent.base_controller,
                        card_type: sel.permanent_types.first().copied(),
                        subtype: sel.subtypes.first().copied(),
                        color: sel.color,
                        color_negated: sel.color_negated,
                        controller_must_match_source,
                        only_self,
                        exclude_self,
                        dp: power,
                        dt: toughness,
                    });
                }
            }
        }
    }
    if anthems.is_empty() {
        Some(Layer7AnthemSlice::Empty)
    } else {
        Some(Layer7AnthemSlice::Shared(Arc::from(anthems)))
    }
}

/// Computes the bitmask of trigger categories on a static-free battlefield.
/// Every permanent in `observer_sources` is guaranteed to be a plain single-face
/// permanent whose only non-static abilities are printed activated or triggered
/// abilities.
pub(super) fn compute_trigger_mask(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    observer_sources: &[ObjectId],
) -> u32 {
    if observer_sources.is_empty() {
        return 0;
    }
    let mut mask = 0_u32;
    for &id in observer_sources {
        let Some(object) = state.objects().get(id) else {
            return u32::MAX;
        };
        let ObjectRole::Permanent(permanent) = &object.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let Some(card) = object.representation.card_like() else {
            return u32::MAX;
        };
        let Some(face) = catalog.face(card.face.face) else {
            return u32::MAX;
        };
        for &ability_id in &face.abilities {
            let Some(ability) = catalog.ability(ability_id) else {
                return u32::MAX;
            };
            // The activation of a mana ability can trigger the ability that it
            // is linked with (rule 603.12).
            if ability.link.is_some()
                && ability
                    .activation
                    .as_ref()
                    .is_some_and(|activation| activation.is_mana_ability)
            {
                mask |= battlefield_trigger_bits::SPELL_OR_ABILITY;
            }
            if ability.kind != AbilityKind::Triggered {
                continue;
            }
            let Some(trigger) = &ability.trigger else {
                return u32::MAX;
            };
            mask |= trigger_event_bit(trigger.event);
            for &event in &trigger.additional_events {
                mask |= trigger_event_bit(event);
            }
        }
    }
    mask
}

fn trigger_event_bit(event: TriggerEventKind) -> u32 {
    use battlefield_trigger_bits as b;
    match event {
        TriggerEventKind::ZoneChange => b::ZONE_CHANGE,
        TriggerEventKind::PermanentTapped | TriggerEventKind::BecomesUntapped => b::PERMANENT_TAP,
        TriggerEventKind::LifeChange | TriggerEventKind::LifeGain => b::LIFE_CHANGE,
        TriggerEventKind::Damage => b::DAMAGE,
        TriggerEventKind::StepOrPhase => b::STEP_OR_PHASE,
        TriggerEventKind::BecomesTarget => b::WARD_OR_TARGET,
        TriggerEventKind::SpellCast
        | TriggerEventKind::AbilityActivated
        | TriggerEventKind::SpellCopied => b::SPELL_OR_ABILITY,
        TriggerEventKind::AttackersDeclared
        | TriggerEventKind::AttackerUnblocked
        | TriggerEventKind::CombatBlock
        | TriggerEventKind::BecomesBlocking
        | TriggerEventKind::BecomesBlocked
        | TriggerEventKind::CreatureBlocks
        | TriggerEventKind::EnlistedAsAttacker
        | TriggerEventKind::ExertedAsAttacker => b::COMBAT,
        TriggerEventKind::StateTrigger => b::STATE_TRIGGER,
        TriggerEventKind::LandPlayed => b::LAND_PLAYED,
        _ => b::OTHER,
    }
}
