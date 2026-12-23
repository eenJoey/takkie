use std::collections::HashSet;

use laravel::db::{self, col};
use laravel::time::{Dates, ToSpan};
use serde::Serialize;

use super::flash::Celebration;
use super::today;
use crate::models::{HeroClass, HeroPrestige, TaskCompletion, XpEvent};

pub const MAX_LEVEL: u32 = 50;
pub const MAX_PRESTIGE: u8 = 5;
pub const MIN_TASK_XP: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Rank {
    pub label: &'static str,
    pub emoji: &'static str,
}

const RANKS: [Rank; 5] = [
    Rank {
        label: "Brons",
        emoji: "🥉",
    },
    Rank {
        label: "Zilver",
        emoji: "🥈",
    },
    Rank {
        label: "Goud",
        emoji: "🥇",
    },
    Rank {
        label: "Diamant",
        emoji: "💎",
    },
    Rank {
        label: "Legende",
        emoji: "👑",
    },
];

pub fn rank(prestige: u8) -> Option<Rank> {
    (prestige > 0).then(|| RANKS[usize::from(prestige.min(MAX_PRESTIGE)) - 1])
}

/// XP van dit level naar het volgende.
pub fn cost(level: u32) -> u32 {
    10 + 2 * level.max(1)
}

/// Totale XP waarmee je dit level bereikt.
pub fn total_for(level: u32) -> u32 {
    let n = level.max(1) - 1;
    10 * n + n * (n + 1)
}

pub fn prestige_cost() -> u32 {
    total_for(MAX_LEVEL)
}

pub fn level_for(xp: u32) -> u32 {
    // n² + 11n − xp ≤ 0 → n = floor((−11 + √(121 + 4·xp)) / 2)
    1 + (((121.0 + 4.0 * f64::from(xp)).sqrt() - 11.0) / 2.0).floor() as u32
}

/// Elke prestige geeft 10% extra XP in die klasse.
pub fn with_bonus(base: u32, prestige: u8) -> u32 {
    let percent = 100 + 10 * u32::from(prestige.min(MAX_PRESTIGE));
    (base * percent + 50) / 100
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClassProgress {
    pub class: HeroClass,
    pub earned: u32,
    pub prestige: u8,
    pub xp: u32,
    pub level: u32,
}

impl ClassProgress {
    pub fn new(class: HeroClass, earned: u32, prestige: u8, spent: u32) -> Self {
        let xp = earned.saturating_sub(spent);
        // na Legende eindeloos doorlevelen; daarvoor stopt het op 50 tot je prestige kiest
        let level = level_for(xp).min(if prestige >= MAX_PRESTIGE { u32::MAX } else { MAX_LEVEL });

        Self {
            class,
            earned,
            prestige,
            xp,
            level,
        }
    }

    pub fn is_maxed(&self) -> bool {
        self.prestige < MAX_PRESTIGE && self.level >= MAX_LEVEL
    }

    pub fn title(&self) -> &'static str {
        self.class.title(self.level)
    }

    pub fn full_title(&self) -> String {
        match rank(self.prestige) {
            Some(rank) => format!("{} {}", rank.label, self.title()),
            None => self.title().to_owned(),
        }
    }

    pub fn xp_into_level(&self) -> u32 {
        self.xp - total_for(self.level)
    }

    pub fn percent(&self) -> u32 {
        if self.is_maxed() {
            return 100;
        }
        (self.xp_into_level() * 100 / cost(self.level)).min(100)
    }

    pub fn bonus_percent(&self) -> u32 {
        10 * u32::from(self.prestige.min(MAX_PRESTIGE))
    }

    pub fn hero_levels(&self) -> u32 {
        u32::from(self.prestige) * MAX_LEVEL + self.level
    }

    pub fn card(&self) -> ProgressCard {
        ProgressCard {
            class: self.class,
            label: self.class.label(),
            emoji: self.class.emoji(),
            earned: self.earned,
            xp: self.xp,
            level: self.level,
            prestige: self.prestige,
            rank: rank(self.prestige),
            next_rank: rank(self.prestige.saturating_add(1)),
            title: self.title(),
            full_title: self.full_title(),
            is_maxed: self.is_maxed(),
            is_legend: self.prestige >= MAX_PRESTIGE,
            xp_into_level: self.xp_into_level(),
            xp_for_next: cost(self.level),
            percent: self.percent(),
            bonus_percent: self.bonus_percent(),
        }
    }
}

