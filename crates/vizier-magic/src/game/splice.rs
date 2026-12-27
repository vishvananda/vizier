//! Splice elections retain immutable text, while costs and effects use their shared owners.
use super::command::{faulted, rejected};
use super::in_flight::InFlightSubject;
use super::{CommandRejection, EngineFault, MagicEngine, MagicOutcome};
use crate::state::{SplicedText, StackChoices, ZoneKind};
use vizier_core::{ObjectId, PlayerId};

/// The player who casts the spell, from whose hand a card is spliced (rule
/// 702.47a). The spell can be a card that another player owns.
fn caster(engine: &MagicEngine, subject: InFlightSubject) -> Option<PlayerId> {
    let object = subject.object();
    engine
        .priority_holder()
        .map(|player| super::cast_method::controller(engine, object, player))
        .or_else(|| {
            engine
                .in_flight
                .as_ref()
                .map(|pending| pending.decision_player)
        })
        .or_else(|| engine.owner(object))
}

fn candidate(
    engine: &MagicEngine,
    subject: InFlightSubject,
    source: ObjectId,
    ordinal: u32,
) -> Option<SplicedText> {
    if !matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) || source == subject.object()
    {
        return None;
    }
    let player = caster(engine, subject)?;
    if !engine.object_in_player_region(source, ZoneKind::Hand, player) {
        return None;
    }
    let face = engine.pack.default_face(engine.card_definition(source)?)?;
    let definition = face.splice.get(usize::try_from(ordinal).ok()?)?;
    let host = engine
        .pack
        .catalog()
        .face(engine.selected_spell_face(subject.object())?)?;
    if !definition.qualification.matches(&host.type_line) {
        return None;
    }
    Some(SplicedText {
        announcement_source: Some(source),
        face: face.id,
        ability_ordinal: ordinal,
    })
}

pub(super) fn available(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    if !matches!(
        subject,
        InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
    ) {
        return false;
    }
    let Some(player) = caster(engine, subject) else {
        return false;
    };
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .any(|source| {
            engine
                .card_definition(*source)
                .and_then(|card| engine.pack.default_face(card))
                .is_some_and(|face| {
                    face.splice.iter().enumerate().any(|(ordinal, _)| {
                        u32::try_from(ordinal)
                            .ok()
                            .and_then(|ordinal| candidate(engine, subject, *source, ordinal))
                            .is_some()
                    })
                })
        })
}

