use laravel::db;
use laravel::model::{create, update};

use super::award_xp;
use super::hero::XpFor;
use crate::models::{
    HouseholdMember, ListType, RecurrenceType, Reward, RewardRedemption, Task, TaskCompletion, TodoList, User, XpSource,
};
use crate::support::hero::{MIN_TASK_XP, XpGain};
use crate::support::{refused, text, today};

#[derive(Debug)]
pub struct Completed {
    pub task: Task,
    pub points: u32,
    pub xp: Option<XpGain>,
}

pub async fn complete_task(user: &User, task_id: u64) -> laravel::Result<Completed> {
    db::transaction(async |_| {
        let task = Task::query()
            .filter(Task::id.eq(task_id))
            .lock_for_update()
            .first()
            .await?;
        let Some(mut task) = task.filter(|task| !task.is_completed()) else {
            return Err(refused("Taak bestaat niet"));
        };
        if TodoList::find_or_fail(task.list_id).await?.kind != ListType::Tasks {
            return Err(refused("Alleen taken uit de takenlijst leveren punten op"));
        }
        let Some(mut member) = HouseholdMember::lock(user.id, task.household_id).await? else {
            return Err(refused("Taak hoort niet bij dit huishouden"));
        };
        let completion = create!(TaskCompletion {
            household_id: task.household_id,
            task_id: task.id,
            completed_by: user.id,
            points_awarded: task.points,
            completed_at: laravel::now(),
        })
        .await?;

        if task.recurrence_type == RecurrenceType::Once {
            update!(task {
                completed_at: Some(laravel::now()),
                due_date: None
            })
            .await?;
        } else {
            let next = task.next_due_date(today::date()?)?;
            update!(task { due_date: Some(next) }).await?;
        }
        let points = i32::try_from(task.points)?;
        update!(member { points_balance += points }).await?;

        let xp = match task.hero_class {
            Some(class) => Some(
                award_xp(
                    user.id,
                    task.household_id,
                    class,
                    task.points.max(MIN_TASK_XP),
                    XpFor {
                        source: XpSource::Task,
                        label: text::limit(&task.title, 255),
                        task_completion_id: Some(completion.id),
                        recipe_id: None,
                    },
                )
                .await?,
            ),
            None => None,
        };

        Ok(Completed {
            points: task.points,
            task,
            xp,
        })
    })
    .await
}

pub async fn redeem_reward(user: &User, reward: &Reward) -> laravel::Result<RewardRedemption> {
    db::transaction(async |_| {
        let cost = i32::try_from(reward.cost_points)?;
        let member = HouseholdMember::lock(user.id, reward.household_id).await?;
        let Some(mut member) = member.filter(|member| member.points_balance >= cost) else {
            return Err(refused("Onvoldoende punten om deze beloning in te wisselen"));
        };
        update!(member { points_balance -= cost }).await?;

        create!(RewardRedemption {
            household_id: reward.household_id,
            reward_id: reward.id,
            redeemed_by: user.id,
            points_spent: reward.cost_points,
            redeemed_at: laravel::now(),
        })
        .await
    })
    .await
}
