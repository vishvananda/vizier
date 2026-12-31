//! Cached pure Layer-7 anthem summaries and battlefield trigger-kind masks
//! for static-free boards.
use vizier_content_magic::{
    AbilityKind, AbilityZone, CardTypeId, ColorSet, DefinitionCatalog, ManaColor,
    StaticControllerScope, StaticObjectRelation, StaticOperation, SubtypeId, TriggerEventKind,
    TypeLine,
};
use vizier_core::{ObjectId, PlayerId};

use super::super::{
    AffectedSetPolicy, CharacteristicEffectOperation, CharacteristicRules, ContinuousLayer,
    EffectKind, GameInstanceId, MagicState, ObjectReference, ObjectRole, PowerToughnessLayer,
    TypedValue,
};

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
        let Some(TypedValue::Object(ObjectReference::Live(target))) =
            captures.get(target_capture)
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

/// Whether `object` is a battlefield permanent that may carry any activated
/// ability (or a non-plain representation such as copy, face-down, or split).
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
    let crate::state::CardSubstrate::Components {
        definition,
        arrangement: crate::state::ComponentArrangement::Single { .. },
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
        catalog
            .ability(*id)
            .is_none_or(|a| a.kind == AbilityKind::Activated)
    })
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
) -> Option<Vec<Layer7Anthem>> {
    if sources.is_empty() {
        return Some(Vec::new());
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
    Some(anthems)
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
