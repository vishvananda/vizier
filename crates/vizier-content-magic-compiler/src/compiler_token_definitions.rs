use std::collections::BTreeMap;

use super::{CompiledAbility, LowerRequest, lower_and_record, normalize_structured_ast};
use crate::token_key::TokenKey;
use crate::{AbilitySpec, CardCoverage, Diagnostic, TokenSpec, UnsupportedReason};
use vizier_rules::Ruleset;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledToken {
    pub spec: TokenSpec,
    pub abilities: Vec<CompiledAbility>,
}

/// The node-lowered abilities that replace a declaration when its token
/// definition is compiled.
#[derive(Clone, Copy, Default)]
struct Links<'a> {
    #[cfg(feature = "oracle-grammar")]
    nodes: Option<&'a crate::oracle_node::TokenLinks>,
    #[cfg(not(feature = "oracle-grammar"))]
    nodes: std::marker::PhantomData<&'a ()>,
}

enum DefinitionState {
    // Absence from the request map is Unseen.
    InProgress,
    Complete(Box<CompiledToken>),
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DefinitionError {
    Cycle,
    PreviouslyFailed,
    Conflict,
    InvalidBody(&'static str),
}

impl DefinitionError {
    const fn detail(self) -> &'static str {
        match self {
            Self::Cycle => "recursive token definition",
            Self::PreviouslyFailed => "token definition previously failed",
            Self::Conflict => "conflicting token definition semantics",
            Self::InvalidBody(detail) => detail,
        }
    }
}

impl From<&'static str> for DefinitionError {
    fn from(detail: &'static str) -> Self {
        Self::InvalidBody(detail)
    }
}

pub(super) fn compile(
    abilities: &[CompiledAbility],
    ruleset: &Ruleset,
    coverage: &mut CardCoverage,
    #[cfg(feature = "oracle-grammar")] links: Option<&crate::oracle_node::TokenLinks>,
) -> Vec<CompiledToken> {
    let links = Links {
        #[cfg(feature = "oracle-grammar")]
        nodes: links,
        #[cfg(not(feature = "oracle-grammar"))]
        nodes: std::marker::PhantomData,
    };
    let mut definitions = BTreeMap::new();
    for ability in abilities {
        for token in ability.referenced_tokens() {
            let result = validate_nesting(token, 0)
                .map_err(DefinitionError::from)
                .and_then(|()| {
                    request(
                        token,
                        ruleset,
                        coverage,
                        &mut definitions,
                        links,
                        ability.face_index,
                    )
                });
            if let Err(detail) = result {
                coverage.diagnostics.push(Diagnostic {
                    reason: UnsupportedReason::InvalidSource,
                    face: usize::try_from(ability.face_index).ok(),
                    ability: usize::try_from(ability.ordinal).ok(),
                    source_start: 0,
                    source_end: 0,
                    detail: format!("token {}: {}", token.name, detail.detail()),
                });
            }
        }
    }
    definitions
        .into_values()
        .filter_map(|state| match state {
            DefinitionState::Complete(token) => Some(*token),
            DefinitionState::InProgress | DefinitionState::Failed => None,
        })
        .collect()
}

fn validate_nesting(token: &TokenSpec, depth: usize) -> Result<(), &'static str> {
    if depth >= 16 || token.abilities.len() > 1024 {
        return Err("token body exceeds the bounded definition expansion");
    }
    if let Some(back) = &token.transform_into {
        validate_nesting(back, depth + 1)?;
    }
    for ast in &token.abilities {
        validate_granted_nesting(ast, depth)?;
        for nested in AbilitySpec::from_ast(ast).referenced_tokens() {
            validate_nesting(nested, depth + 1)?;
        }
    }
    Ok(())
}

fn validate_granted_nesting(ast: &crate::AbilityAst, depth: usize) -> Result<(), &'static str> {
    if depth >= 16 {
        return Err("granted ability exceeds the bounded definition expansion");
    }
    if let crate::AbilityAst::StaticGrantAbility { granted, .. } = ast {
        validate_granted_nesting(granted, depth + 1)?;
        for nested in AbilitySpec::from_ast(granted).referenced_tokens() {
            validate_nesting(nested, depth + 1)?;
        }
    }
    Ok(())
}

fn request(
    token: &TokenSpec,
    ruleset: &Ruleset,
    coverage: &mut CardCoverage,
    definitions: &mut BTreeMap<TokenKey, DefinitionState>,
    links: Links<'_>,
    source_face: u32,
) -> Result<(), DefinitionError> {
    let key = TokenKey::new(token);
    match definitions.get(&key) {
        Some(DefinitionState::InProgress) => return Err(DefinitionError::Cycle),
        Some(DefinitionState::Failed) => return Err(DefinitionError::PreviouslyFailed),
        Some(DefinitionState::Complete(compiled)) => {
            return (compiled.spec == crate::token_key::definition_spec(token))
                .then_some(())
                .ok_or(DefinitionError::Conflict);
        }
        None => {}
    }
    if definitions.len() >= 1024 {
        return Err("token definitions exceed the bounded definition expansion".into());
    }
    definitions.insert(key.clone(), DefinitionState::InProgress);
    let result = compile_body(token, ruleset, coverage, definitions, links, source_face);
    match result {
        Ok(abilities) => {
            definitions.insert(
                key,
                DefinitionState::Complete(Box::new(CompiledToken {
                    spec: crate::token_key::definition_spec(token),
                    abilities,
                })),
            );
            Ok(())
        }
        Err(detail) => {
            definitions.insert(key, DefinitionState::Failed);
            Err(detail)
        }
    }
}

