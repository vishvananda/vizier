//! CR 702.89: replacement of destruction by damage removal and Aura destruction.

use std::collections::BTreeSet;
use vizier_core::{CheckedI64, ObjectId};
use vizier_engine::destruction::{Rules, Step};

use super::query::RulesQuery;
use super::{EngineFault, regeneration};
use crate::state::EffectId;
use crate::state::{MagicEventKind, ObjectRole, ZoneChangeRequest};

/// A planning hook, shared by effect destruction and damage state-based actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Protection {
    Aura(ObjectId),
    AuraIndestructible {
        aura: ObjectId,
        program: vizier_content_magic::ProgramId,
    },
    Regeneration(EffectId),
    /// The permanent that its own rule regenerates.
    StaticRegeneration(ObjectId),
    DamageRemoval(EffectId),
    /// The shield counters of the permanent that would be destroyed.
    ShieldCounter,
    /// The permanent whose rule removes counters instead.
    CounterRemoval(ObjectId),
}

#[derive(Debug)]
pub(super) enum PlanError {
    Fault(EngineFault),
    Choice {
        target: ObjectId,
        options: Vec<Protection>,
    },
}

impl From<EngineFault> for PlanError {
    fn from(fault: EngineFault) -> Self {
        Self::Fault(fault)
    }
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Fault(fault) => write!(output, "destruction planning fault: {fault:?}"),
            Self::Choice { target, options } => {
                write!(
                    output,
                    "destruction of {target:?} requires a replacement choice: {options:?}"
                )
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Replacement {
    Aura(ObjectId),
    AuraIndestructible(ObjectId),
    DamageRemoval(ObjectId),
    Regeneration(ObjectId),
    ShieldCounter(ObjectId),
    CounterRemoval(ObjectId),
}

pub(super) struct Destruction<'a> {
    pub query: RulesQuery<'a>,
    pub regeneration_allowed: bool,
    pub choices: &'a [(ObjectId, Protection)],
    pub effect_choices: bool,
    /// Whether an effect destroys the objects, not a state-based action.
    pub by_effect: bool,
    pub combat: &'a mut regeneration::CombatProgress,
    pub cleared: BTreeSet<ObjectId>,
    pub answered: usize,
    pub sacrificed: BTreeSet<ObjectId>,
    pub effect_ids: &'a mut std::vec::IntoIter<EffectId>,
}

impl Rules for Destruction<'_> {
    type Object = ObjectId;
    type Mutation = MagicEventKind;
    type Error = PlanError;
    type Replacement = Replacement;

