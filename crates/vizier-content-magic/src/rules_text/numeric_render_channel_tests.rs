use crate::rules_text::AbilitySource;
use crate::{AbilityKind, AbilityOwner, ActivationSourceDisposition, load_cardpack};

use super::append_damage_source;

pub(crate) fn assert_discarded_channel_damage_source_renders_as_it() {
    let catalog = load_cardpack(include_bytes!(
        "../../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("supported playtest cardpack")
    .catalog;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .expect("creature type");
    let aura = catalog.registries.subtypes.id_for("Aura");
    let face = catalog
        .faces
        .iter()
        .find(|face| {
            face.type_line.card_types.contains(&creature)
                && !aura.is_some_and(|aura| face.type_line.subtypes.contains(&aura))
                && face.abilities.iter().any(|id| {
                    catalog
                        .ability(*id)
                        .is_some_and(|ability| ability.activation.is_some())
                })
        })
        .expect("supported activated creature face");
    let card_name = catalog.card(face.card).expect("owning card").name;
    let source = AbilitySource {
        id: AbilityOwner::Face(face.id),
        name: face.name,
        card_name,
        type_line: &face.type_line,
        abilities: &face.abilities,
        render_budget: None,
        token_depth: 0,
    };
    let mut ability = face
        .abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .find(|ability| ability.kind == AbilityKind::Activated && ability.activation.is_some())
        .expect("activated ability")
        .clone();
    ability
        .activation
        .as_mut()
        .expect("activation")
        .source_counter_cost = None;
    let render = |ability: &crate::AbilityDefinition| {
        let mut output = crate::rules_text::fragments::TokenBuilder::default();
        append_damage_source(&mut output, &catalog, source, ability);
        output
            .finish()
            .iter()
            .fold(String::new(), |mut text, token| {
                text.push_str(&token.plain_text(&catalog).expect("plain text"));
                text
            })
    };

    ability
        .activation
        .as_mut()
        .expect("activation")
        .source_disposition = ActivationSourceDisposition::None;
    assert_eq!(render(&ability), "This creature");
    ability
        .activation
        .as_mut()
        .expect("activation")
        .source_disposition = ActivationSourceDisposition::Discard;
    assert_eq!(render(&ability), "It");
    ability.kind = AbilityKind::Spell;
    assert_eq!(
        render(&ability),
        crate::rules_text::RulesTextToken::CardName(card_name)
            .plain_text(&catalog)
            .expect("card name")
    );
}
