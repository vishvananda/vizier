//! The land sacrifice some static abilities charge for declaring an attacker.
//!
//! Rule 508.1c pays these costs as attackers are declared: a declaration that
//! cannot pay is illegal, and one that can pay only one way needs no decision.
//! Anything else suspends the declaration for the attacking player to choose
//! the lands, then commits the declaration and the sacrifice together. Mana
//! an attack costs is asked for after the lands, by
//! [`super::combat_declaration_payment`].

use std::collections::BTreeSet;

use vizier_content_magic::PermanentType;
use vizier_core::{ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject, ObjectGroupChoiceSpec};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind,
};
use crate::state::ZoneKind;

/// The declaration a suspended payment belongs to. The engine keeps the
/// originating command, so the pending attack needs no second copy.
struct SuspendedAttackDeclaration {
    attackers: Vec<ObjectId>,
    defender: PlayerId,
    bands: Vec<super::AttackBand>,
    attacker_defenders: Vec<super::AttackerDefender>,
}

fn suspended_declaration(
    engine: &MagicEngine,
    in_flight: &InFlightAction,
) -> Option<SuspendedAttackDeclaration> {
    let MagicCommand::DeclareAttackers {
        attackers,
        defender,
        bands,
        attacker_defenders,
    } = &engine
        .idempotency
        .get(&(in_flight.meta.actor, in_flight.meta.command_id))?
        .command
    else {
        return None;
    };
    Some(SuspendedAttackDeclaration {
        attackers: attackers.clone(),
        defender: *defender,
        bands: bands.clone(),
        attacker_defenders: attacker_defenders.clone(),
    })
}

pub(super) fn is_pending(engine: &MagicEngine, in_flight: &InFlightAction) -> bool {
    in_flight.subject == InFlightSubject::TurnBoundary
        && matches!(
            in_flight.stage,
            InFlightStage::ObjectGroupChoice {
                kind: ObjectGroupChoiceKind::SacrificePermanents,
                ..
            }
        )
        && suspended_declaration(engine, in_flight).is_some()
}

struct PaymentSpec {
    required: u32,
    generic_cost: u32,
    requirements: Vec<crate::state::AttackLandSacrificeRequirement>,
    candidates: Vec<ObjectId>,
}

/// The lands `player` owes for this declaration and the lands they may pay
/// with. Nothing is owed when no attacker carries the cost.
fn payment_spec(
    engine: &MagicEngine,
    player: PlayerId,
    attackers: &[ObjectId],
) -> Result<Option<PaymentSpec>, EngineFault> {
    let requirements = attackers.iter().try_fold(Vec::new(), |mut all, attacker| {
        all.extend(
            crate::state::attack_land_sacrifice_requirements(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                *attacker,
            )
            .map_err(|_| EngineFault::Characteristics)?,
        );
        Ok::<_, EngineFault>(all)
    })?;
    let required = requirements.iter().try_fold(0_u32, |total, requirement| {
        total
            .checked_add(u32::from(requirement.count))
            .ok_or(EngineFault::ProgramEvaluation)
    })?;
    let generic_cost = attackers.iter().try_fold(0_u32, |cost, attacker| {
        let generic_cost = crate::state::attack_controller_mana_cost(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            *attacker,
        )
        .map_err(|_| EngineFault::Characteristics)?;
        cost.checked_add(generic_cost)
            .ok_or(EngineFault::ProgramEvaluation)
    })?;
    if required == 0 && generic_cost == 0 {
        return Ok(None);
    }
    let candidates = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.controller(*object) == Some(player))
        .filter(|object| {
            engine
                .object_has_permanent_type(*object, PermanentType::Land)
                .unwrap_or(false)
        })
        .filter(|object| {
            requirements
                .iter()
                .any(|requirement| matches_requirement(engine, *object, *requirement))
        })
        .collect();
    Ok(Some(PaymentSpec {
        required,
        generic_cost,
        requirements,
        candidates,
    }))
}

