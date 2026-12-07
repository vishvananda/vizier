//! Shared Oracle attachment grants exercise the production compiler and evaluator.
use crate::ExecutionPath;

#[test]
fn assert_attachment_damage_contracts() {
    macro_rules! fixture {
        ($name:literal) => {
            (
                $name,
                include_str!(concat!(
                    "../../../compliance/cases/foundation/05-effects/",
                    $name,
                    ".mtg"
                )),
                include_str!(concat!(
                    "../../../compliance/cases/foundation/05-effects/",
                    $name,
                    ".check"
                )),
            )
        };
    }
    let fixtures = [
        fixture!("attached-opponent-combat-draw-accept"),
        fixture!("attached-combat-graveyard-return-accept"),
        fixture!("attached-death-return-shrouded-host"),
        fixture!("attached-opponent-combat-draw-controller-and-decline"),
        fixture!("attached-combat-graveyard-return-decline"),
        fixture!("attached-combat-graveyard-return-rejects-opponents-card"),
        fixture!("attached-combat-triggers-ignore-noncombat"),
        fixture!("attached-damage-bounce-recipient-owner"),
        fixture!("attached-damage-bounce-rejects-other-controller"),
        fixture!("attached-death-return-non-aura-upkeep"),
        fixture!("attached-damage-control-simultaneous-recipients"),
        fixture!("attached-damage-control-ignores-players"),
        fixture!("attached-damage-control-lethal-recipient"),
        fixture!("attached-damage-control-source-leaves-pending"),
        fixture!("attached-end-step-damage-retains-player"),
        fixture!("attached-end-step-damage-source-leaves"),
        fixture!("attached-combat-toughness-ends-with-source"),
        fixture!("attached-attack-requirement-rejects-omission"),
        fixture!("attached-attack-requirement-allows-unable"),
        fixture!("attached-attack-requirement-ends-with-source"),
        fixture!("attached-tap-damage-repeated-state-changes"),
        fixture!("attached-damage-control-repeated-recipients"),
        fixture!("attached-damage-control-ends-with-source"),
        fixture!("attached-combat-toughness-blocker"),
        fixture!("attached-combat-toughness-rejects-power-total"),
        fixture!("attached-end-step-damage-attacked"),
        fixture!("attached-end-step-damage-other-controller"),
        fixture!("source-power-damage"),
        fixture!("source-power-damage-reentered"),
        fixture!("attached-source-damage"),
        fixture!("attached-source-damage-reattached"),
        fixture!("attached-subtype-damage-grant"),
        fixture!("attached-haste-damage-grant"),
        fixture!("attached-subtype-damage-rejects-nonwizard"),
        fixture!("attached-damage-rejects-summoning-sickness"),
        fixture!("attached-damage-ready-creature-control"),
        fixture!("attached-source-damage-rejects-ground"),
        fixture!("attached-source-damage-rejects-player"),
        fixture!("attached-source-damage-requires-red"),
        fixture!("attached-source-damage-rejects-opponents-creature"),
        fixture!("source-power-damage-nonpositive"),
    ];
    assert_attachment_damage_fixtures(&fixtures);
}

#[test]
fn hypothetical_attached_source_damage_requires_a_selected_discard() {
    assert_attachment_damage_fixtures(&[
        (
            "attached-source-damage-discard-cost",
            include_str!("testdata/attached-source-damage-discard-cost.mtg"),
            include_str!("testdata/attached-source-damage-discard-cost.check"),
        ),
        (
            "attached-source-damage-requires-discard",
            include_str!("testdata/attached-source-damage-requires-discard.mtg"),
            include_str!("testdata/attached-source-damage-requires-discard.check"),
        ),
    ]);
}

#[test]
fn source_power_damage_preserves_blight_cost_and_lifelink() {
    assert_attachment_damage_fixtures(&[(
        "source-power-damage-blight-cost",
        include_str!("testdata/source-power-damage-blight-cost.mtg"),
        include_str!("testdata/source-power-damage-blight-cost.check"),
    )]);
}

fn assert_attachment_damage_fixtures(fixtures: &[(&str, &str, &str)]) {
    let sources = fixtures
        .iter()
        .map(|(_, source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).expect("focused Aura pack");
    for &(name, source, expected) in fixtures {
        let result = run(source.as_bytes(), name, ExecutionPath::Native);
        let code = u8::from(expected.starts_with("illegal;"));
        assert_eq!(
            result.code,
            code,
            "{name}: {}",
            String::from_utf8_lossy(&result.output)
        );
        let recipient = run(source.as_bytes(), name, ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            code,
            "recipient {name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if code == 0 {
            assert_eq!(
                recipient.output, result.output,
                "recipient observations: {name}"
            );
        }
        if code == 0 {
            let observation = String::from_utf8(result.output).expect("observation");
            for fact in expected
                .lines()
                .filter(|line| !line.is_empty() && *line != "legal;")
            {
                if let Some(key) = fact.strip_suffix(" = absent;") {
                    let prefix = format!("{key} =");
                    assert!(
                        !observation.lines().any(|line| line.starts_with(&prefix)),
                        "{name}: unexpected {key}\n{observation}"
                    );
                    continue;
                }
                assert!(
                    observation.lines().any(|line| line == fact),
                    "{name}: missing {fact}\n{observation}"
                );
            }
        }
    }
}
