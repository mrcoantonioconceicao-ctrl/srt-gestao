import { useEffect, useMemo, useState, type FormEvent } from "react";

import { ApiError, request, type RequestMetrics } from "../../api/client";

type Template = "daily_evolution" | "pas_review" | "incident_report";
type AnswerField = { key: string; label: string };
type Resident = { id: string; name: string; active: boolean };
type GroundedFacts = {
  as_of: string;
  admitted_at: string | null;
  active_medications: {
    medication_name: string;
    dosage: string;
    posology: string;
    expires_at: string;
    status: string;
  }[];
  last_technical_attendance: {
    attended_at: string;
    professional_role: string;
  } | null;
  pending_items: {
    kind: "pas" | "no_attendance_30d";
    plan_type: string | null;
    status: string | null;
    due_date: string | null;
    days_without_attendance: number | null;
  }[];
};
type DraftResponse = {
  draft_text: string;
  missing_fields: string[];
  grounded_facts: GroundedFacts;
  audit_id: string;
};

const templates: Record<Template, { label: string; fields: AnswerField[] }> = {
  daily_evolution: {
    label: "Evolução diária",
    fields: [
      { key: "observations", label: "Observações" },
      { key: "interventions", label: "Intervenções" },
      { key: "response", label: "Resposta observada" },
    ],
  },
  pas_review: {
    label: "Revisão do PAS",
    fields: [
      { key: "progress", label: "Progresso observado" },
      { key: "barriers", label: "Dificuldades identificadas" },
      { key: "next_steps", label: "Próximos passos" },
    ],
  },
  incident_report: {
    label: "Relato de incidente",
    fields: [
      { key: "what_happened", label: "Descrição do ocorrido" },
      { key: "when", label: "Data e horário informados" },
      { key: "actions_taken", label: "Providências adotadas" },
    ],
  },
};

function formatDate(value: string): string {
  const date = value.length === 10 ? new Date(`${value}T00:00:00`) : new Date(value);
  return new Intl.DateTimeFormat("pt-BR").format(date);
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : "Não foi possível gerar o rascunho";
}

function errorMetrics(error: unknown): RequestMetrics | null {
  return error instanceof ApiError ? error.metrics : null;
}