/// CR 508.1d exempts an omitted attacker whose declaration has a cost.
pub(super) fn attacker_has_cost(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<bool, EngineFault> {
    let state = &engine.state;
    let catalog = engine.pack.catalog();
    let rules = &engine.characteristic_rules;
    let mana = crate::state::attack_controller_mana_cost(state, catalog, rules, object)
        .map_err(|_| EngineFault::Characteristics)?;
    if mana != 0 {
        return Ok(true);
    }
    let lands = crate::state::attack_land_sacrifice_requirements(state, catalog, rules, object)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(lands.iter().any(|cost| cost.count != 0))
}

/// The generic mana declaring `attackers` costs `player`.
pub(super) fn generic_cost(
    engine: &MagicEngine,
    player: PlayerId,
    attackers: &[ObjectId],
) -> Option<u32> {
    payment_spec(engine, player, attackers)
        .ok()
        .map(|spec| spec.map_or(0, |spec| spec.generic_cost))
}

/// The lands a declaration sacrifices with no choice to make: none, or
/// every candidate when exactly that many are owed.
fn forced_lands(spec: &PaymentSpec) -> Option<Vec<ObjectId>> {
    let required = usize::try_from(spec.required).ok()?;
    if required == 0 {
        Some(Vec::new())
    } else if spec.candidates.len() == required {
        Some(spec.candidates.clone())
    } else {
        None
    }
}

/// Recompute the unpaid land group from its retained declaration. Checkpoint
/// validation and recipient export use the same production cost owner.
pub(super) fn current_choice(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    if !is_pending(engine, cursor)
        || cursor.meta.player != cursor.decision_player
        || cursor.evaluation.is_some()
        || !cursor.object_group_selections.is_empty()
    {
        return None;
    }
    let SuspendedAttackDeclaration { attackers, .. } = suspended_declaration(engine, cursor)?;
    let spec = payment_spec(engine, cursor.decision_player, &attackers)
        .ok()
        .flatten()?;
    if forced_lands(&spec).is_some()
        || usize::try_from(spec.required).ok()? > spec.candidates.len()
        || !requirements_assignable(engine, &spec.requirements, &spec.candidates)
    {
        return None;
    }
    Some((
        cursor.decision_player,
        ObjectGroupChoiceSpec {
            source: None,
            kind: ObjectGroupChoiceKind::SacrificePermanents,
            minimum: spec.required,
            maximum: spec.required,
            ordered: false,
            candidates: spec.candidates,
        },
    ))
}

/// Commits the declaration with `lands` sacrificed, first asking for its
/// mana when it costs any. `cursor` is the land choice just answered; with
/// none, `bands` completes the declaration being submitted now.
fn commit_or_ask_for_mana(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    declared: (&[ObjectId], PlayerId, &super::attack_defenders::AttackPlan),
    bands: &[super::AttackBand],
    spec: &PaymentSpec,
    lands: Vec<ObjectId>,
    cursor: Option<InFlightAction>,
) -> MagicOutcome {
    let (attackers, defender, band_ids) = declared;
    if spec.generic_cost == 0
        || super::combat_declaration_payment::is_free(engine, meta.player, spec.generic_cost)
    {
        return engine.commit_declared_attackers(meta, attackers, defender, band_ids, lands, None);
    }
    let command = cursor.is_none().then(|| MagicCommand::DeclareAttackers {
        attacker_defenders: band_ids
            .defenders
            .iter()
            .map(|(attacker, defender)| super::AttackerDefender {
                attacker: *attacker,
                defender: defender.clone(),
            })
            .collect(),
        attackers: attackers.to_vec(),
        defender,
        bands: bands.to_vec(),
    });
    super::combat_declaration_payment::suspend(engine, meta, cursor, command)
}

/// Commits a declaration its payment paid for, sacrificing `lands` when
/// they were chosen and the lands owed with no choice otherwise.
pub(super) fn commit_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    attackers: &[ObjectId],
    defender: PlayerId,
    declarations: (&[super::AttackBand], &[super::AttackerDefender]),
    lands: Option<Vec<ObjectId>>,
    payment: super::combat_declaration_payment::DeclarationPayment,
) -> MagicOutcome {
    let (bands, attacker_defenders) = declarations;
    let Ok(band_ids) = super::attack_defenders::plan(
        engine,
        meta.player,
        attackers,
        defender,
        attacker_defenders,
        bands,
    ) else {
        return rejected(CommandRejection::IllegalAttacker);
    };
    let spec = match payment_spec(engine, meta.player, attackers) {
        Ok(Some(spec)) => spec,
        Ok(None) => return faulted(EngineFault::InvalidInFlightCursor),
        Err(error) => return faulted(error),
    };
    let Some(lands) = lands.or_else(|| forced_lands(&spec)) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    engine.commit_declared_attackers(meta, attackers, defender, &band_ids, lands, Some(payment))
}

fn matches_requirement(
    engine: &MagicEngine,
    object: ObjectId,
    requirement: crate::state::AttackLandSacrificeRequirement,
) -> bool {
    requirement.basic_land_type.is_none_or(|land_type| {
        engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(land_type.oracle_name())
            .is_some_and(|subtype| {
                engine
                    .current_characteristics(object)
                    .is_ok_and(|current| current.type_line.subtypes.contains(&subtype))
            })
    })
}

fn payment_is_satisfied(engine: &MagicEngine, spec: &PaymentSpec, objects: &[ObjectId]) -> bool {
    let Ok(required) = usize::try_from(spec.required) else {
        return false;
    };
    if objects.len() != required
        || objects.iter().copied().collect::<BTreeSet<_>>().len() != objects.len()
        || objects
            .iter()
            .any(|object| !spec.candidates.contains(object))
    {
        return false;
    }
    requirements_assignable(engine, &spec.requirements, objects)
}

