//! CR 711 frames reuse ordinary typed abilities and characteristic contributions.
use crate::{AbilityAst, CardCoverage, EffectSpec};

pub(super) fn level_up(mut activation: crate::ActivationSpec) -> AbilityAst {
    activation.timing = crate::ActivationTiming::Sorcery;
    crate::ability_spec::activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::ChangeSourceCounters {
            counter: crate::CounterKind::Level,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }],
        None,
    )
}

pub(super) fn symbol(clause: &str) -> Option<(u32, Option<u32>)> {
    let mut cursor = crate::compiler_clause_parts::ClauseCursor::new(clause);
    cursor.take("LEVEL ").then_some(())?;
    let range = cursor.take_remaining();
    if let Some(minimum) = range.strip_suffix('+') {
        return Some((minimum.parse().ok()?, None));
    }
    let (minimum, maximum) = range.split_once('-').or_else(|| range.split_once('–'))?;
    let minimum = minimum.parse().ok()?;
    let maximum = maximum.parse().ok()?;
    (minimum <= maximum).then_some((minimum, Some(maximum)))
}

fn selected(effects: Vec<crate::StaticPermanentEffect>) -> AbilityAst {
    crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
        selector: crate::StaticPermanentSelector {
            permanent_types: Vec::new(),
            excluded_permanent_types: Vec::new(),
            subtypes: Vec::new(),
            supertype: None,
            color: None,
            color_negated: false,
            controller: crate::StaticControllerScope::Any,
            tapped: None,
            source_tapped: None,
            with_counter: None,
            attacking: false,
            blocking: false,
            object_relation: crate::StaticObjectRelation::Source,
        },
        effects,
    })
}
pub(super) fn band_stats(power: i64, toughness: i64) -> AbilityAst {
    selected(vec![crate::StaticPermanentEffect::SetBasePowerToughness {
        power,
        toughness,
    }])
}
pub(super) fn band_flags(flags: Vec<crate::GrantedKeyword>) -> AbilityAst {
    selected(
        flags
            .into_iter()
            .map(crate::StaticPermanentEffect::GrantKeyword)
            .collect(),
    )
}
pub(super) fn apply(card: &mut crate::NormalizedCard, coverage: &mut CardCoverage) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Level Up"))
        && !coverage.syntax_forms.contains("keyword.level_up")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedSyntax,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 0,
            detail: "Level Up metadata requires a printed level up ability".to_owned(),
        });
    }
    if card.layout == crate::Layout::Leveler
        || card.faces.iter().any(|face| {
            face.oracle_text
                .lines()
                .any(|line| line.starts_with("LEVEL "))
        })
    {
        let unconditional = card
            .faces
            .iter()
            .flat_map(|face| {
                face.oracle_text
                    .lines()
                    .take_while(|line| !line.starts_with("LEVEL "))
                    .flat_map(|line| line.split(','))
                    .map(|line| line.trim().to_ascii_lowercase())
            })
            .collect::<Vec<_>>();
        card.keywords
            .retain(|keyword| unconditional.contains(&keyword.to_ascii_lowercase()));
    } else {
        card.keywords
            .retain(|keyword| !keyword.eq_ignore_ascii_case("Level Up"));
    }
}

#[cfg(test)]
#[path = "compiler_leveler_tests.rs"]
pub(crate) mod tests;
