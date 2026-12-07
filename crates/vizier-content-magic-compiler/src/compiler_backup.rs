//! Printed clause order is settled once here; execution uses typed grants only.
use crate::{AbilityAst, AbilitySpec, CardCoverage, CompiledAbility, EffectSpec};
use vizier_rules::Program;

pub(crate) fn ability(
    amount: i64,
    keywords: Vec<crate::GrantedKeyword>,
    abilities: Vec<u32>,
) -> AbilityAst {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::ZoneChange;
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Source;
    trigger.to_zone = Some(crate::AbilityZone::Battlefield);
    AbilityAst::TriggeredEffects {
        trigger: Box::new(trigger),
        active_zones: vec![crate::AbilityZone::Battlefield],
        targets: vec![crate::ability_spec::one(
            crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
        )],
        mode_choice: None,
        effects: vec![EffectSpec::Backup {
            amount,
            keywords,
            abilities,
        }],
        duration: None,
    }
}

pub(crate) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[CompiledAbility],
    coverage: &mut CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|word| word.eq_ignore_ascii_case("backup"))
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.backup")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 6,
            detail: "Backup requires its printed entry trigger".into(),
        });
    }
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Backup {
            amount,
            keywords,
            abilities,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(vizier_content_magic::backup::resolution_program(
        *amount,
        !keywords.is_empty() || !abilities.is_empty(),
    ))
}

pub(crate) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let [
        EffectSpec::Backup {
            keywords,
            abilities,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(
        keywords
            .iter()
            .map(|keyword| {
                crate::compiler_continuous_effect::constant_keyword_contribution_for_capture(
                    *keyword,
                    vizier_content_magic::backup::target_capture(),
                )
            })
            .chain(
                abilities.iter().map(|ordinal| {
                    crate::compiler_ability_grant::independent_contribution(*ordinal)
                }),
            )
            .collect(),
    )
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Backup {
        amount,
        keywords,
        abilities,
    } = effect
    else {
        return false;
    };
    hash.bytes(b"backup-v1");
    hash.i64(*amount);
    hash.u32(u32::try_from(keywords.len()).expect("bounded keyword count"));
    for keyword in keywords {
        hash.i64(keyword.runtime_tag());
    }
    hash.u32(u32::try_from(abilities.len()).expect("bounded ability count"));
    for ordinal in abilities {
        hash.u32(*ordinal);
    }
    true
}

#[cfg(test)]
#[path = "compiler_backup_tests.rs"]
pub(crate) mod tests;
