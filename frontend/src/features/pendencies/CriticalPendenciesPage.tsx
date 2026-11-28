import { useEffect, useState } from "react";

import { ApiError, request, type RequestMetrics } from "../../api/client";
import type {
  CriticalPendency,
  CriticalPendencyKind,
  CriticalPendencyQueue,
} from "./types";

const kindLabels: Record<CriticalPendencyKind, string> = {
  pas_due_soon: "PAS periódico vencido ou com vencimento em até 5 dias",
  no_attendance_30d: "Sem atendimento técnico há 30 dias ou mais",
};

function formatDate(value: string): string {
  const date = value.length === 10 ? new Date(`${value}T00:00:00`) : new Date(value);
  return new Intl.DateTimeFormat("pt-BR").format(date);
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Não foi possível carregar a fila";
}

function errorMetrics(error: unknown): RequestMetrics | null {
  return error instanceof ApiError ? error.metrics : null;
}

function timingDescription(item: CriticalPendency): string {
  if (item.kind === "pas_due_soon") {
    const daysUntilDue = item.days_until_due ?? 0;
    if (daysUntilDue < 0) return `Atrasado há ${Math.abs(daysUntilDue)} dia(s)`;
    if (daysUntilDue === 0) return "Vence hoje";
    return `Vence em ${daysUntilDue} dia(s)`;
  }
  return `${item.days_without_attendance ?? 0} dias sem atendimento`;
}

function referenceDescription(item: CriticalPendency): string {
  if (item.kind === "pas_due_soon" && item.due_date) {
    return `Vencimento: ${formatDate(item.due_date)}`;
  }
  if (item.last_attended_at) {
    return `Último atendimento: ${formatDate(item.last_attended_at)}`;
  }
  if (item.admitted_at) {
    return `Sem atendimento registrado desde a admissão (${formatDate(item.admitted_at)})`;
  }
  return "Data de referência indisponível";
}

export default function CriticalPendenciesPage() {
  const [queue, setQueue] = useState<CriticalPendencyQueue | null>(null);
  const [metrics, setMetrics] = useState<RequestMetrics | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    request<CriticalPendencyQueue>("/api/pendencies")
      .then(({ data, metrics: resultMetrics }) => {
        if (!active) return;
        setQueue(data);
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
  }, []);

  const items = queue?.items ?? [];
  const pasCount = items.filter((item) => item.kind === "pas_due_soon").length;
  const attendanceCount = items.filter(
    (item) => item.kind === "no_attendance_30d",
  ).length;

  return (
    <main className="page-shell critical-pendencies-page">
      <header className="topbar">
        <a className="brand" href="/" aria-label="SRT Gestão início">
          <span className="brand-mark">S</span>
          <span>SRT <strong>GESTÃO</strong></span>
        </a>
        <span className="module-badge">Acompanhamento prioritário</span>
      </header>

      <section className="page-heading">
        <p className="eyebrow">ACOMPANHAMENTO DA UNIDADE</p>
        <h1>Fila de Pendências <span>Críticas</span></h1>
        <p className="subtitle">
          Moradores com PAS periódico próximo do vencimento ou sem atendimento técnico recente.
        </p>
      </section>

      <section className="medication-indicators compliance-indicators" aria-label="Contagem de pendências críticas">
        <article className="indicator-card red">
          <span>Total na fila</span>
          <strong>{items.length}</strong>
        </article>
        <article className="indicator-card orange">
          <span>PAS vencido ou vence em até 5 dias</span>
          <strong>{pasCount}</strong>
        </article>
        <article className="indicator-card amber">
          <span>Sem atendimento há 30 dias ou mais</span>
          <strong>{attendanceCount}</strong>
        </article>
      </section>

      {error && <div className="notice error-notice" role="alert">{error}</div>}
      {loading && <div className="notice">Carregando fila de pendências críticas…</div>}
      {!loading && queue && items.length === 0 && (
        <div className="notice">Nenhuma pendência crítica nesta unidade.</div>
      )}

      {queue && items.length > 0 && (
        <section className="compliance-table-card" aria-label="Fila crítica por morador">
          <div className="compliance-table-heading">
            <div>
              <p className="eyebrow">FILA DA UNIDADE</p>
              <h2>Pendências para acompanhamento</h2>
            </div>
            <span className="resident-count">Referência: {formatDate(queue.as_of)}</span>
          </div>
          <div className="table-scroll">
            <table className="compliance-table">
              <thead>
                <tr>
                  <th scope="col">Morador</th>
                  <th scope="col">Pendência</th>
                  <th scope="col">Prazo</th>
                  <th scope="col">Referência</th>
                </tr>
              </thead>
              <tbody>
                {items.map((item) => (
                  <tr className="compliance-row-critical" key={`${item.resident_id}-${item.kind}`}>
                    <th scope="row">{item.resident_name}</th>
                    <td>{kindLabels[item.kind]}</td>
                    <td className="critical-text">{timingDescription(item)}</td>
                    <td>{referenceDescription(item)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </section>
      )}

      <footer className="metrics-bar" aria-live="polite">
        <span className="metrics-dot" />
        <strong>Medição desta consulta</strong>
        {metrics ? (
          <span>
            Resposta <b>{metrics.responseMs.toFixed(1)} ms</b>
            <i>·</i> Recebido <b>{metrics.responsePayloadBytes} bytes</b>
          </span>
        ) : (
          <span>As métricas aparecem após a resposta da API.</span>
        )}
      </footer>
    </main>
  );
}