    fn destruction(
        &mut self,
        target: ObjectId,
        applied: &BTreeSet<Replacement>,
        redirected: bool,
    ) -> Result<Step<ObjectId, MagicEventKind, Replacement>, PlanError> {
        let query = self.query;
        let regeneration_allowed = self.regeneration_allowed || redirected;
        if !active(query, target) || self.sacrificed.contains(&target) {
            return Ok(Step::Prevent);
        }
        if keyword(query, target, "Indestructible")? {
            return Ok(Step::Prevent);
        }
        if !self.effect_choices
            && !applied.contains(&Replacement::DamageRemoval(target))
            && let Some(mut mutations) =
                super::destruction_replacement::remove_damage_mutations(query, target)
        {
            self.filter_damage(target, &mut mutations);
            return Ok(Step::Replace {
                key: Replacement::DamageRemoval(target),
                mutations,
                destroy: None,
            });
        }
        let auras = protecting_auras(query, target)?;
        let mut options = auras
            .into_iter()
            .filter(|source| !applied.contains(&Replacement::Aura(*source)))
            .map(Protection::Aura)
            .collect::<Vec<_>>();
        options.extend(
            super::aura_indestructible_replacement::protecting_auras(query, target)?
                .into_iter()
                .filter(|(aura, _)| !applied.contains(&Replacement::AuraIndestructible(*aura)))
                .map(|(aura, program)| Protection::AuraIndestructible { aura, program }),
        );
        // A shield counter replaces only a destruction by an effect. The
        // redirected destruction of an Umbra armor Aura is one.
        if (self.by_effect || redirected)
            && !applied.contains(&Replacement::ShieldCounter(target))
            && super::counter_replacement::has(
                query,
                target,
                vizier_content_magic::CounterKind::Shield,
            )
        {
            options.push(Protection::ShieldCounter);
        }
        options.extend(
            super::counter_destruction_replacement::sources(query, target)?
                .into_iter()
                .filter(|source| !applied.contains(&Replacement::CounterRemoval(*source)))
                .map(Protection::CounterRemoval),
        );
        let can_regenerate = regeneration_allowed
            && !applied.contains(&Replacement::Regeneration(target))
            && !super::regeneration_prohibition::cant_be_regenerated(query, target);
        if can_regenerate && regeneration::by_rule(query, target)? {
            options.push(Protection::StaticRegeneration(target));
        }
        if self.effect_choices {
            append_shields(query, target, applied, can_regenerate, &mut options);
        } else if can_regenerate
            && let Some((shield, _)) = regeneration::regeneration_shield(query, target)
        {
            options.push(Protection::Regeneration(shield));
        }
        let selected = match options.as_slice() {
            [] => return Ok(Step::Destroy),
            [option] => *option,
            _ => {
                let Some((object, choice)) = self.choices.get(self.answered) else {
                    return Err(PlanError::Choice { target, options });
                };
                if *object != target || !options.contains(choice) {
                    return Err(EngineFault::InvalidInFlightChoices.into());
                }
                self.answered += 1;
                *choice
            }
        };
        match selected {
            Protection::Aura(aura) => Ok(Step::Replace {
                key: Replacement::Aura(aura),
                mutations: if self.cleared.insert(target) {
                    remove_damage(query, target).into_iter().collect()
                } else {
                    Vec::new()
                },
                destroy: Some(aura),
            }),
            Protection::AuraIndestructible { aura, program } => {
                let effect_id = self.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
                self.sacrificed.insert(aura);
                let mutations = vec![super::aura_indestructible_replacement::grant(
                    query, effect_id, aura, target, program,
                )?];
                Ok(Step::Replace {
                    key: Replacement::AuraIndestructible(aura),
                    mutations,
                    destroy: None,
                })
            }
            Protection::Regeneration(shield) => {
                let mut mutations =
                    regeneration::replacement_mutations(query, target, shield, self.combat)
                        .ok_or(EngineFault::InvalidInFlightChoices)?;
                self.filter_damage(target, &mut mutations);
                Ok(Step::Replace {
                    key: Replacement::Regeneration(target),
                    mutations,
                    destroy: None,
                })
            }
            Protection::StaticRegeneration(_) => {
                let mut mutations = regeneration::regenerated(query, target, self.combat)
                    .ok_or(EngineFault::InvalidInFlightChoices)?;
                self.filter_damage(target, &mut mutations);
                Ok(Step::Replace {
                    key: Replacement::Regeneration(target),
                    mutations,
                    destroy: None,
                })
            }
            Protection::ShieldCounter => Ok(Step::Replace {
                key: Replacement::ShieldCounter(target),
                mutations: vec![super::counter_replacement::destruction_replacement(
                    query, target,
                )?],
                destroy: None,
            }),
            Protection::CounterRemoval(source) => {
                let mut mutations = vec![super::counter_destruction_replacement::remove_counters(
                    query, target,
                )];
                if self.cleared.insert(target) {
                    mutations.extend(remove_damage(query, target));
                }
                Ok(Step::Replace {
                    key: Replacement::CounterRemoval(source),
                    mutations,
                    destroy: None,
                })
            }
            Protection::DamageRemoval(shield) => {
                let mut mutations = super::destruction_replacement::apply_damage_removal_shield(
                    query, target, shield,
                )
                .ok_or(EngineFault::InvalidInFlightChoices)?;
                self.filter_damage(target, &mut mutations);
                Ok(Step::Replace {
                    key: Replacement::DamageRemoval(target),
                    mutations,
                    destroy: None,
                })
            }
        }
    }

