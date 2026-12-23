use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::{Timestamp, ToSpan, civil::Date};
use serde::{Deserialize, Serialize};

use super::{HeroClass, User};
use crate::support::today;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum ListType {
    Checklist,
    Tasks,
}

#[model(table = "lists")]
pub struct TodoList {
    pub id: u64,
    pub household_id: u64,
    pub name: String,
    #[column("type")]
    #[default]
    pub kind: ListType,
    pub created_by: Option<u64>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl TodoList {
    pub fn is_checklist(&self) -> bool {
        self.kind == ListType::Checklist
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum CategoryColor {
    Sky,
    Mint,
    Lavender,
    Peach,
    Sun,
    Pink,
}

impl CategoryColor {
    pub const ALL: [Self; 6] = [
        Self::Sky,
        Self::Mint,
        Self::Lavender,
        Self::Peach,
        Self::Sun,
        Self::Pink,
    ];
}

#[model]
pub struct ListCategory {
    pub id: u64,
    pub household_id: u64,
    pub list_id: u64,
    pub name: String,
    pub color: CategoryColor,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum RecurrenceType {
    Once,
    Daily,
    Weekly,
    Monthly,
}

#[model]
pub struct Task {
    pub id: u64,
    pub household_id: u64,
    pub list_id: u64,
    pub list_category_id: Option<u64>,
    pub title: String,
    pub description: Option<String>,
    #[default]
    pub points: u32,
    pub hero_class: Option<HeroClass>,
    #[default]
    pub recurrence_type: RecurrenceType,
    #[default]
    pub recurrence_interval: u16,
    pub due_date: Option<Date>,
    pub assigned_to: Option<u64>,
    pub created_by: Option<u64>,
    pub completed_at: Option<Timestamp>,
    pub completed_by: Option<u64>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    #[belongs_to(foreign_key = "assigned_to")]
    pub assignee: BelongsTo<Option<User>>,
    #[belongs_to(foreign_key = "completed_by")]
    pub completer: BelongsTo<Option<User>>,
}

impl Task {
    pub fn is_completed(&self) -> bool {
        self.completed_at.is_some()
    }

    pub fn is_overdue(&self, today: Date) -> bool {
        self.due_date.is_some_and(|due| due < today)
    }

    pub fn due_label(&self) -> String {
        self.due_date
            .map(|date| today::short_date(date).trim_end_matches('.').to_owned())
            .unwrap_or_default()
    }

    pub fn recurrence_label(&self) -> String {
        let interval = self.recurrence_interval;
        match self.recurrence_type {
            RecurrenceType::Once => "Eenmalig".to_owned(),
            RecurrenceType::Daily => format!("Elke {interval}d"),
            RecurrenceType::Weekly => format!("Elke {interval}w"),
            RecurrenceType::Monthly => format!("Elke {interval}m"),
        }
    }

    pub fn occurs_on(&self, date: Date) -> bool {
        let Some(base) = self.due_date else { return false };
        if base == date {
            return true;
        }
        let interval = i32::from(self.recurrence_interval.max(1));
        let days = (date - base).get_days();
        if days <= 0 {
            return false;
        }
        match self.recurrence_type {
            RecurrenceType::Once => false,
            RecurrenceType::Daily => days % interval == 0,
            RecurrenceType::Weekly => days % (interval * 7) == 0,
            RecurrenceType::Monthly => {
                let months = (i32::from(date.year()) - i32::from(base.year())) * 12 + i32::from(date.month())
                    - i32::from(base.month());
                months > 0 && months % interval == 0 && date.day() == base.day()
            }
        }
    }

    /// De eerstvolgende datum na vandaag, gerekend vanaf de oude datum.
    pub fn next_due_date(&self, today: Date) -> laravel::Result<Date> {
        let base = self.due_date.unwrap_or(today);
        let interval = i32::from(self.recurrence_interval.max(1));
        let at = |steps: i32| {
            let amount = steps * interval;
            base.checked_add(match self.recurrence_type {
                RecurrenceType::Once => 0.days(),
                RecurrenceType::Daily => amount.days(),
                RecurrenceType::Weekly => amount.weeks(),
                RecurrenceType::Monthly => amount.months(),
            })
        };
        if self.recurrence_type == RecurrenceType::Once {
            return Ok(base);
        }
        let mut steps = 1;
        while at(steps)? <= today {
            steps += 1;
        }

        Ok(at(steps)?)
    }
}

#[model]
pub struct TaskCompletion {
    pub id: u64,
    pub household_id: u64,
    pub task_id: u64,
    pub completed_by: u64,
    #[default]
    pub points_awarded: u32,
    pub completed_at: Timestamp,
    #[belongs_to]
    pub task: BelongsTo<Task>,
    #[belongs_to(foreign_key = "completed_by")]
    pub completer: BelongsTo<User>,
}
