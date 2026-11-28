use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use super::compliance::{days_without_technical_attendance, is_no_attendance_30d};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AssistantTemplate {
    DailyEvolution,
    PasReview,
    IncidentReport,
}

impl AssistantTemplate {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DailyEvolution => "daily_evolution",
            Self::PasReview => "pas_review",
            Self::IncidentReport => "incident_report",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::DailyEvolution => "Evolução diária",
            Self::PasReview => "Revisão do PAS",
            Self::IncidentReport => "Relato de incidente",
        }
    }

    pub fn fields(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::DailyEvolution => &[
                ("observations", "Observações"),
                ("interventions", "Intervenções"),
                ("response", "Resposta observada"),
            ],
            Self::PasReview => &[
                ("progress", "Progresso observado"),
                ("barriers", "Dificuldades identificadas"),
                ("next_steps", "Próximos passos"),
            ],
            Self::IncidentReport => &[
                ("what_happened", "Descrição do ocorrido"),
                ("when", "Data e horário informados"),
                ("actions_taken", "Providências adotadas"),
            ],
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GroundedPendencyKind {
    Pas,
    NoAttendance30d,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct GroundedMedication {
    pub medication_name: String,
    pub dosage: String,
    pub posology: String,
    pub expires_at: NaiveDate,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct GroundedAttendance {
    pub attended_at: DateTime<Utc>,
    pub professional_role: String,
}

#[derive(Debug, Serialize)]
pub struct GroundedPendency {
    pub kind: GroundedPendencyKind,
    pub plan_type: Option<String>,
    pub status: Option<String>,
    pub due_date: Option<NaiveDate>,
    pub days_without_attendance: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct GroundedFacts {
    pub as_of: NaiveDate,
    pub admitted_at: Option<NaiveDate>,
    pub active_medications: Vec<GroundedMedication>,
    pub last_technical_attendance: Option<GroundedAttendance>,
    pub pending_items: Vec<GroundedPendency>,
}

#[derive(Debug, Serialize)]
pub struct AssistantDraftContent {
    pub draft_text: String,
    pub missing_fields: Vec<String>,
    pub grounded_facts: GroundedFacts,
}

pub fn build_draft(
    template: AssistantTemplate,
    answers: &BTreeMap<String, String>,
    mut facts: GroundedFacts,
) -> AssistantDraftContent {
    let days_without_attendance = days_without_technical_attendance(
        facts
            .last_technical_attendance
            .as_ref()
            .map(|attendance| attendance.attended_at.date_naive()),
        facts.admitted_at,
        facts.as_of,
    );
    if let Some(days) = days_without_attendance.filter(|days| is_no_attendance_30d(*days)) {
        facts.pending_items.push(GroundedPendency {
            kind: GroundedPendencyKind::NoAttendance30d,
            plan_type: None,
            status: None,
            due_date: None,
            days_without_attendance: Some(days),
        });
    }

    let missing_fields = template
        .fields()
        .iter()
        .filter(|(key, _)| answers.get(*key).map_or(true, |value| value.is_empty()))
        .map(|(key, _)| (*key).to_owned())
        .collect();
    let mut draft_text = template.title().to_owned();
    for (key, label) in template.fields() {
        let answer = answers
            .get(*key)
            .filter(|value| !value.is_empty())
            .map(String::as_str)
            .unwrap_or("[não informado]");
        draft_text.push_str(&format!("\n{label}: {answer}"));
    }

    draft_text.push_str(&format!(
        "\n\nFatos registrados no sistema em {}:",
        facts.as_of
    ));
    if facts.active_medications.is_empty() {
        draft_text.push_str("\nMedicações com status ativo: nenhuma encontrada.");
    } else {
        draft_text.push_str("\nMedicações com status ativo:");
        for medication in &facts.active_medications {
            draft_text.push_str(&format!(
                "\n- {} · {} · {} · validade cadastrada: {}",
                medication.medication_name,
                medication.dosage,
                medication.posology,
                medication.expires_at
            ));
        }
    }

    if let Some(attendance) = &facts.last_technical_attendance {
        draft_text.push_str(&format!(
            "\nÚltimo atendimento técnico registrado: {} · {}.",
            attendance.attended_at.to_rfc3339(),
            attendance.professional_role
        ));
    } else {
        draft_text.push_str("\nÚltimo atendimento técnico registrado: nenhum encontrado.");
    }

    if facts.pending_items.is_empty() {
        draft_text.push_str("\nPendências PAS ou de atendimento ≥30 dias: nenhuma encontrada.");
    } else {
        draft_text.push_str("\nPendências registradas:");
        for pending in &facts.pending_items {
            match pending.kind {
                GroundedPendencyKind::Pas => draft_text.push_str(&format!(
                    "\n- PAS {} · status {} · vencimento {}.",
                    pending.plan_type.as_deref().unwrap_or("não informado"),
                    pending.status.as_deref().unwrap_or("não informado"),
                    pending
                        .due_date
                        .map_or_else(|| "não informado".to_owned(), |date| date.to_string())
                )),
                GroundedPendencyKind::NoAttendance30d => draft_text.push_str(&format!(
                    "\n- Sem atendimento técnico há {} dias.",
                    pending.days_without_attendance.unwrap_or_default()
                )),
            }
        }
    }

    AssistantDraftContent {
        draft_text,
        missing_fields,
        grounded_facts: facts,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::NaiveDate;

    use super::{build_draft, AssistantTemplate, GroundedFacts};

    fn empty_facts() -> GroundedFacts {
        GroundedFacts {
            as_of: NaiveDate::from_ymd_opt(2026, 11, 28).expect("valid date"),
            admitted_at: None,
            active_medications: Vec::new(),
            last_technical_attendance: None,
            pending_items: Vec::new(),
        }
    }

    #[test]
    fn reports_missing_fields_and_explicitly_marks_unprovided_answers() {
        let draft = build_draft(
            AssistantTemplate::IncidentReport,
            &BTreeMap::new(),
            empty_facts(),
        );

        assert_eq!(
            draft.missing_fields,
            ["what_happened", "when", "actions_taken"]
        );
        assert!(draft
            .draft_text
            .contains("Descrição do ocorrido: [não informado]"));
        assert!(draft
            .draft_text
            .contains("Medicações com status ativo: nenhuma encontrada."));
        assert!(draft
            .draft_text
            .contains("Último atendimento técnico registrado: nenhum encontrado."));
    }

    #[test]
    fn reports_only_answers_and_facts_supplied_to_the_draft_builder() {
        let answers = BTreeMap::from([
            (
                "observations".to_owned(),
                "Participou da atividade".to_owned(),
            ),
            (
                "interventions".to_owned(),
                "Acompanhamento realizado".to_owned(),
            ),
            ("response".to_owned(), "Resposta não registrada".to_owned()),
        ]);
        let draft = build_draft(AssistantTemplate::DailyEvolution, &answers, empty_facts());

        assert!(draft.missing_fields.is_empty());
        assert!(draft.draft_text.contains("Participou da atividade"));
        assert!(!draft.draft_text.contains("medicamento"));
        assert!(!draft.draft_text.contains("atendimento realizado"));
    }
}
