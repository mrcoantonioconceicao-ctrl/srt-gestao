import { useEffect, useMemo, useState } from "react";

import { ApiError, request, type RequestMetrics } from "../../api/client";
import type { ComplianceDashboard, ComplianceResident, PasPlan, TechnicalAttendance } from "./types";

type Props = {
  unitId: string;
  onUnitIdChange: (value: string) => void;
};

type SortColumn = "resident_name" | "current_phase" | "pas_status" | "days_without_attendance";

const emptySummary = {
  pas_initial_incomplete: 0,
  pas_periodic_pending: 0,
  pas_periodic_critical: 0,
  no_technical_attendance_over_30_days: 0,
};

const phaseLabels: Record<ComplianceResident["current_phase"], string> = {
  acolhimento: "Acolhimento",
  adaptacao: "Adaptação",
  autonomia: "Autonomia",
  reintegracao: "Reintegração",
};

const initialStatusLabels: Record<ComplianceResident["initial_pas_status"], string> = {
  missing: "Ausente",
  incomplete: "Incompleto",
  pending: "Pendente",
  completed: "Concluído",
};

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Não foi possível concluir a operação";
}

function errorMetrics(error: unknown): RequestMetrics | null {
  return error instanceof ApiError ? error.metrics : null;
}

function pasStatusLabel(resident: ComplianceResident): string {
  const initial = initialStatusLabels[resident.initial_pas_status];
  if (!resident.periodic_pas_status) return `Inicial: ${initial}`;
  const periodic =
    resident.periodic_pas_status === "completed" ? "Concluído" : "Pendente";
  return `Inicial: ${initial} · Periódico: ${periodic}`;
}

function sortValue(resident: ComplianceResident, column: SortColumn): string | number {
  switch (column) {
    case "resident_name":
      return resident.resident_name.toLocaleLowerCase("pt-BR");
    case "current_phase":
      return phaseLabels[resident.current_phase];
    case "pas_status":
      return pasStatusLabel(resident).toLocaleLowerCase("pt-BR");
    case "days_without_attendance":
      return resident.days_without_attendance ?? -1;
  }
}