    fn reapplied_replacement(&self) -> PlanError {
        EngineFault::InvalidInFlightChoices.into()
    }
}

fn append_shields(
    query: RulesQuery<'_>,
    target: ObjectId,
    applied: &BTreeSet<Replacement>,
    can_regenerate: bool,
    options: &mut Vec<Protection>,
) {
    let first_shield = options.len();
    if can_regenerate {
        options.extend(
            regeneration::regeneration_shields(query, target)
                .map(|(id, _)| Protection::Regeneration(id)),
        );
    }
    if !applied.contains(&Replacement::DamageRemoval(target)) {
        options.extend(
            super::destruction_replacement::damage_removal_shields(query, target)
                .map(|(id, _)| Protection::DamageRemoval(id)),
        );
    }
    // Recipient effects are assigned handles in the same creation order.
    options[first_shield..].sort_by_key(|protection| {
        let shield = match *protection {
            Protection::Regeneration(id) | Protection::DamageRemoval(id) => id,
            Protection::Aura(_)
            | Protection::AuraIndestructible { .. }
            | Protection::ShieldCounter
            | Protection::CounterRemoval(_)
            | Protection::StaticRegeneration(_) => unreachable!(),
        };
        (query.effect(shield).map(|effect| effect.created_at), shield)
    });
}

impl Destruction<'_> {
    fn filter_damage(&mut self, target: ObjectId, mutations: &mut Vec<MagicEventKind>) {
        if !self.cleared.insert(target) {
            mutations.retain(|change| !matches!(change, MagicEventKind::DamageChanged { object, .. } if *object == target));
        }
    }
}

