//! Seeded catalog sampling; every post-setup change uses the production engine.
use vizier_content_magic::CardDefId;
use vizier_core::{MatchId, PlayerId};
use vizier_magic::state::ZoneKind;
use vizier_magic::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup, PuzzleSetupError};

#[derive(Debug)]
pub enum SetupFailure {
    EmptyPool,
    AnteFocus,
    MissingBasic(&'static str),
    Engine(PuzzleSetupError),
}

impl std::fmt::Display for SetupFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyPool => formatter.write_str("empty card pool"),
            Self::AnteFocus => formatter.write_str("ante focus requires a different topology"),
            Self::MissingBasic(name) => write!(formatter, "missing {name}"),
            Self::Engine(error) => write!(formatter, "native setup: {error}"),
        }
    }
}

impl std::error::Error for SetupFailure {}

pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    pub fn index(&mut self, size: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(size).expect("bounded domain"))
            .expect("bounded index")
    }
}

pub fn seed_bytes(seed: u64) -> [u8; 32] {
    let mut random = Random(seed);
    let mut bytes = [0; 32];
    for chunk in bytes.as_chunks_mut::<8>().0 {
        chunk.copy_from_slice(&random.next().to_le_bytes());
    }
    bytes
}

pub fn pool(pack: &CardPack) -> Vec<CardDefId> {
    // Settled puzzles have no Ante zone. Respect the same starting-deck
    // admission as production rather than treating its refusal as a fuzz bug.
    pack.catalog()
        .cards
        .iter()
        .filter(|card| pack.requires_ante(card.id) == Some(false))
        .map(|card| card.id)
        .collect()
}

pub fn game(
    pack: &CardPack,
    pool: &[CardDefId],
    focus: &[CardDefId],
    seed: u64,
    rich: bool,
) -> Result<MagicEngine, SetupFailure> {
    if pool.is_empty() {
        return Err(SetupFailure::EmptyPool);
    }
    if focus
        .iter()
        .any(|id| pack.requires_ante(*id) != Some(false))
    {
        return Err(SetupFailure::AnteFocus);
    }
    let mut random = Random(seed);
    let lands = ["Plains", "Island", "Swamp", "Mountain", "Forest"]
        .into_iter()
        .map(|name| {
            pack.id_for_name(name)
                .ok_or(SetupFailure::MissingBasic(name))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut cards = Vec::new();
    for owner in [PlayerId(1), PlayerId(2)] {
        if rich {
            for definition in lands.iter().copied() {
                cards.push(card(definition, owner, ZoneKind::Battlefield));
            }
            // An ordinary colorless producer, without making colored mana pay {C}.
            if let Some(definition) = pack.id_for_name("Urza's Tower") {
                cards.push(card(definition, owner, ZoneKind::Battlefield));
            }
        }
        for index in 0..47 {
            let definition = if index < focus.len().min(7) {
                focus[index]
            } else if !rich && random.index(5) < 2 {
                lands[random.index(lands.len())]
            } else {
                pool[random.index(pool.len())]
            };
            let zone = if index < 7 {
                ZoneKind::Hand
            } else {
                ZoneKind::Library
            };
            cards.push(card(definition, owner, zone));
        }
    }
    let bytes = seed_bytes(seed);
    let mut identity = [0; 16];
    identity.copy_from_slice(&bytes[..16]);
    MagicEngine::new_puzzle(
        MatchId(identity),
        bytes,
        pack.clone(),
        &PuzzleSetup {
            life: [40, 40],
            cards,
        },
    )
    .map_err(SetupFailure::Engine)
}

fn card(definition: CardDefId, owner: PlayerId, zone: ZoneKind) -> PuzzleCard {
    PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }
}
