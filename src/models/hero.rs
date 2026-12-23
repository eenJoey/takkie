use laravel::model::model;
use laravel::prelude::*;
use laravel::time::{Timestamp, civil::Date};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum HeroClass {
    Chef,
    Cleaner,
    Laundry,
    Gardener,
    Handyman,
    Shopper,
}

impl HeroClass {
    pub const ALL: [Self; 6] = [
        Self::Chef,
        Self::Cleaner,
        Self::Laundry,
        Self::Gardener,
        Self::Handyman,
        Self::Shopper,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Chef => "Chef",
            Self::Cleaner => "Schoonmaker",
            Self::Laundry => "Washeld",
            Self::Gardener => "Tuinier",
            Self::Handyman => "Klusser",
            Self::Shopper => "Boodschapper",
        }
    }

    pub fn emoji(self) -> &'static str {
        match self {
            Self::Chef => "🍳",
            Self::Cleaner => "🧹",
            Self::Laundry => "🧺",
            Self::Gardener => "🌿",
            Self::Handyman => "🔧",
            Self::Shopper => "🛒",
        }
    }

    fn titles(self) -> [&'static str; 10] {
        match self {
            Self::Chef => [
                "Afwasser",
                "Keukenhulp",
                "Groentesnijder",
                "Hulpkok",
                "Kok",
                "Sauzenmaker",
                "Souschef",
                "Chef",
                "Meesterchef",
                "Sterrenchef",
            ],
            Self::Cleaner => [
                "Stoffer",
                "Veger",
                "Poetser",
                "Dweilridder",
                "Glansmaker",
                "Vlekkenjager",
                "Stofbestrijder",
                "Schoonmeester",
                "Glansmeester",
                "Smetteloze",
            ],
            Self::Laundry => [
                "Sokkenzoeker",
                "Wasknijper",
                "Sorteerder",
                "Trommeldraaier",
                "Vouwer",
                "Strijkbout",
                "Vlekkenkenner",
                "Vouwkunstenaar",
                "Wasmeester",
                "Washeld",
            ],
            Self::Gardener => [
                "Zaadje",
                "Kiemplant",
                "Wieder",
                "Gieter",
                "Snoeier",
                "Groene vinger",
                "Kweker",
                "Hovenier",
                "Tuinmeester",
                "Druïde",
            ],
            Self::Handyman => [
                "Prutser",
                "Schroevendraaier",
                "Plakker",
                "Boorder",
                "Klusjesman",
                "Handige Harry",
                "Vakman",
                "Bouwer",
                "Meesterbouwer",
                "Architect",
            ],
            Self::Shopper => [
                "Mandjesdrager",
                "Lijstjeslezer",
                "Koopjesjager",
                "Voorraadhouder",
                "Karrenduwer",
                "Schapkenner",
                "Bonuskoning",
                "Marktmeester",
                "Kartkoning",
                "Bevoorradingsheld",
            ],
        }
    }

    pub fn title(self, level: u32) -> &'static str {
        self.titles()[(level.max(1) as usize / 5).min(9)]
    }

    /// Klasse raden uit de titel van een taak; de volgorde bepaalt wie wint.
    pub fn guess(title: &str) -> Option<Self> {
        let title = title.to_lowercase();
        let words: [(Self, &[&str]); 6] = [
            (
                Self::Chef,
                &[
                    "kook", "koken", "eten", "afwas", "vaatwas", "bak", "lunch", "ontbijt", "diner", "maaltijd",
                ],
            ),
            (
                Self::Laundry,
                &["was", "strijk", "vouw", "bed verschon", "beddengoed", "handdoek"],
            ),
            (
                Self::Cleaner,
                &[
                    "stofzuig",
                    "dweil",
                    "poets",
                    "schoon",
                    "stof",
                    "badkamer",
                    "wc",
                    "toilet",
                    "ramen",
                    "opruim",
                    "vuilnis",
                    "afval",
                    "container",
                    "keuken",
                ],
            ),
            (
                Self::Gardener,
                &[
                    "tuin",
                    "gras",
                    "maai",
                    "plant",
                    "onkruid",
                    "snoei",
                    "water geven",
                    "bloem",
                    "heg",
                ],
            ),
            (
                Self::Handyman,
                &[
                    "repar", "klus", "maken", "ophang", "boor", "lamp", "schilder", "monteer", "fiets",
                ],
            ),
            (
                Self::Shopper,
                &["boodschap", "winkel", "super", "inkop", "kopen", "halen", "apotheek"],
            ),
        ];

        words
            .into_iter()
            .find(|(_, needles)| needles.iter().any(|needle| title.contains(needle)))
            .map(|(class, _)| class)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum XpSource {
    Task,
    Cooked,
}

#[model]
pub struct XpEvent {
    pub id: u64,
    pub household_id: u64,
    pub user_id: u64,
    pub hero_class: HeroClass,
    pub amount: u32,
    pub source: XpSource,
    pub task_completion_id: Option<u64>,
    pub recipe_id: Option<u64>,
    pub label: Option<String>,
    pub date: Date,
    pub created_at: Option<Timestamp>,
}

#[model]
pub struct HeroPrestige {
    pub id: u64,
    pub household_id: u64,
    pub user_id: u64,
    pub hero_class: HeroClass,
    #[default]
    pub prestige: u8,
    #[default]
    pub xp_spent: u32,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