export default function CompliancePage({ unitId, onUnitIdChange }: Props) {
  const [unitEntry, setUnitEntry] = useState(unitId);
  const [dashboard, setDashboard] = useState<ComplianceDashboard | null>(null);
  const [metrics, setMetrics] = useState<RequestMetrics | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(false);
  const [savingResidentId, setSavingResidentId] = useState("");
  const [professionalRole, setProfessionalRole] = useState("");
  const [responsibleName, setResponsibleName] = useState("");
  const [sortColumn, setSortColumn] = useState<SortColumn | null>(null);
  const [sortDescending, setSortDescending] = useState(true);
  const [refreshKey, setRefreshKey] = useState(0);

  useEffect(() => setUnitEntry(unitId), [unitId]);

  useEffect(() => {
    if (!unitId.trim()) {
      setDashboard(null);
      setMetrics(null);
      return;
    }

    let active = true;
    setLoading(true);
    setError("");
    setNotice("");
    const query = new URLSearchParams({ unit_id: unitId.trim() });
    request<ComplianceDashboard>(`/api/compliance/dashboard?${query.toString()}`)
      .then(({ data, metrics: resultMetrics }) => {
        if (!active) return;
        setDashboard(data);
        setMetrics(resultMetrics);
      })
      .catch((cause: unknown) => {
        if (!active) return;
        setError(errorMessage(cause));
        setMetrics(errorMetrics(cause));
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    return () => {
      active = false;
    };
  }, [unitId, refreshKey]);

  const residents = useMemo(() => {
    const rows = [...(dashboard?.residents ?? [])];
    if (sortColumn) {
      rows.sort((left, right) => {
        const a = sortValue(left, sortColumn);
        const b = sortValue(right, sortColumn);
        const comparison = typeof a === "number" && typeof b === "number"
          ? a - b
          : String(a).localeCompare(String(b), "pt-BR");
        return sortDescending ? -comparison : comparison;
      });
    }
    return rows;
  }, [dashboard, sortColumn, sortDescending]);

  function changeSort(column: SortColumn) {
    if (sortColumn === column) {
      setSortDescending((current) => !current);
    } else {
      setSortColumn(column);
      setSortDescending(column === "days_without_attendance");
    }
  }

  async function createInitialPas(resident: ComplianceResident) {
    const responsible = responsibleName.trim();
    if (!responsible) {
      setError("Informe o responsável antes de criar um PAS inicial.");
      return;
    }
    setSavingResidentId(resident.resident_id);
    setError("");
    setNotice("");
    try {
      const { metrics: resultMetrics } = await request<PasPlan>("/api/compliance/pas", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          unit_id: unitId.trim(),
          resident_id: resident.resident_id,
          plan_type: "initial",
          due_date: dashboard?.as_of ?? new Date().toISOString().slice(0, 10),
          responsible_name: responsible,
        }),
      });
      setMetrics(resultMetrics);
      setNotice(`PAS inicial criado para ${resident.resident_name}.`);
      setRefreshKey((current) => current + 1);
    } catch (cause) {
      setError(errorMessage(cause));
      setMetrics(errorMetrics(cause));
    } finally {
      setSavingResidentId("");
    }
  }

  async function completePas(resident: ComplianceResident, pasId: string, label: string) {
    setSavingResidentId(resident.resident_id);
    setError("");
    setNotice("");
    try {
      const { metrics: resultMetrics } = await request<PasPlan>(
        `/api/compliance/pas/${encodeURIComponent(pasId)}/complete`,
        {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ unit_id: unitId.trim() }),
        },
      );
      setMetrics(resultMetrics);
      setNotice(`${label} concluído para ${resident.resident_name}.`);
      setRefreshKey((current) => current + 1);
    } catch (cause) {
      setError(errorMessage(cause));
      setMetrics(errorMetrics(cause));
    } finally {
      setSavingResidentId("");
    }
  }

  async function registerAttendance(resident: ComplianceResident) {
    const role = professionalRole.trim();
    if (!role) {
      setError("Informe a função profissional antes de registrar atendimento.");
      return;
    }
    setSavingResidentId(resident.resident_id);
    setError("");
    setNotice("");
    const now = new Date().toISOString();
    try {
      const { metrics: resultMetrics } = await request<TechnicalAttendance>(
        "/api/compliance/attendances",
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            unit_id: unitId.trim(),
            resident_id: resident.resident_id,
            attended_at: now,
            professional_role: role,
          }),
        },
      );
      setMetrics(resultMetrics);
      setNotice(`Atendimento técnico registrado para ${resident.resident_name}.`);
      setRefreshKey((current) => current + 1);
    } catch (cause) {
      setError(errorMessage(cause));
      setMetrics(errorMetrics(cause));
    } finally {
      setSavingResidentId("");
    }
  }

  const summary = dashboard?.summary ?? emptySummary;

  return (
    <main className="page-shell compliance-page">
      <header className="topbar">
        <a className="brand" href="/" aria-label="SRT Gestão início">
          <span className="brand-mark">S</span>
          <span>SRT <strong>GESTÃO</strong></span>
        </a>
        <span className="module-badge">Acompanhamento socioassistencial</span>
      </header>

      <section className="page-heading">
        <p className="eyebrow">PENDÊNCIAS E ACOMPANHAMENTO</p>
        <h1>Pendências <span>&</span> PAS</h1>
        <p className="subtitle">
          Priorize planos em atraso e acompanhe a continuidade do atendimento técnico.
        </p>
      </section>

      <section className="filters-panel medication-filters" aria-label="Unidade">
        <label className="field unit-field">
          <span>Unidade (UUID)</span>
          <input
            value={unitEntry}
            onChange={(event) => setUnitEntry(event.target.value)}
            onBlur={() => onUnitIdChange(unitEntry.trim())}
            onKeyDown={(event) => {
              if (event.key === "Enter") onUnitIdChange(unitEntry.trim());
            }}
            placeholder="Informe o identificador da unidade"
            spellCheck={false}
          />
        </label>
      </section>

      <section className="medication-indicators compliance-indicators" aria-label="Indicadores de pendências">
        <article className="indicator-card red">
          <span>PAS inicial incompleto</span>
          <strong>{summary.pas_initial_incomplete}</strong>
        </article>
        <article className="indicator-card orange">
          <span>PAS periódico crítico (≥ 5d)</span>
          <strong>{summary.pas_periodic_critical}</strong>
        </article>
        <article className="indicator-card amber">
          <span>Sem atendimento &gt; 30d</span>
          <strong>{summary.no_technical_attendance_over_30_days}</strong>
        </article>
      </section>

      {error && <div className="notice error-notice" role="alert">{error}</div>}
      {notice && <div className="notice success-notice" role="status">{notice}</div>}
      {!unitId.trim() && (
        <div className="notice">Informe a unidade para carregar as pendências e os planos.</div>
      )}
      {unitId.trim() && loading && <div className="notice">Carregando indicadores…</div>}
      {unitId.trim() && dashboard && dashboard.residents.length === 0 && !loading && (
        <div className="notice">Nenhuma pendência crítica ou plano incompleto nesta unidade.</div>
      )}

      {dashboard && (
        <section className="compliance-table-card" aria-label="Pendências por morador">
          <div className="compliance-table-heading">
            <div>
              <p className="eyebrow">VISÃO POR MORADOR</p>
              <h2>Pendências que exigem acompanhamento</h2>
            </div>
            <label className="field professional-role-field">
              <span>Função profissional</span>
              <input
                value={professionalRole}
                onChange={(event) => setProfessionalRole(event.target.value)}
                placeholder="Informe para registrar atendimento"
                maxLength={150}
              />
            </label>
            <label className="field professional-role-field">
              <span>Responsável pelo PAS</span>
              <input
                value={responsibleName}
                onChange={(event) => setResponsibleName(event.target.value)}
                placeholder="Informe o nome do responsável"
                maxLength={150}
              />
            </label>
          </div>
          <div className="table-scroll">
            <table className="compliance-table">
              <thead>
                <tr>
                  <SortableHeader label="Morador" column="resident_name" active={sortColumn} descending={sortDescending} onSort={changeSort} />
                  <SortableHeader label="Fase atual" column="current_phase" active={sortColumn} descending={sortDescending} onSort={changeSort} />
                  <SortableHeader label="Status PAS" column="pas_status" active={sortColumn} descending={sortDescending} onSort={changeSort} />
                  <SortableHeader label="Dias sem atendimento" column="days_without_attendance" active={sortColumn} descending={sortDescending} onSort={changeSort} />
                  <th scope="col">Ações</th>
                </tr>
              </thead>
              <tbody>
                {residents.map((resident) => {
                  const saving = savingResidentId === resident.resident_id;
                  const critical = resident.periodic_critical || resident.technical_attendance_overdue;
                  const initialPasId = resident.initial_pas_id;
                  const periodicPasId = resident.periodic_pas_id;
                  return (
                    <tr className={critical ? "compliance-row-critical" : ""} key={resident.resident_id}>
                      <th scope="row">
                        <strong>{resident.resident_name}</strong>
                        {resident.days_overdue !== null && resident.days_overdue > 0 && (
                          <small className={resident.periodic_critical ? "critical-text" : ""}>
                            PAS periódico: {resident.days_overdue}d de atraso
                          </small>
                        )}
                      </th>
                      <td>{phaseLabels[resident.current_phase]}</td>
                      <td>
                        <span className={`compliance-status ${resident.initial_pas_status === "completed" ? "status-complete" : "status-pending"}`}>
                          {pasStatusLabel(resident)}
                        </span>
                      </td>
                      <td className={resident.technical_attendance_overdue ? "critical-text" : ""}>
                        {resident.days_without_attendance === null
                          ? "Sem data de referência"
                          : `${resident.days_without_attendance} dias`}
                      </td>
                      <td>
                        <div className="compliance-actions">
                          {resident.initial_pas_status === "missing" ? (
                            <button
                              className="button button-primary"
                              type="button"
                              disabled={saving || !responsibleName.trim()}
                              onClick={() => void createInitialPas(resident)}
                            >
                              Criar PAS inicial
                            </button>
                          ) : initialPasId && resident.initial_pas_status !== "completed" ? (
                            <button
                              className="button button-primary"
                              type="button"
                              disabled={saving}
                              onClick={() => void completePas(resident, initialPasId, "PAS inicial")}
                            >
                              Concluir PAS inicial
                            </button>
                          ) : null}
                          {periodicPasId && resident.periodic_pas_status !== "completed" && (
                            <button
                              className="button button-secondary"
                              type="button"
                              disabled={saving}
                              onClick={() => void completePas(resident, periodicPasId, "PAS periódico")}
                            >
                              Concluir PAS periódico
                            </button>
                          )}
                          <button
                            className="button button-refusal"
                            type="button"
                            disabled={saving || !professionalRole.trim()}
                            onClick={() => void registerAttendance(resident)}
                          >
                            Registrar atendimento
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </section>
      )}

      <footer className="metrics-bar" aria-live="polite">
        <span className="metrics-dot" />
        <strong>Medição desta sessão</strong>
        {metrics ? (
          <span>
            Resposta <b>{metrics.responseMs.toFixed(1)} ms</b>
            <i>·</i> Enviado <b>{metrics.requestPayloadBytes} B</b>
            <i>·</i> Recebido <b>{metrics.responsePayloadBytes} B</b>
          </span>
        ) : (
          <span>As métricas aparecem após a primeira requisição.</span>
        )}
      </footer>
    </main>
  );
}

function SortableHeader({
  label,
  column,
  active,
  descending,
  onSort,
}: {
  label: string;
  column: SortColumn;
  active: SortColumn | null;
  descending: boolean;
  onSort: (column: SortColumn) => void;
}) {
  const indicator = active === column ? (descending ? " ↓" : " ↑") : "";
  return (
    <th scope="col">
      <button className="table-sort-button" type="button" onClick={() => onSort(column)}>
        {label}{indicator}
      </button>
    </th>
  );
}