/// Voortgang zoals de templates die tonen.
#[derive(Clone, Debug, Serialize)]
pub struct ProgressCard {
    pub class: HeroClass,
    pub label: &'static str,
    pub emoji: &'static str,
    pub earned: u32,
    pub xp: u32,
    pub level: u32,
    pub prestige: u8,
    pub rank: Option<Rank>,
    pub next_rank: Option<Rank>,
    pub title: &'static str,
    pub full_title: String,
    pub is_maxed: bool,
    pub is_legend: bool,
    pub xp_into_level: u32,
    pub xp_for_next: u32,
    pub percent: u32,
    pub bonus_percent: u32,
}

pub struct Hero {
    pub classes: Vec<ClassProgress>,
}

impl Hero {
    pub async fn of(user_id: u64, household_id: u64) -> laravel::Result<Self> {
        let earned: Vec<(HeroClass, i64)> = db::table("xp_events")
            .filter(XpEvent::household_id.eq(household_id) & XpEvent::user_id.eq(user_id))
            .select((col("hero_class"), col("amount").sum()))
            .group_by(["hero_class"])
            .get()
            .await?;
        let prestiges = HeroPrestige::query()
            .filter(HeroPrestige::household_id.eq(household_id) & HeroPrestige::user_id.eq(user_id))
            .get()
            .await?;

        Ok(Self {
            classes: HeroClass::ALL
                .into_iter()
                .map(|class| {
                    let earned = earned.iter().find(|(c, _)| *c == class).map_or(0, |(_, xp)| *xp);
                    let row = prestiges.iter().find(|p| p.hero_class == class);
                    ClassProgress::new(
                        class,
                        u32::try_from(earned).unwrap_or(u32::MAX),
                        row.map_or(0, |p| p.prestige),
                        row.map_or(0, |p| p.xp_spent),
                    )
                })
                .collect(),
        })
    }

    pub fn get(&self, class: HeroClass) -> ClassProgress {
        self.classes[HeroClass::ALL.iter().position(|c| *c == class).unwrap_or(0)]
    }

    pub fn level(&self) -> u32 {
        self.classes.iter().map(ClassProgress::hero_levels).sum()
    }

    /// Hoogste klasse waarin al iets verdiend is; bij gelijke stand de eerste.
    pub fn best(&self) -> Option<ClassProgress> {
        self.classes
            .iter()
            .rev()
            .max_by_key(|p| (p.hero_levels(), p.xp))
            .filter(|p| p.earned > 0)
            .copied()
    }

    pub async fn guild_level(household_id: u64) -> laravel::Result<u32> {
        let total: Option<i64> = XpEvent::query()
            .filter(XpEvent::household_id.eq(household_id))
            .sum(XpEvent::amount)
            .await?;

        Ok(level_for(u32::try_from(total.unwrap_or(0) / 3).unwrap_or(u32::MAX)))
    }
}

/// Dagen achter elkaar met minstens één taak; vandaag mag nog leeg zijn.
pub async fn streak(user_id: u64, household_id: u64) -> laravel::Result<u32> {
    let today = today::date()?;
    let days: HashSet<_> = TaskCompletion::query()
        .filter(TaskCompletion::household_id.eq(household_id) & TaskCompletion::completed_by.eq(user_id))
        .filter(TaskCompletion::completed_at.ge(laravel::now().minus(400.days())))
        .pluck(TaskCompletion::completed_at)
        .await?
        .into_iter()
        .map(|at| at.in_tz(today::TIMEZONE).map(|at| at.date()))
        .collect::<Result<_, _>>()?;

    let mut day = if days.contains(&today) {
        today
    } else {
        today.yesterday()?
    };
    let mut streak = 0;
    while days.contains(&day) {
        streak += 1;
        day = day.yesterday()?;
    }

    Ok(streak)
}

