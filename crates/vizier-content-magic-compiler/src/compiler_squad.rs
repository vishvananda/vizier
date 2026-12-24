//! Squad: repeated additional costs and an entry trigger capturing that instance's count.
use crate::compiler_copy_token::{CopyTokenException, CopyTokenSpec};
use crate::{AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, SquadCost};
use vizier_rules::Program;

pub(super) fn payment(spec: &crate::AbilitySpec) -> Option<&SquadCost<crate::ManaCostExpr>> {
    let [
        EffectSpec::Primitive(EffectPrimitive::Copy {
            copy:
                CopyTokenSpec {
                    exception: CopyTokenException::Squad(cost),
                    ..
                },
            ..
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(cost)
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::Copy {
            copy:
                CopyTokenSpec {
                    exception: CopyTokenException::Squad(_),
                    ..
                },
            subject: EffectRecipient::Source,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(vizier_content_magic::squad_program::program())
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(EffectPrimitive::Copy {
        copy:
            CopyTokenSpec {
                exception: CopyTokenException::Squad(cost),
                ..
            },
        ..
    }) = effect
    else {
        return false;
    };
    hash.bytes(b"squad-source-copy-v1");
    // Binary cost-operand form inside the namespaced copy shape, not an effect tag.
    match cost {
        SquadCost::Mana(cost) => {
            hash.bool(true);
            crate::hash::hash_mana_cost(hash, cost);
        }
        SquadCost::ExileGraveyard(count) => {
            hash.bool(false);
            hash.u32(u32::from(*count));
        }
    }
    true
}

pub(super) fn finish(card: &mut crate::source::NormalizedCard, coverage: &mut crate::CardCoverage) {
    if coverage.mechanic_ids.contains("squad") {
        card.keywords.retain(|k| k != "Squad");
    } else if card.keywords.iter().any(|k| k == "Squad") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 5,
            detail: "Squad requires its printed additional cost".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_squad_tests.rs"]
pub(crate) mod tests;
