//! Oracle's mutate alternative cost and permission to use it from a graveyard.

use crate::source::{MutateSpec, NormalizedCard};
use crate::{CardCoverage, Diagnostic, UnsupportedReason};

use crate::compiler::FrameSyntaxSubject;
use vizier_content_text::syntax::{SyntaxForm, SyntaxFormRegistry};

#[derive(PartialEq)]
pub(super) enum MutateDeclaration {
    Cost(crate::ManaCostExpr),
    GraveyardPermission,
}

impl MutateDeclaration {
    pub(super) fn subject(&self) -> FrameSyntaxSubject {
        match self {
            Self::Cost(_) => FrameSyntaxSubject::MutateCost,
            Self::GraveyardPermission => FrameSyntaxSubject::MutateGraveyardPermission,
        }
    }

    /// Records the declaration and returns whether it was already present.
    pub(super) fn insert(self, slot: &mut Option<MutateSpec>, coverage: &mut CardCoverage) -> bool {
        let spec = slot.get_or_insert_with(|| MutateSpec {
            mana_cost: crate::ManaCostExpr {
                symbols: Vec::new(),
            },
            from_graveyard: false,
        });
        let (syntax, duplicate) = match self {
            Self::Cost(symbols) => (
                "keyword.mutate_mana",
                !std::mem::replace(&mut spec.mana_cost, symbols)
                    .symbols
                    .is_empty(),
            ),
            Self::GraveyardPermission => (
                "casting.mutate_from_graveyard",
                std::mem::replace(&mut spec.from_graveyard, true),
            ),
        };
        coverage.syntax_forms.insert(syntax.to_owned());
        coverage.mechanic_ids.insert("casting.mutate".to_owned());
        duplicate
    }
}

pub(super) fn finish(card: &mut NormalizedCard, coverage: &mut CardCoverage) {
    let mut has_cost = false;
    for (index, face) in card.faces.iter().enumerate() {
        if let Some(spec) = &face.mutate {
            if spec.mana_cost.symbols.is_empty()
                || !face
                    .type_line
                    .card_types
                    .iter()
                    .any(|kind| kind == "Creature")
            {
                coverage.diagnostics.push(Diagnostic {
                    reason: UnsupportedReason::UnsupportedSyntax,
                    face: Some(index),
                    ability: None,
                    source_start: 0,
                    source_end: face.oracle_text.len(),
                    detail: "mutate requires a printed cost on a creature face".to_owned(),
                });
            } else {
                has_cost = true;
            }
        }
    }
    if !has_cost
        && (card.layout == crate::Layout::Mutate
            || card.keywords.iter().any(|keyword| keyword == "Mutate"))
    {
        coverage.diagnostics.push(Diagnostic {
            reason: UnsupportedReason::InvalidSource,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 0,
            detail: "mutate layout requires a printed mutate cost on a creature".to_owned(),
        });
    }
    if has_cost {
        card.keywords.retain(|keyword| keyword != "Mutate");
    }
}

pub(super) fn reject_structured_layout(card: &NormalizedCard, coverage: &mut CardCoverage) {
    if card.layout == crate::Layout::Mutate
        || card.keywords.iter().any(|keyword| keyword == "Mutate")
    {
        coverage.diagnostics.push(Diagnostic {
            reason: UnsupportedReason::InvalidSource,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 0,
            detail: "mutate must be compiled from its Oracle cost and permission".to_owned(),
        });
    }
}

pub(super) fn registered_clause_registry()
-> &'static vizier_content_text::syntax::SyntaxFormRegistry<()> {
    static REGISTRY: std::sync::OnceLock<SyntaxFormRegistry<()>> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| {
        SyntaxFormRegistry::<()>::new(vec![
            SyntaxForm {
                id: "mtg.frame.mutate.mana",
                mechanic: "casting.mutate",
                recognizer: (),
                fixtures: &["fixtures/cards/registered-frame-costs.jsonl"],
            },
            SyntaxForm {
                id: "mtg.frame.mutate.graveyard",
                mechanic: "casting.mutate",
                recognizer: (),
                fixtures: &["fixtures/cards/registered-frame-costs.jsonl"],
            },
        ])
        .expect("unique Mutate frame registrations with fixtures")
    })
}