export default function AssistantPage() {
  const [residents, setResidents] = useState<Resident[]>([]);
  const [residentId, setResidentId] = useState("");
  const [template, setTemplate] = useState<Template>("daily_evolution");
  const [answers, setAnswers] = useState<Record<string, string>>({});
  const [draft, setDraft] = useState<DraftResponse | null>(null);
  const [metrics, setMetrics] = useState<RequestMetrics | null>(null);
  const [error, setError] = useState("");
  const [loadingResidents, setLoadingResidents] = useState(true);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    request<Resident[]>("/api/residents")
      .then(({ data, metrics: resultMetrics }) => {
        if (!active) return;
        const activeResidents = data
          .filter((resident) => resident.active)
          .sort((left, right) => left.name.localeCompare(right.name, "pt-BR"));
        setResidents(activeResidents);
        setResidentId(activeResidents[0]?.id ?? "");
        setMetrics(resultMetrics);
      })
      .catch((cause: unknown) => {
        if (!active) return;
        setError(errorText(cause));
        setMetrics(errorMetrics(cause));
      })
      .finally(() => {
        if (active) setLoadingResidents(false);
      });

    return () => {
      active = false;
    };
  }, []);

  const fields = templates[template].fields;
  const missingCount = useMemo(
    () => fields.filter((field) => !answers[field.key]?.trim()).length,
    [answers, fields],
  );

  function changeTemplate(value: Template) {
    setTemplate(value);
    setAnswers({});
    setDraft(null);
    setError("");
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!residentId) {
      setError("Selecione um morador ativo.");
      return;
    }

    setSaving(true);
    setError("");
    try {
      const result = await request<DraftResponse>("/api/assistant/draft", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ resident_id: residentId, template, answers }),
      });
      setDraft(result.data);
      setMetrics(result.metrics);
    } catch (cause) {
      setError(errorText(cause));
      setMetrics(errorMetrics(cause));
    } finally {
      setSaving(false);
    }
  }

  const facts = draft?.grounded_facts;

  return (
    <main className="page-shell assistant-page">
      <header className="topbar">
        <a className="brand" href="/" aria-label="SRT Gestão início">
          <span className="brand-mark">S</span>
          <span>SRT <strong>GESTÃO</strong></span>
        </a>
        <span className="module-badge">Rascunhos determinísticos</span>
      </header>

      <section className="page-heading">
        <p className="eyebrow">MÓDULO 8</p>
        <h1>Assistente <span>Guiado</span></h1>
        <p className="subtitle">
          Organize respostas informadas e fatos registrados. O rascunho não adiciona dados clínicos.
        </p>
      </section>

      <section className="assistant-panel" aria-label="Preenchimento guiado">
        <form className="assistant-form" onSubmit={(event) => void submit(event)}>
          <div className="assistant-form-grid">
            <label className="field">
              <span>Morador</span>
              <select
                value={residentId}
                onChange={(event) => {
                  setResidentId(event.target.value);
                  setDraft(null);
                }}
                disabled={loadingResidents || residents.length === 0}
                required
              >
                {residents.map((resident) => (
                  <option value={resident.id} key={resident.id}>{resident.name}</option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>Modelo</span>
              <select
                value={template}
                onChange={(event) => changeTemplate(event.target.value as Template)}
              >
                {Object.entries(templates).map(([key, item]) => (
                  <option value={key} key={key}>{item.label}</option>
                ))}
              </select>
            </label>
          </div>

          {fields.map((field) => (
            <label className="field" key={field.key}>
              <span>{field.label}</span>
              <textarea
                value={answers[field.key] ?? ""}
                onChange={(event) => {
                  setAnswers((current) => ({ ...current, [field.key]: event.target.value }))
                  setDraft(null);
                }}
                maxLength={2_000}
                rows={2}
              />
            </label>
          ))}

          <div className="assistant-form-footer">
            <span className={missingCount ? "critical-text" : ""}>
              {missingCount} campo(s) obrigatório(s) faltando
            </span>
            <button
              className="button button-primary"
              type="submit"
              disabled={saving || loadingResidents || residents.length === 0}
            >
              {saving ? "Gerando…" : "Gerar rascunho"}
            </button>
          </div>
        </form>
      </section>

      {loadingResidents && <div className="notice">Carregando moradores da unidade…</div>}
      {!loadingResidents && residents.length === 0 && (
        <div className="notice">Nenhum morador ativo disponível nesta unidade.</div>
      )}
      {error && <div className="notice error-notice" role="alert">{error}</div>}

      {draft && (
        <section className="assistant-result" aria-label="Rascunho gerado">
          <div className="compliance-table-heading">
            <div>
              <p className="eyebrow">RASCUNHO · {templates[template].label.toLocaleUpperCase("pt-BR")}</p>
              <h2>Texto para revisão profissional</h2>
            </div>
            <span className="resident-count">
              {draft.missing_fields.length} campo(s) faltando
            </span>
          </div>
          {draft.missing_fields.length > 0 && (
            <div className="notice">
              Preencha: {draft.missing_fields.map(
                (key) => fields.find((field) => field.key === key)?.label ?? key,
              ).join(", ")}.
            </div>
          )}
          <label className="field assistant-draft-field">
            <span>Rascunho</span>
            <textarea value={draft.draft_text} readOnly rows={12} />
          </label>
          <section className="assistant-facts" aria-label="Fatos consultados">
            <h3>Fatos consultados em {formatDate(facts!.as_of)}</h3>
            <p>
              <strong>Medicações ativas:</strong>{" "}
              {facts!.active_medications.length
                ? facts!.active_medications.map(
                    (medication) =>
                      `${medication.medication_name} · ${medication.dosage} · ${medication.posology} · validade ${formatDate(medication.expires_at)}`,
                  ).join("; ")
                : "nenhuma encontrada"}
            </p>
            <p>
              <strong>Último atendimento:</strong>{" "}
              {facts!.last_technical_attendance
                ? `${formatDate(facts!.last_technical_attendance.attended_at)} · ${facts!.last_technical_attendance.professional_role}`
                : "nenhum registro encontrado"}
            </p>
            <p>
              <strong>Pendências:</strong>{" "}
              {facts!.pending_items.length
                ? facts!.pending_items.map((item) =>
                    item.kind === "pas"
                      ? `PAS ${item.plan_type} · ${item.status} · vencimento ${item.due_date ? formatDate(item.due_date) : "não informado"}`
                      : `sem atendimento há ${item.days_without_attendance} dias`,
                  ).join("; ")
                : "nenhuma PAS incompleta/pendente ou ausência ≥30 dias encontrada"}
            </p>
            <p><strong>ID de auditoria:</strong> {draft.audit_id}</p>
          </section>
        </section>
      )}

      <footer className="metrics-bar" aria-live="polite">
        <span className="metrics-dot" />
        <strong>Medição desta consulta</strong>
        {metrics ? (
          <span>
            Resposta <b>{metrics.responseMs.toFixed(1)} ms</b>
            <i>·</i> Enviado <b>{metrics.requestPayloadBytes} bytes</b>
            <i>·</i> Recebido <b>{metrics.responsePayloadBytes} bytes</b>
          </span>
        ) : (
          <span>As métricas aparecem após a primeira requisição.</span>
        )}
      </footer>
    </main>
  );
}
