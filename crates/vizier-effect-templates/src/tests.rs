use crate::document::{Context, Document, Plan, Shape};
use crate::measure::{Compiler, Outcome, measure};
use std::collections::BTreeMap;

fn document(text: &str) -> Document {
    serde_json::from_str(text).unwrap()
}
fn mtg() -> Document {
    document(include_str!("../../../content/effect-templates/mtg.json"))
}
fn template<'a>(document: &'a Document, id: &str) -> &'a crate::document::Template {
    document
        .triggers
        .iter()
        .chain(&document.actions)
        .chain(&document.continuous)
        .find(|template| template.id == id)
        .unwrap()
}

#[test]
fn shipped_template_documents_validate() {
    mtg().validate().unwrap();
    let mut broken = mtg();
    broken.actions[0].slots[0].default = "99".into();
    assert!(broken.validate().is_err());
}

#[test]
fn renders_current_oracle_self_references_and_sentence_case() {
    let doc = mtg();
    let creature = &doc.contexts[0];
    let mut draw = doc.step(template(&doc, "draw"));
    draw.values.insert("amount".into(), "2".into());
    let enters = doc.step(template(&doc, "enters"));
    let damage = doc.step(template(&doc, "damage"));
    let triggered = Plan::Triggered {
        trigger: enters,
        actions: vec![draw.clone(), damage.clone()],
    };
    assert_eq!(
        doc.render(&triggered, creature, "Ember Warden"),
        "When this creature enters, draw two cards. It deals 2 damage to any target."
    );
    let activated = Plan::Activated {
        cost: "Sacrifice {self}",
        actions: vec![damage.clone()],
        restriction: "Activate only as a sorcery.",
    };
    assert_eq!(
        doc.render(&activated, creature, "Ember Warden"),
        "Sacrifice this creature: This creature deals 2 damage to any target. Activate only as a sorcery."
    );
    let spell = &doc.contexts[2];
    assert_eq!(
        doc.render(&Plan::Spell(vec![damage, draw]), spell, "Ember Bolt"),
        "Ember Bolt deals 2 damage to any target. Draw two cards."
    );
    let mut pump = doc.step(template(&doc, "pump"));
    pump.values.insert("toughness".into(), "-1".into());
    assert_eq!(
        doc.render(&Plan::Spell(vec![pump]), spell, "X"),
        "Target creature gets +2/-1 until end of turn."
    );
    assert_eq!(
        doc.render(&Plan::Keyword("Flying"), creature, "X"),
        "Flying"
    );
}

/// Accepts only texts containing "a card" and records every request.
struct Fake(Vec<(String, Shape, String)>);
impl Compiler for Fake {
    fn identity(&self) -> BTreeMap<String, String> {
        BTreeMap::from([("game".into(), "fake".into())])
    }
    fn compile(&mut self, context: &Context, shape: Shape, text: &str) -> Outcome {
        self.0.push((context.id.clone(), shape, text.into()));
        Outcome {
            accepted: text.contains("a card"),
            ..Outcome::default()
        }
    }
}

#[test]
fn measurement_keys_each_frame_and_records_accepted_slot_values() {
    let doc = mtg();
    let mut fake = Fake(Vec::new());
    let measured = measure(&doc, &mut fake);
    assert_eq!(measured.compiler["game"], "fake");
    let draw = &measured.actions["draw"];
    assert_eq!(
        draw.keys().cloned().collect::<Vec<_>>(),
        [
            "artifact/activated",
            "artifact/triggered",
            "creature/activated",
            "creature/triggered",
            "spell/spell"
        ]
    );
    assert!(draw["spell/spell"].accepted);
    assert_eq!(draw["spell/spell"].values["amount"], ["1"]);
    assert_eq!(
        draw["creature/triggered"].text,
        "When this creature enters, draw a card."
    );
    // Triggers are measured with the first action at its default.
    assert!(measured.triggers["dies"]["creature/triggered"].accepted);
    // Spells admit no triggered frame.
    assert!(
        measured
            .triggers
            .values()
            .flat_map(BTreeMap::keys)
            .all(|key| !key.starts_with("spell/"))
    );
    assert!(measured.keywords.keys().all(|keyword| {
        measured.keywords[keyword]
            .keys()
            .all(|key| key == "creature/keyword")
    }));
    // The default value is reused rather than compiled twice.
    let draws = fake
        .0
        .iter()
        .filter(|(context, shape, text)| {
            context == "spell" && *shape == Shape::Spell && text.starts_with("Draw")
        })
        .count();
    assert_eq!(draws, 5);
}