fn requirements_assignable(
    engine: &MagicEngine,
    requirements: &[crate::state::AttackLandSacrificeRequirement],
    objects: &[ObjectId],
) -> bool {
    let mut units = Vec::new();
    for requirement in requirements {
        units.extend(std::iter::repeat_n(
            *requirement,
            usize::from(requirement.count),
        ));
    }
    let mut assigned = vec![None; objects.len()];
    units.into_iter().all(|requirement| {
        let mut seen = vec![false; objects.len()];
        assign_requirement(engine, requirement, objects, &mut assigned, &mut seen)
    })
}

fn assign_requirement(
    engine: &MagicEngine,
    requirement: crate::state::AttackLandSacrificeRequirement,
    objects: &[ObjectId],
    assigned: &mut [Option<crate::state::AttackLandSacrificeRequirement>],
    seen: &mut [bool],
) -> bool {
    for (index, object) in objects.iter().copied().enumerate() {
        if seen[index] || !matches_requirement(engine, object, requirement) {
            continue;
        }
        seen[index] = true;
        let previous = assigned[index];
        if previous
            .is_none_or(|previous| assign_requirement(engine, previous, objects, assigned, seen))
        {
            assigned[index] = Some(requirement);
            return true;
        }
    }
    false
}
pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    attackers: &[ObjectId],
    defender: PlayerId,
    bands: &[super::AttackBand],
    band_ids: &super::attack_defenders::AttackPlan,
) -> Option<MagicOutcome> {
    let spec = match payment_spec(engine, meta.player, attackers) {
        Ok(Some(spec)) => spec,
        Ok(None) => return None,
        Err(error) => return Some(faulted(error)),
    };
    let Ok(required) = usize::try_from(spec.required) else {
        return Some(faulted(EngineFault::ProgramEvaluation));
    };
    if spec.candidates.len() < required
        || !requirements_assignable(engine, &spec.requirements, &spec.candidates)
    {
        return Some(rejected(CommandRejection::IllegalAttacker));
    }
    if let Some(lands) = forced_lands(&spec) {
        return Some(commit_or_ask_for_mana(
            engine,
            meta,
            (attackers, defender, band_ids),
            bands,
            &spec,
            lands,
            None,
        ));
    }
    let choice = ObjectGroupChoiceSpec {
        source: None,
        kind: ObjectGroupChoiceKind::SacrificePermanents,
        minimum: spec.required,
        maximum: spec.required,
        ordered: false,
        candidates: spec.candidates,
    };
    let in_flight = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        meta.player,
        InFlightSubject::TurnBoundary,
        choice,
    ) {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    let mut in_flight = in_flight;
    if let Some(previous) = &engine.in_flight {
        in_flight
            .object_group_selections
            .clone_from(&previous.object_group_selections);
        in_flight.refresh_hash();
    }
    engine.in_flight = Some(in_flight);
    Some(MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("stored combat attack payment projects"),
    ))
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let key = engine.resume_key(meta, &command);
    let Some(stored) = engine.idempotency.get(&key).cloned() else {
        return rejected(CommandRejection::NoPendingCommand);
    };
    if stored.has_resume(meta, &command) {
        return stored.outcome;
    }
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(in_flight) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let Some(SuspendedAttackDeclaration {
        attackers,
        defender,
        bands,
        attacker_defenders,
    }) = suspended_declaration(engine, in_flight)
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let in_flight = engine.in_flight.as_ref().expect("pending decision");
    if !in_flight.matches_resume_meta(meta)
        || in_flight.decision_player != meta.player
        || in_flight.decision != decision_id
        || in_flight.decision_revision != decision_revision
        || in_flight.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let Ok(Some(expected)) = payment_spec(engine, meta.player, &attackers) else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let in_flight = engine.in_flight.as_ref().expect("pending decision");
    let stage_matches = matches!(
        &in_flight.stage,
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } if source.is_none()
            && *kind == ObjectGroupChoiceKind::SacrificePermanents
            && *minimum == expected.required
            && *maximum == expected.required
            && !*ordered
            && *candidates == expected.candidates
    );
    if !stage_matches
        || usize::try_from(expected.required)
            .map_or(true, |required| expected.candidates.len() < required)
        || !payment_is_satisfied(engine, &expected, objects)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine
        .in_flight
        .take()
        .expect("validated combat attack payment");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    let Ok(band_ids) = super::attack_defenders::plan(
        engine,
        meta.player,
        &attackers,
        defender,
        &attacker_defenders,
        &bands,
    ) else {
        engine.in_flight = Some(cursor);
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    let outcome = commit_or_ask_for_mana(
        engine,
        meta,
        (&attackers, defender, &band_ids),
        &bands,
        &expected,
        objects.clone(),
        Some(cursor.clone()),
    );
    if outcome.refused() {
        engine.in_flight = Some(cursor);
    }
    if let Some(stored) = engine.idempotency.get_mut(&key) {
        stored.record_resume(meta, command);
        stored.outcome = outcome.clone();
    }
    outcome
}
