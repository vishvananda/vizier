//! Partner abilities are typed permissions. "Partner with" also searches.
use crate::{CardDeckRestriction, OracleGrammarCompiler, PartnerAbility, default_ruleset};
use vizier_content_magic::bound_library_search::{announced_player_searches, supports_optional};

fn source(oracle_text: &str, keywords: &[&str]) -> crate::CardSource {
    let mut source = super::tests::probe_source("Creature — Human", oracle_text);
    source.keywords = keywords.iter().map(|word| (*word).to_owned()).collect();
    source
}

fn render(catalog: &vizier_content_magic::DefinitionCatalog) -> String {
    crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(catalog)
        .unwrap()
}

#[test]
fn plain_forms_are_permissions_without_abilities() {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = default_ruleset().unwrap();
    for (text, form) in [
        ("Partner", PartnerAbility::Partner),
        ("Partner—Character select", PartnerAbility::CharacterSelect),
        ("Partner—Father & son", PartnerAbility::FatherAndSon),
        ("Partner—Friends forever", PartnerAbility::FriendsForever),
        ("Partner—Survivors", PartnerAbility::Survivors),
    ] {
        let (path, result) = compiler.compile_with_path(&source(text, &["Partner"]), &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        assert!(card.abilities.is_empty(), "{text}");
        assert!(card.card.keywords.is_empty(), "{text}");
        assert_eq!(card.card.partner_with, None, "{text}");
        assert!(
            card.card
                .deck_restrictions
                .contains(&CardDeckRestriction::Partner(form)),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        assert_eq!(render(&catalog), text);
    }
}

#[test]
fn partner_with_keeps_the_name_and_gives_the_named_player_the_search() {
    let rules = default_ruleset().unwrap();
    let (path, result) = OracleGrammarCompiler::shared().unwrap().compile_with_path(
        &source(
            "Partner with Toothy, Imaginary Friend",
            &["Partner with", "Partner"],
        ),
        &rules,
    );
    assert_eq!(path, super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.card.keywords.is_empty());
    assert_eq!(
        card.card.partner_with.as_deref(),
        Some("Toothy, Imaginary Friend")
    );
    assert_eq!(card.abilities.len(), 1);
    assert_eq!(card.abilities[0].spec.kind, crate::AbilityKind::Triggered);
    assert!(card.abilities[0].trigger_optional);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let partner = catalog
        .registries
        .card_names
        .id_for("Toothy, Imaginary Friend")
        .unwrap();
    assert!(
        catalog.cards[0]
            .deck_restrictions
            .contains(&CardDeckRestriction::Partner(PartnerAbility::With(partner)))
    );
    let ability = catalog.abilities.iter().next().unwrap();
    let program = catalog
        .program(ability.programs.resolution.unwrap())
        .unwrap();
    assert!(announced_player_searches(&catalog, ability, program));
    assert!(supports_optional(&catalog, ability, program));
    assert_eq!(render(&catalog), "Partner with Toothy, Imaginary Friend");
}

#[test]
fn a_named_group_is_refused() {
    let rules = default_ruleset().unwrap();
    let (_, result) = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source("Partner—King and Queen", &["Partner"]), &rules);
    assert!(result.is_err(), "{result:?}");
}

#[test]
fn a_controller_cannot_decide_a_search_by_the_targeted_player() {
    use oracle_ir_grammar::model::ir;
    let player = ir::PlayerRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    let body = ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(0),
            operation: ir::Operation::Search {
                searcher: player.clone(),
                library_owner: player,
                top: None,
                choices: Vec::new(),
                also: Vec::new(),
                either: false,
                outside: false,
            },
        }],
    };
    let instruction = ir::Instruction::Optional {
        decider: ir::PlayerRef::AbilityController,
        body: body.clone(),
    };
    let mut scope = super::bindings::Scope {
        resolution: super::bindings::Resolution::Triggered,
        source_event: true,
        ..Default::default()
    };
    let mut lowering = super::context::Lowering::default();
    assert!(super::search::lower_optional(&mut lowering, &mut scope, &instruction, &body).is_err());
}

#[test]
fn only_the_targeted_searcher_of_their_own_library_decides() {
    use oracle_ir_grammar::model::ir;
    let player = || ir::PlayerRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    let search = |searcher, library_owner| ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(0),
            operation: ir::Operation::Search {
                searcher,
                library_owner,
                top: None,
                choices: Vec::new(),
                also: Vec::new(),
                either: false,
                outside: false,
            },
        }],
    };
    let decides = super::search::searcher_decides;
    assert!(decides(&player(), &search(player(), player())));
    assert!(!decides(
        &player(),
        &search(ir::PlayerRef::AbilityController, player())
    ));
    assert!(!decides(
        &ir::PlayerRef::AbilityController,
        &search(player(), player())
    ));
}