#[cfg(feature = "magic")]
#[test]
fn mtg_compiler_admits_a_basic_activated_draw() {
    let doc = mtg();
    let mut compiler = crate::mtg::MtgCompiler::new().unwrap();
    assert_eq!(
        compiler.identity()["compiler_hash"],
        vizier_content_text::evidence::format_hash(
            vizier_content_magic_compiler::OracleGrammarCompiler::compiler_hash(),
        )
    );
    let outcome = compiler.compile(&doc.contexts[0], Shape::Activated, "{T}: Draw a card.");
    assert!(outcome.accepted, "{:?}", outcome.refusal);
    assert_eq!(outcome.canonical.as_deref(), Some("{T}: Draw a card."));
    assert!(outcome.syntax.is_some());
    let keyword = compiler.compile(&doc.contexts[0], Shape::Keyword, "Flying");
    assert_eq!(keyword.canonical.as_deref(), Some("Flying"));
}

#[test]
fn documents_are_refused_by_another_games_exporter() {
    let text = include_str!("../../../content/effect-templates/mtg.json");
    assert!(crate::parse(text, "mtg").is_ok());
    assert!(matches!(
        crate::parse(text, "other"),
        Err(crate::ExportError::Game { found, expected }) if found == "mtg" && expected == "other"
    ));
}

#[test]
fn composite_costs_print_in_oracle_order_with_repeated_symbols() {
    use crate::document::{CostChoice, render_cost};
    let doc = mtg();
    let part = |id: &str| doc.cost_parts.iter().find(|part| part.id == id).unwrap();
    let choice = |id: &str, value: &str, count: u8| {
        let part = part(id);
        CostChoice {
            part,
            choice: part
                .values
                .iter()
                .find(|choice| choice.value == value)
                .unwrap(),
            count,
        }
    };
    let cost = render_cost(&[
        choice("other", "Sacrifice {self}", 1),
        choice("life", "2", 1),
        choice("symbols", "R", 2),
        choice("tap", "T", 1),
        choice("generic", "2", 1),
    ]);
    assert_eq!(cost, "{2}{R}{R}, {T}, Pay 2 life, Sacrifice {self}");
    let plan = Plan::Activated {
        cost: &cost,
        actions: vec![doc.step(&doc.actions[0])],
        restriction: "",
    };
    assert_eq!(
        doc.render(&plan, &doc.contexts[0], "X"),
        "{2}{R}{R}, {T}, Pay 2 life, Sacrifice this creature: Draw a card."
    );
}

#[test]
fn cost_parts_are_measured_alone_and_combined() {
    let doc = mtg();
    let measured = measure(&doc, &mut Fake(Vec::new()));
    let symbols = &measured.cost_parts["symbols"]["creature/activated"];
    assert_eq!(symbols.values["value"].len(), 6);
    assert_eq!(symbols.text, "{W}: Draw a card.");
    let combined = &measured.cost_parts["combined"]["creature/activated"];
    assert_eq!(
        combined.text,
        "{1}{W}, {T}, Pay 1 life, Sacrifice this creature: Draw a card."
    );
    assert!(
        !measured
            .cost_parts
            .values()
            .any(|probes| probes.contains_key("spell/activated"))
    );
}
