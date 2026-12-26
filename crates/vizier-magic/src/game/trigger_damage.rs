use super::prevention::DamageResolution;
use super::{EngineFault, MagicEngine};
use crate::state::{DamageEvent, DamageRecipient, DamageSourceAssignment, ObjectReference};

pub(super) fn resolve(
    engine: &MagicEngine,
    source: &ObjectReference,
    recipients: Vec<DamageRecipient>,
) -> Result<DamageResolution, EngineFault> {
    resolve_assignments(engine, source, recipients, Vec::new())
}

pub(super) fn resolve_assignments(
    engine: &MagicEngine,
    source: &ObjectReference,
    recipients: Vec<DamageRecipient>,
    mut assignments: Vec<DamageSourceAssignment>,
) -> Result<DamageResolution, EngineFault> {
    if recipients.is_empty() && assignments.is_empty() {
        return Ok(DamageResolution::Complete {
            damage: None,
            mutations: Vec::new(),
        });
    }
    if !recipients.is_empty() {
        assignments.push(DamageSourceAssignment {
            source: source.clone(),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients,
            exceptions: crate::state::DamageExceptions::default(),
        });
    }
    engine.damage_after_prevention(DamageEvent {
        results: Vec::new(),
        assignments,
        prevention: Vec::new(),
    })
}

pub(super) fn proposal(source: &ObjectReference, recipients: Vec<DamageRecipient>) -> DamageEvent {
    DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: source.clone(),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients,
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    }
}