pub(crate) fn syntax_inventory() -> Vec<vizier_content_text::syntax_evidence::Descriptor> {
    use vizier_content_text::syntax_evidence::descriptors;
    descriptors(registered_clause_registry())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn mutate_without_metadata_is_recognized_but_incomplete_wording_is_rejected() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000004141",
            "name": "Generic Mutable Subject", "layout": "normal", "mana_cost": "{4}{G}",
            "type_line": "Creature — Beast", "power": "2", "toughness": "3",
            "oracle_text": "Mutate {1}{G}"
        });
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset).expect("compile");
        assert_eq!(
            compiled.card.faces[0].mutate,
            Some(MutateSpec {
                mana_cost: crate::ManaCostExpr {
                    symbols: vec![
                        crate::ManaSymbol::Generic(1),
                        crate::ManaSymbol::Kind(crate::ManaKind::Green)
                    ]
                },
                from_graveyard: false,
            })
        );
        for (text, kind, layout) in [
            ("Mutate G", "Creature — Beast", "mutate"),
            ("Mutate {1}{G}", "Sorcery", "normal"),
            ("", "Creature — Beast", "mutate"),
            (
                "You may cast this card from your graveyard using its mutate ability.",
                "Creature — Beast",
                "normal",
            ),
            ("Mutate {1}{G}\nMutate {2}{G}", "Creature — Beast", "normal"),
        ] {
            let mut changed = source.clone();
            changed["oracle_text"] = text.into();
            changed["type_line"] = kind.into();
            changed["layout"] = layout.into();
            assert!(
                crate::compile_json_line(&changed.to_string(), &ruleset).is_err(),
                "{text}"
            );
        }
    }

    pub(crate) fn mutate_cost_and_graveyard_permission_are_typed_and_rendered() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000004140","name":"Generic Mutating Beast","layout":"mutate","mana_cost":"{4}{G}","type_line":"Creature — Beast","power":"3","toughness":"4","oracle_text":"Mutate {2}{U/B}{G}{G} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nTrample\nYou may cast this card from your graveyard using its mutate ability.","keywords":["Mutate","Trample"]}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("compile");
        let spec = compiled.card.faces[0].mutate.as_ref().expect("mutate");
        assert!(spec.from_graveyard);
        assert_eq!(
            spec.mana_cost.symbols,
            [
                crate::ManaSymbol::Generic(2),
                crate::ManaSymbol::Hybrid(crate::ManaKind::Blue, crate::ManaKind::Black),
                crate::ManaSymbol::Kind(crate::ManaKind::Green),
                crate::ManaSymbol::Kind(crate::ManaKind::Green),
            ],
        );
        let return_source = source.replace("You may cast this card from your graveyard using its mutate ability.", "Whenever this creature deals combat damage to a player, return target creature card with mutate from your graveyard to your hand.");
        let return_compiled =
            crate::compile_json_line(&return_source, &ruleset).expect("compile mutate return");
        assert!(
            return_compiled.coverage.diagnostics.is_empty(),
            "{:?}",
            return_compiled.coverage.diagnostics
        );
        let return_evidence = crate::draft_evidence(&[return_compiled]).expect("return evidence");
        let return_bytes = crate::compile_cardpack_artifact(&return_source, &return_evidence)
            .expect("encode return");
        let return_loaded = crate::load_cardpack(&return_bytes).expect("decode return");
        let return_rendered =
            crate::RulesTextRenderer::new(&return_loaded.catalog, crate::ReminderPolicy::None)
                .render_card(return_loaded.catalog.cards[0].id)
                .plain_text(&return_loaded.catalog)
                .expect("render return");
        assert!(
            return_rendered.contains(
                "return target creature card with mutate from your graveyard to your hand."
            ),
            "{return_rendered}"
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_cardpack_artifact(source, &evidence).expect("encode");
        let loaded = crate::load_cardpack(&bytes).expect("decode");
        let face = &loaded.catalog.faces[0];
        let spec = face.mutate.expect("typed mutate");
        assert!(spec.from_graveyard);
        assert_ne!(spec.cost, face.mana_cost);
        let rendered = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id)
            .plain_text(&loaded.catalog)
            .expect("render");
        assert_eq!(
            rendered,
            "Mutate {2}{U/B}{G}{G}\nTrample\nYou may cast this card from your graveyard using its mutate ability."
        );
    }

    pub(crate) fn mutate_evidence_commits_the_typed_cost_and_permission() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000004142","name":"Generic Typed Mutant","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Beast","power":"2","toughness":"2","oracle_text":"Mutate {G}"}"#;
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(source, &ruleset).expect("compile");
        let original = compiled.structured_evidence_hash();
        let mut changed = compiled.clone();
        changed.card.faces[0]
            .mutate
            .as_mut()
            .expect("mutate")
            .from_graveyard = true;
        assert_ne!(original, changed.structured_evidence_hash());
        changed = compiled.clone();
        changed.card.faces[0]
            .mutate
            .as_mut()
            .expect("mutate")
            .mana_cost
            .symbols = vec![crate::ManaSymbol::Kind(crate::ManaKind::Blue)];
        assert_ne!(original, changed.structured_evidence_hash());
    }
}