fn compile_body(
    token: &TokenSpec,
    ruleset: &Ruleset,
    coverage: &mut CardCoverage,
    definitions: &mut BTreeMap<TokenKey, DefinitionState>,
    links: Links<'_>,
    source_face: u32,
) -> Result<Vec<CompiledAbility>, DefinitionError> {
    crate::compiler_token::normalize_token(token)?;
    let previous_errors = coverage.diagnostics.len();
    let mut abilities = Vec::new();
    for (ordinal, ast) in token.abilities.iter().enumerate() {
        #[cfg(feature = "oracle-grammar")]
        if let Some(nodes) = links.nodes
            && let Some(ability) = nodes.compile(
                token,
                ordinal,
                usize::try_from(source_face).map_err(|_| "source face exceeds platform size")?,
                ruleset,
            )?
        {
            abilities.push(ability);
            continue;
        }
        let ast = normalize_structured_ast(ast)?;
        if AbilitySpec::from_ast(&ast).kind == crate::AbilityKind::Spell
            && !matches!(&ast, crate::AbilityAst::SpellEffects(spell) if spell.effects == [crate::EffectSpec::AuraAttachment])
        {
            return Err(
                "a creature token body must contain permanent abilities, not spell instructions"
                    .into(),
            );
        }
        let (syntax, mechanic) = if ast
            == crate::compiler_triggers::source_attacks_schedule_sacrifice()
            && token
                .abilities
                .get(ordinal + 1)
                .is_some_and(|block| block == &crate::compiler_static::source_cant_block().0)
        {
            ("keyword.decayed", "keyword.decayed")
        } else {
            token_ability_metadata(&ast)
        };
        let request = LowerRequest {
            ast,
            syntax,
            mechanic,
            source: syntax.to_owned(),
            face: usize::try_from(source_face).map_err(|_| "source face exceeds platform size")?,
            ability: ordinal,
        };
        lower_and_record(request, ruleset, &mut abilities, coverage);
    }
    if coverage.diagnostics.len() != previous_errors {
        return Err("token ability failed verification".into());
    }
    if let Some(back) = &token.transform_into {
        request(back, ruleset, coverage, definitions, links, source_face)?;
    }
    for ability in &abilities {
        for nested in ability.referenced_tokens() {
            request(nested, ruleset, coverage, definitions, links, source_face)?;
        }
    }
    Ok(abilities)
}

fn token_ability_metadata(ast: &crate::AbilityAst) -> (&'static str, &'static str) {
    if let crate::AbilityAst::ActivatedEffects {
        targets,
        effects,
        additional_costs,
        mode_choice: None,
        duration: Some(crate::EffectDuration::UntilEndOfTurn),
        ..
    } = ast
        && targets.len() == 1
        && additional_costs.is_empty()
        && matches!(
            effects.as_slice(),
            [crate::EffectSpec::Pump {
                recipient: crate::EffectRecipient::Target,
                ..
            }]
        )
    {
        return ("activated.target_pump", "continuous.pump_until_end_of_turn");
    }
    crate::compiler_structured::structured_metadata(ast)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definition_requests_fail_closed_on_recursion_and_reuse_failure_state() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let mut coverage = crate::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Any Artifact","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
            &ruleset,
        ).expect("coverage context").coverage;
        let mut token =
            crate::compiler_token::creature_token("Insect Token", Vec::new(), &["Insect"], 1, 1);
        token
            .permanent_types
            .insert(0, crate::PermanentType::Artifact);
        token.keywords.push(crate::GrantedKeyword::Flying);
        let key = TokenKey::new(&token);
        let mut definitions = BTreeMap::from([(key.clone(), DefinitionState::InProgress)]);
        assert_eq!(
            request(
                &token,
                &ruleset,
                &mut coverage,
                &mut definitions,
                Links::default(),
                0
            ),
            Err(DefinitionError::Cycle)
        );
        definitions.insert(key, DefinitionState::Failed);
        assert_eq!(
            request(
                &token,
                &ruleset,
                &mut coverage,
                &mut definitions,
                Links::default(),
                0
            ),
            Err(DefinitionError::PreviouslyFailed)
        );
        assert!(
            coverage.diagnostics.is_empty(),
            "failed bodies are not recompiled"
        );
    }
}