fn active(query: RulesQuery<'_>, object: ObjectId) -> bool {
    query.object(object).is_some_and(
        |value| matches!(&value.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    )
}

fn keyword(query: RulesQuery<'_>, object: ObjectId, word: &str) -> Result<bool, EngineFault> {
    let Some(keyword) = query.pack.catalog().registries.keywords.id_for(word) else {
        return Ok(false);
    };
    Ok(query
        .current_characteristics_shared(object)
        .map_err(|_| EngineFault::Characteristics)?
        .keywords
        .contains(&keyword))
}

pub(super) fn protecting_auras(
    query: RulesQuery<'_>,
    target: ObjectId,
) -> Result<Vec<ObjectId>, EngineFault> {
    let mut auras = Vec::new();
    let aura = query.pack.catalog().registries.subtypes.id_for("Aura");
    for source in query.attachments(target) {
        if !active(query, source) {
            continue;
        }
        let characteristics = query
            .current_characteristics_shared(source)
            .map_err(|_| EngineFault::Characteristics)?;
        if aura.is_some_and(|aura| characteristics.type_line.subtypes.contains(&aura))
            && keyword(query, source, "Umbra armor")?
        {
            auras.push(source);
        }
    }
    auras.sort_unstable();
    auras.dedup();
    Ok(auras)
}

fn remove_damage(query: RulesQuery<'_>, target: ObjectId) -> Option<MagicEventKind> {
    let ObjectRole::Permanent(permanent) = &query.object(target)?.role else {
        return None;
    };
    let before = &permanent.damage;
    if before.marked == CheckedI64::ZERO
        && before.deathtouch_sources.is_empty()
        && before.last_marked_at.is_none()
    {
        return None;
    }
    let mut after = before.clone();
    after.marked = CheckedI64::ZERO;
    after.deathtouch_sources.clear();
    after.last_marked_at = None;
    Some(MagicEventKind::DamageChanged {
        object: target,
        before: before.clone(),
        after,
    })
}

#[cfg(test)]
pub(super) fn plan(
    query: RulesQuery<'_>,
    objects: impl IntoIterator<Item = ObjectId>,
    regeneration_allowed: bool,
    combat: &mut regeneration::CombatProgress,
) -> Result<super::resolve::DestructionPlan, EngineFault> {
    plan_with_choices(query, objects, regeneration_allowed, combat, &[]).map_err(
        |error| match error {
            PlanError::Fault(fault) => fault,
            PlanError::Choice { .. } => EngineFault::DecisionRouting,
        },
    )
}

pub(super) fn plan_with_choices(
    query: RulesQuery<'_>,
    objects: impl IntoIterator<Item = ObjectId>,
    regeneration_allowed: bool,
    combat: &mut regeneration::CombatProgress,
    choices: &[(ObjectId, Protection)],
) -> Result<super::resolve::DestructionPlan, PlanError> {
    plan_with_protections(
        query,
        objects,
        regeneration_allowed,
        combat,
        choices,
        false,
        true,
    )
}

pub(super) fn plan_with_protections(
    query: RulesQuery<'_>,
    objects: impl IntoIterator<Item = ObjectId>,
    regeneration_allowed: bool,
    combat: &mut regeneration::CombatProgress,
    choices: &[(ObjectId, Protection)],
    effect_choices: bool,
    by_effect: bool,
) -> Result<super::resolve::DestructionPlan, PlanError> {
    let objects = objects.into_iter().collect::<Vec<_>>();
    let count = objects.iter().try_fold(0, |count, object| {
        Ok::<_, EngineFault>(
            count
                + usize::from(
                    !super::aura_indestructible_replacement::protecting_auras(query, *object)?
                        .is_empty(),
                ),
        )
    })?;
    let mut effect_ids = query.next_effect_ids(count)?.into_iter();
    plan_with_effect_ids(
        query,
        objects,
        regeneration_allowed,
        combat,
        choices,
        &mut effect_ids,
        (effect_choices, by_effect),
    )
}

fn plan_with_effect_ids(
    query: RulesQuery<'_>,
    objects: Vec<ObjectId>,
    regeneration_allowed: bool,
    combat: &mut regeneration::CombatProgress,
    choices: &[(ObjectId, Protection)],
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    (effect_choices, by_effect): (bool, bool),
) -> Result<super::resolve::DestructionPlan, PlanError> {
    let order = if objects.is_empty() || query.participating_players_iter().next().is_none() {
        Vec::new()
    } else {
        query.players_in_apnap_order()
    };
    let mut objects = objects
        .into_iter()
        .map(|object| {
            let controller = query
                .current_controller(object)
                .map_err(|_| EngineFault::Characteristics)?;
            Ok((
                order.iter().position(|player| Some(*player) == controller),
                object,
            ))
        })
        .collect::<Result<Vec<_>, EngineFault>>()?;
    // Apply controller ordering while retaining the instruction's order
    // within each controller's group.
    objects.sort_by_key(|(seat, _)| *seat);
    let mut hook = Destruction {
        query,
        regeneration_allowed,
        choices,
        effect_choices,
        by_effect,
        combat,
        cleared: BTreeSet::new(),
        answered: 0,
        sacrificed: BTreeSet::new(),
        effect_ids,
    };
    let planned =
        vizier_engine::destruction::plan(&mut hook, objects.into_iter().map(|(_, object)| object))?;
    if hook.answered != choices.len() {
        return Err(EngineFault::InvalidInFlightChoices.into());
    }
    let mut requests = planned
        .destroyed
        .into_iter()
        .filter(|target| !hook.sacrificed.contains(target))
        .map(|target| {
            let owner = query.owner(target).ok_or(EngineFault::SpellOwner)?;
            Ok(ZoneChangeRequest::move_to(
                target,
                query.address().game,
                query.location(crate::state::ZoneKind::Graveyard, Some(owner)),
                crate::state::RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ))
        })
        .collect::<Result<Vec<_>, EngineFault>>()?;
    let destroyed_count = requests.len();
    for aura in hook.sacrificed {
        if let Some(request) =
            super::sacrifice::request(query, &crate::state::TargetRef::Object(aura))?
        {
            requests.push(request);
        }
    }
    let destroyed = requests
        .iter()
        .take(destroyed_count)
        .map(|request| request.object)
        .collect::<Vec<_>>();
    let mut mutations = planned.mutations;
    if by_effect {
        mutations.extend(super::opponent_marks::destroyed(query, &destroyed)?);
    }
    Ok(super::resolve::DestructionPlan {
        mutations,
        requests,
    })
}
