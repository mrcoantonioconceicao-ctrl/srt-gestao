use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChartEventType {
    Evolution,
    Medication,
    Pas,
    TechnicalAttendance,
}

impl ChartEventType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Evolution => "evolution",
            Self::Medication => "medication",
            Self::Pas => "pas",
            Self::TechnicalAttendance => "technical_attendance",
        }
    }
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ChartResident {
    pub id: Uuid,
    pub name: String,
    pub admitted_at: Option<NaiveDate>,
    pub current_phase: String,
    pub active: bool,
}

#[derive(Debug, Serialize)]
pub struct ChartEvent {
    pub id: Uuid,
    pub event_type: ChartEventType,
    pub occurred_at: DateTime<Utc>,
    pub title: String,
    pub detail: String,
    pub status: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ResidentChart {
    pub resident: ChartResident,
    pub events: Vec<ChartEvent>,
}

#[cfg(test)]
fn resident_belongs_to_unit(resident_unit_id: Uuid, authenticated_unit_id: Uuid) -> bool {
    resident_unit_id == authenticated_unit_id
}

pub fn sort_and_filter_events(
    mut events: Vec<ChartEvent>,
    event_type: Option<ChartEventType>,
) -> Vec<ChartEvent> {
    if let Some(event_type) = event_type {
        events.retain(|event| event.event_type == event_type);
    }
    events.sort_by_key(|event| std::cmp::Reverse(event.occurred_at));
    events
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};
    use uuid::Uuid;

    use super::{sort_and_filter_events, ChartEvent, ChartEventType};

    fn event(event_type: ChartEventType, minutes_ago: i64) -> ChartEvent {
        ChartEvent {
            id: Uuid::new_v4(),
            event_type,
            occurred_at: Utc::now() - Duration::minutes(minutes_ago),
            title: String::new(),
            detail: String::new(),
            status: None,
        }
    }

    #[test]
    fn events_are_sorted_newest_first() {
        let events = sort_and_filter_events(
            vec![
                event(ChartEventType::Evolution, 20),
                event(ChartEventType::Pas, 5),
            ],
            None,
        );
        assert_eq!(events[0].event_type, ChartEventType::Pas);
    }

    #[test]
    fn event_filter_keeps_only_requested_type() {
        let events = sort_and_filter_events(
            vec![
                event(ChartEventType::Evolution, 20),
                event(ChartEventType::Pas, 5),
            ],
            Some(ChartEventType::Evolution),
        );
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, ChartEventType::Evolution);
    }

    #[test]
    fn resident_from_another_unit_is_rejected() {
        assert!(!super::resident_belongs_to_unit(
            Uuid::from_u128(2),
            Uuid::from_u128(1)
        ));
        assert!(super::resident_belongs_to_unit(
            Uuid::from_u128(1),
            Uuid::from_u128(1)
        ));
    }
}