#[derive(Clone, Copy, Debug)]
pub struct XpGain {
    pub amount: u32,
    pub before: ClassProgress,
    pub after: ClassProgress,
}

impl XpGain {
    pub fn leveled_up(&self) -> bool {
        self.after.level > self.before.level
    }

    pub fn toast(&self) -> String {
        format!("+{} {} XP", self.amount, self.after.class.emoji())
    }

    pub fn celebration(&self) -> Celebration {
        let class = self.after.class;
        Celebration {
            emoji: class.emoji().to_owned(),
            heading: format!("{} level {}!", class.label(), self.after.level),
            text: if self.after.title() != self.before.title() {
                format!("Nieuwe titel: {}", self.after.full_title())
            } else if self.after.is_maxed() {
                "Maximaal level! Je kunt nu prestige doen ⭐".to_owned()
            } else {
                "Op naar het volgende level.".to_owned()
            },
            big: self.after.is_maxed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_the_curve() {
        for (xp, level) in [(0, 1), (11, 1), (12, 2), (180, 10), (179, 9), (840, 25)] {
            assert_eq!(level_for(xp), level, "{xp} XP");
        }
        for level in 1..=2000 {
            assert_eq!(level_for(total_for(level)), level);
            assert_eq!(level_for(total_for(level + 1) - 1), level);
        }
        assert_eq!(prestige_cost(), 2940);
        assert!(prestige_cost() / MIN_TASK_XP < 365);
    }

    #[test]
    fn level_stops_at_50_until_prestige_and_runs_on_after_legend() {
        let maxed = ClassProgress::new(HeroClass::Chef, 99_999, 0, 0);
        assert_eq!(maxed.level, 50);
        assert!(maxed.is_maxed());
        assert_eq!(maxed.title(), "Sterrenchef");

        let legend = ClassProgress::new(HeroClass::Chef, 99_999, 5, 5 * prestige_cost());
        assert!(legend.level > 50);
        assert!(!legend.is_maxed());
        assert_eq!(legend.full_title(), "Legende Sterrenchef");
        assert_eq!(legend.bonus_percent(), 50);
    }

    #[test]
    fn hero_level_counts_a_prestige_as_fifty_levels() {
        let progress = ClassProgress::new(HeroClass::Cleaner, prestige_cost() + total_for(3), 1, prestige_cost());
        assert_eq!(progress.level, 3);
        assert_eq!(progress.hero_levels(), 53);
        assert_eq!(progress.full_title(), "Brons Stoffer");
    }

    #[test]
    fn titles_and_guesses() {
        for (level, title) in [(1, "Afwasser"), (4, "Afwasser"), (5, "Keukenhulp"), (45, "Sterrenchef")] {
            assert_eq!(HeroClass::Chef.title(level), title);
        }
        for (task, class) in [
            ("Afwassen", Some(HeroClass::Chef)),
            ("Was ophangen", Some(HeroClass::Laundry)),
            ("Badkamer schoonmaken", Some(HeroClass::Cleaner)),
            ("Gras maaien", Some(HeroClass::Gardener)),
            ("Boodschappen doen", Some(HeroClass::Shopper)),
            ("Belastingaangifte", None),
        ] {
            assert_eq!(HeroClass::guess(task), class, "{task}");
        }
    }

    #[test]
    fn bonus_rounds_like_before() {
        assert_eq!(
            [
                with_bonus(10, 0),
                with_bonus(10, 1),
                with_bonus(15, 1),
                with_bonus(10, 9)
            ],
            [10, 11, 17, 15]
        );
    }
}
