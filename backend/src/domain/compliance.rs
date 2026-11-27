use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PasPlanType {
    Initial,
    Periodic,
}

impl PasPlanType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Initial => "initial",
            Self::Periodic => "periodic",
        }
    }

    pub fn initial_status(self) -> PasStatus {
        match self {
            Self::Initial => PasStatus::Incomplete,
            Self::Periodic => PasStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PasStatus {
    Incomplete,
    Pending,
    Completed,
}

impl PasStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Incomplete => "incomplete",
            Self::Pending => "pending",
            Self::Completed => "completed",
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PasPlan {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub resident_id: Uuid,
    pub plan_type: PasPlanType,
    pub status: PasStatus,
    pub due_date: NaiveDate,
    pub completed_at: Option<DateTime<Utc>>,
    pub summary: Option<String>,
    pub responsible_name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TechnicalAttendance {
    pub id: Uuid,
    pub unit_id: Uuid,
    pub resident_id: Uuid,
    pub attended_at: DateTime<Utc>,
    pub professional_role: String,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ComplianceSummary {
    pub pas_initial_incomplete: i64,
    pub pas_periodic_pending: i64,
    pub pas_periodic_critical: i64,
    pub no_technical_attendance_over_30_days: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ComplianceResident {
    pub resident_id: Uuid,
    pub resident_name: String,
    pub admitted_at: Option<NaiveDate>,
    pub current_phase: String,
    pub initial_pas_id: Option<Uuid>,
    pub initial_pas_status: String,
    pub periodic_pas_id: Option<Uuid>,
    pub periodic_pas_status: Option<String>,
    pub periodic_due_date: Option<NaiveDate>,
    pub days_overdue: Option<i32>,
    #[serde(default)]
    pub periodic_critical: bool,
    pub last_attended_at: Option<DateTime<Utc>>,
    pub days_without_attendance: Option<i32>,
    #[serde(default)]
    pub technical_attendance_overdue: bool,
    #[serde(default)]
    pub attendance_reference_missing: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ComplianceDashboard {
    pub as_of: NaiveDate,
    pub summary: ComplianceSummary,
    pub residents: Vec<ComplianceResident>,
}

pub fn days_overdue(due_date: NaiveDate, today: NaiveDate) -> i32 {
    today.signed_duration_since(due_date).num_days().max(0) as i32
}

pub fn is_periodic_critical(days_overdue: i32) -> bool {
    days_overdue >= 5
}

pub fn days_without_technical_attendance(
    last_attended_at: Option<NaiveDate>,
    admitted_at: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<i32> {
    last_attended_at.or(admitted_at).map(|reference_date| {
        today
            .signed_duration_since(reference_date)
            .num_days()
            .max(0) as i32
    })
}

pub fn is_technical_attendance_overdue(days_without_attendance: i32) -> bool {
    days_without_attendance > 30
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, NaiveDate};

    use super::{
        days_overdue, days_without_technical_attendance, is_periodic_critical,
        is_technical_attendance_overdue,
    };

    #[test]
    fn periodic_pas_is_critical_from_five_days_overdue() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 27).expect("valid date");
        assert_eq!(days_overdue(today - Duration::days(7), today), 7);
        assert_eq!(days_overdue(today - Duration::days(4), today), 4);
        assert!(is_periodic_critical(5));
        assert!(!is_periodic_critical(4));
        assert_eq!(days_overdue(today + Duration::days(2), today), 0);
    }

    #[test]
    fn attendance_age_falls_back_to_admission_date_when_never_attended() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 27).expect("valid date");
        let admitted_at = today - Duration::days(35);
        assert_eq!(
            days_without_technical_attendance(None, Some(admitted_at), today),
            Some(35)
        );
        assert!(is_technical_attendance_overdue(35));
        assert!(!is_technical_attendance_overdue(30));
        assert_eq!(days_without_technical_attendance(None, None, today), None);
    }

    #[test]
    fn latest_attendance_takes_precedence_over_admission_fallback() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 27).expect("valid date");
        assert_eq!(
            days_without_technical_attendance(
                Some(today - Duration::days(2)),
                Some(today - Duration::days(35)),
                today
            ),
            Some(2)
        );
    }
}