pub(super) fn elect(
    engine: &mut MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    source: ObjectId,
    ordinal: u32,
) -> MagicOutcome {
    let Some(text) = candidate(engine, subject, source, ordinal) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    if choices
        .splices()
        .iter()
        .any(|text| text.announcement_source == Some(source))
    {
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let mut selected = choices.clone();
    selected.extras_mut().splices.push(text.clone());
    let groups = engine.legal_target_groups_for_subject_with_choices(subject, &selected);
    if groups.iter().any(|group| {
        group.legal_targets.len() < usize::try_from(group.minimum).unwrap_or(usize::MAX)
    }) {
        return rejected(CommandRejection::NoLegalTargets);
    }
    let Some(pending) = engine.in_flight.as_mut() else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let meta = pending.meta;
    if let Err(error) = pending.record_splice(text) {
        return faulted(error);
    }
    if groups.len() > choices.target_groups.len() {
        // The issued decision declares the complete expanded target list.
        // Do not append its answers to the host targets elected before splice.
        selected.target_groups.clear();
        selected.divisions.clear();
        return engine.suspend_for_target_with_choices(meta, subject, &groups, selected);
    }
    // A splice cost can give an opponent life, whom the payer now names.
    if let Some(outcome) = super::cost_recipient::ask(engine, meta, subject, &selected) {
        return outcome;
    }
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

pub(super) fn add_costs(
    engine: &MagicEngine,
    choices: &StackChoices,
    mut options: Vec<crate::cardpack::CostPaymentOption>,
) -> Option<Vec<crate::cardpack::CostPaymentOption>> {
    for text in choices.splices() {
        let face = engine.pack.catalog().face(text.face)?;
        let splice = face
            .splice
            .get(usize::try_from(text.ability_ordinal).ok()?)?;
        let added = engine
            .pack
            .locked_cost_payment_options(splice.cost, &choices.variables)?;
        options = options
            .into_iter()
            .flat_map(|base| {
                added.iter().filter_map(move |additional| {
                    let mut combined = base.clone();
                    combined
                        .requirements
                        .extend_from_slice(&additional.requirements);
                    combined.life = combined.life.checked_add(additional.life)?;
                    Some(combined)
                })
            })
            .collect();
    }
    Some(options)
}

pub(super) fn append_additional_costs(
    engine: &MagicEngine,
    choices: &StackChoices,
    costs: &mut Vec<vizier_content_magic::AdditionalCostDefinition>,
) -> Option<()> {
    for text in choices.splices() {
        let face = engine.pack.catalog().face(text.face)?;
        let splice = face
            .splice
            .get(usize::try_from(text.ability_ordinal).ok()?)?;
        costs.extend_from_slice(&splice.additional_costs);
    }
    Some(())
}

pub(super) fn lock(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &mut StackChoices,
) -> Option<Vec<ObjectId>> {
    let mut sources = Vec::new();
    if let Some(extras) = choices.extras.as_deref_mut() {
        for text in &mut extras.splices {
            let source = text.announcement_source?;
            if sources.contains(&source)
                || candidate(engine, subject, source, text.ability_ordinal)? != *text
            {
                return None;
            }
            sources.push(source);
            text.announcement_source = None;
        }
    }
    Some(sources)
}

pub(super) fn target_definitions<'a>(
    engine: &'a MagicEngine,
    choices: &StackChoices,
) -> Vec<&'a vizier_content_magic::TargetGroupDefinition> {
    choices
        .splices()
        .iter()
        .filter_map(|text| engine.pack.spell_ability_of_face(text.face))
        .flat_map(|ability| &ability.targets)
        .collect()
}

pub(super) fn target_groups(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
    groups: Vec<super::PendingTargetGroup>,
) -> Vec<super::PendingTargetGroup> {
    if choices.splices().is_empty() {
        return groups;
    }
    let Some(player) = caster(engine, subject) else {
        return groups;
    };
    append_target_groups(
        engine,
        player,
        &crate::state::ObjectReference::Live(subject.object()),
        choices,
        None,
        groups,
    )
}

pub(super) fn append_target_groups(
    engine: &MagicEngine,
    player: PlayerId,
    source: &crate::state::ObjectReference,
    choices: &StackChoices,
    colors: Option<vizier_content_magic::ColorSet>,
    mut groups: Vec<super::PendingTargetGroup>,
) -> Vec<super::PendingTargetGroup> {
    for text in choices.splices() {
        let Some(ability) = engine.pack.spell_ability_of_face(text.face) else {
            continue;
        };
        let offset = groups.len();
        let mut local = choices.clone();
        local.modes.clear();
        local.target_groups.clear();
        let added = engine.legal_target_groups_for_ability(
            ability,
            player,
            source,
            super::actions::TargetOfferBindings {
                observation: crate::game::query::TargetObservation::default(),
                variables: Some(&local.variables),
                modes: Some(&local.modes),
                choices: Some(&local),
                source_colors: colors,
            },
        );
        groups.extend(added.into_iter().map(|mut group| {
            group.id += u32::try_from(offset).expect("bounded target groups");
            group
        }));
    }
    groups
}

#[cfg(test)]
#[path = "splice_tests.rs"]
pub(crate) mod tests;

pub(super) fn invocation<'a>(
    engine: &'a MagicEngine,
    object: ObjectId,
    spell: &crate::state::SpellState,
) -> Option<&'a vizier_content_magic::AbilityDefinition> {
    spell
        .choices
        .splices()
        .iter()
        .filter_map(|text| engine.pack.spell_ability_of_face(text.face))
        .find(|ability| ability.primary_program() == Some(spell.program))
        .or_else(|| engine.spell_ability(object))
}

impl MagicEngine {
    pub(super) fn splice_invocation(
        &self,
        object: ObjectId,
        spell: &crate::state::SpellState,
    ) -> Option<&vizier_content_magic::AbilityDefinition> {
        invocation(self, object, spell)
    }
}
