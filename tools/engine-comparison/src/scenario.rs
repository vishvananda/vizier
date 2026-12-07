use serde::Deserialize;

#[derive(Deserialize)]
pub struct Scenario {
    pub name: String,
    pub deck_size: usize,
    pub decks: [Deck; 2],
    pub actions: Vec<Action>,
    pub expected_life: [i64; 2],
}

#[derive(Deserialize)]
pub struct Deck {
    top: Vec<String>,
    fill: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Main {
        turn: u64,
        player: u32,
    },
    Land {
        player: u32,
    },
    Bear {
        player: u32,
    },
    BoltPlayer {
        player: u32,
    },
    BoltBear {
        player: u32,
    },
    Attack {
        player: u32,
    },
    Check {
        life: [i64; 2],
        battlefield: [usize; 2],
    },
}

impl Scenario {
    pub fn load() -> Self {
        serde_json::from_str(include_str!("../scenario.json")).unwrap()
    }

    pub fn deck(&self, player: usize) -> Vec<String> {
        let mut cards = self.decks[player].top.clone();
        assert!(cards.len() <= self.deck_size);
        cards.resize(self.deck_size, self.decks[player].fill.clone());
        cards
    }

    pub fn cantrip_script(&self) -> String {
        let mut text = String::new();
        for p in 0..2 {
            text += &format!("[Bot{} Deck]\n{}\n\n", p + 1, self.deck(p).join("\n"));
        }
        text += "[Actions]\n";
        for action in &self.actions {
            text += &match *action {
                Action::Main { turn, player } => format!("[T{turn} Bot{player}.Main1]\n"),
                Action::Land { player } => format!("Bot{player}.Hand.{}.Play\n", land(player)),
                Action::Bear { player } => {
                    format!(
                        "Bot{player}.Battlefield.Forest.Activate\nBot{player}.Battlefield.Forest.Activate\nBot{player}.Hand.Grizzly Bears.Cast\nBot{player}.Pass\n"
                    )
                }
                Action::BoltPlayer { player } => format!(
                    "Bot{player}.Battlefield.Mountain.Activate\nBot{player}.Hand.Lightning Bolt.Cast(Bot{})\nBot{player}.Pass\n",
                    3 - player
                ),
                Action::BoltBear { player } => format!(
                    "Bot{player}.Battlefield.Mountain.Activate\nBot{player}.Hand.Lightning Bolt.Cast(Bot{}.Battlefield.Grizzly Bears)\nBot{player}.Pass\n",
                    3 - player
                ),
                Action::Attack { player } => {
                    format!("Bot{player}.Attack(Grizzly Bears > Bot{})\n", 3 - player)
                }
                Action::Check { life, battlefield } => (0..2)
                    .map(|p| {
                        format!(
                            "? Bot{}.Life = {}\n? Bot{}.Battlefield.Count = {}\n",
                            p + 1,
                            life[p],
                            p + 1,
                            battlefield[p]
                        )
                    })
                    .collect(),
            };
        }
        text += "\n[Expect]\n";
        for p in 0..2 {
            text += &format!("Bot{}.Life = {}\n", p + 1, self.expected_life[p]);
        }
        text
    }
}

pub fn land(player: u32) -> &'static str {
    if player == 1 { "Mountain" } else { "Forest" }
}
