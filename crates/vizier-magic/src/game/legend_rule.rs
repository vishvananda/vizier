//! Rule 704.5j: one legendary permanent per name per controller.
//!
//! This is the single production owner of the legend rule. The state-based
//! owner asks for all groups before applying the batch. The shared decision
//! procedure collects survivor answers in APNAP order; the final answer routes
//! all legend and ordinary state-based departures through one zone-change batch.
//!
//! The group key is typed: the current name identity (`CardNameId`) of each
//! permanent together with its current controller, both read from
//! `CurrentCharacteristics`. Copy effects, name-changing effects and control
//! changes therefore participate without a second characteristic path.

use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::uniqueness::Groups;
use vizier_rules::ProhibitedAct;

use super::EngineFault;
use super::query::{RulesQuery, location, objects_in};
use crate::CardPack;
use crate::state::{
    CharacteristicQuery, CharacteristicRules, MagicState, ObjectRole, RuleTag, ZoneKind,
};

#[path = "legend_decisions.rs"]
pub(super) mod decisions;

/// The supertype whose printed meaning the rule keys on.
const LEGENDARY_SUPERTYPE: &str = "Legendary";

/// The state-based action that enforces the rule.
pub(super) const LEGEND_RULE: RuleTag = RuleTag(704);

/// One controller's legendary permanents that currently share a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) struct LegendGroup {
    pub controller: PlayerId,
    pub name: vizier_content_magic::CardNameId,
    /// Every permanent in the group, ordered by object identity. Always at
    /// least two entries; the first is the group's decision anchor.
    pub permanents: Vec<ObjectId>,
}

impl LegendGroup {
    /// The permanent that names this group for hosts, decisions and replay.
    pub(in crate::game) fn anchor(&self) -> ObjectId {
        *self.permanents.first().expect("a legend group has members")
    }
}

/// Derives every legend-rule group in the active game.
///
/// Groups are ordered by controller and name so that repeated checks, replay
/// and checkpoint restore choose the same group.
pub(in crate::game) fn groups(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    checked: bool,
) -> Result<Vec<LegendGroup>, EngineFault> {
    let Some(legendary) = pack
        .catalog()
        .registries
        .supertypes
        .id_for(LEGENDARY_SUPERTYPE)
    else {
        return Ok(Vec::new());
    };
    let static_free = !checked
        && state.has_static_free_battlefield(state.active_game_id(), pack.catalog(), rules);
    if static_free && !crate::state::verifying_memos() {
        return Ok(Vec::new());
    }
    let battlefield = location(state, ZoneKind::Battlefield, None);
    let mut query = CharacteristicQuery::cached(state, pack.catalog(), rules, checked);
    let mut collected = Groups::default();
    for object in objects_in(state, battlefield) {
        let Some(object_state) = state.objects().get(*object) else {
            continue;
        };
        let ObjectRole::Permanent(permanent) = &object_state.role else {
            continue;
        };
        if permanent.phased_out {
            continue;
        }
        let characteristics = query
            .derive_shared(*object)
            .map_err(|_| EngineFault::Characteristics)?;

        if !characteristics.type_line.supertypes.contains(&legendary) {
            continue;
        }
        let Some(controller) = characteristics.controller else {
            continue;
        };
        collected.insert((controller, characteristics.name), *object);
    }
    let mut groups = Vec::new();
    for ((controller, name), mut permanents) in collected.conflicts() {
        // Only the members of a conflict are asked for an exemption, so the
        // work is linear in them.
        let mut counted = Vec::with_capacity(permanents.len());
        for object in permanents.drain(..) {
            if !exempt(state, pack, rules, object)? {
                counted.push(object);
            }
        }
        if counted.len() > 1 {
            groups.push(LegendGroup {
                controller,
                name,
                permanents: counted,
            });
        }
    }
    if static_free {
        assert!(
            groups.is_empty(),
            "static-free battlefield must not have legend-rule groups"
        );
    }
    Ok(groups)
}

/// Whether a rule says that the legend rule does not apply to `object`: a
/// rule that selects it, or one of its own.
fn exempt(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, EngineFault> {
    let exempts = |restriction: &StaticRestriction| {
        matches!(
            restriction,
            StaticRestriction::Prohibition {
                act: ProhibitedAct::LegendRule,
                ..
            }
        )
    };
    if crate::state::combat_participation_restrictions(state, pack.catalog(), rules, object)
        .map_err(|_| EngineFault::Characteristics)?
        .iter()
        .any(exempts)
    {
        return Ok(true);
    }
    let query = RulesQuery::new(state, pack, rules);
    let current = query
        .current_characteristics_shared(object)
        .map_err(|_| EngineFault::Characteristics)?;
    for ability in current
        .abilities
        .iter()
        .filter_map(|ability| pack.catalog().ability(*ability))
    {
        if pack
            .ability_static_restrictions(ability)
            .any(|(_, restriction)| exempts(restriction))
            && query.static_guard_holds(object, ability.programs.condition)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

// The public boundary entry points retain their historical names. Their owner
// now collects both survivor and destruction-replacement answers atomically.
pub(in crate::game) fn pending_anchor(engine: &super::MagicEngine) -> Option<ObjectId> {
    choice_after(engine, super::state_based_choice::retained_answers(engine))
        .map(|(anchor, _, _)| anchor)
}

pub(in crate::game) fn choice_after(
    engine: &super::MagicEngine,
    answers: &[ObjectId],
) -> Option<(ObjectId, PlayerId, Vec<ObjectId>)> {
    super::state_based_choice::choice_after(engine, answers)
}

pub(in crate::game) fn current_choice(
    engine: &super::MagicEngine,
    anchor: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let (expected, chooser, candidates) =
        choice_after(engine, super::state_based_choice::retained_answers(engine))?;
    (expected == anchor).then_some((chooser, candidates))
}

pub(in crate::game) fn current_candidates(
    engine: &super::MagicEngine,
    anchor: ObjectId,
) -> Option<Vec<ObjectId>> {
    current_choice(engine, anchor).map(|(_, candidates)| candidates)
}

pub(in crate::game) fn finish(
    engine: &mut super::MagicEngine,
    meta: super::MagicCommandMeta,
    survivor: ObjectId,
    chosen: &[ObjectId],
    continued: &mut super::in_flight::InFlightAction,
) -> super::MagicOutcome {
    super::state_based_choice::finish(engine, meta, survivor, chosen, continued)
}
