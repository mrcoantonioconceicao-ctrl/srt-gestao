import { useEffect, useState } from "react";

import { ApiError, request, type RequestMetrics } from "../../api/client";

type Resident = {
  id: string;
  name: string;
  admitted_at: string | null;
  current_phase: string;
  active: boolean;
};

type EventType = "all" | "evolution" | "medication" | "pas" | "technical_attendance";

type ChartEvent = {
  id: string;
  event_type: Exclude<EventType, "all">;
  occurred_at: string;
  title: string;
  detail: string;
  status: string | null;
};

type ResidentChart = { resident: Resident; events: ChartEvent[] };

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : "Não foi possível carregar a visão 360°";
}

function errorMetrics(error: unknown): RequestMetrics | null {
  return error instanceof ApiError ? error.metrics : null;
}

const labels: Record<EventType, string> = {
  all: "Todos os eventos",
  evolution: "Evoluções e turnos",
  medication: "Medicações",
  pas: "PAS",
  technical_attendance: "Atendimentos técnicos",
};

function formatDate(value: string): string {
  return new Date(value).toLocaleString("pt-BR", { dateStyle: "short", timeStyle: "short" });
}

export default function ResidentChartPage() {
  const [residents, setResidents] = useState<Resident[]>([]);
  const [residentId, setResidentId] = useState("");
  const [eventType, setEventType] = useState<EventType>("all");
  const [chart, setChart] = useState<ResidentChart | null>(null);
  const [metrics, setMetrics] = useState<RequestMetrics | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);

  useEffect(() => {
    request<Resident[]>("/api/residents")
      .then(({ data }) => {
        setResidents(data.filter((resident) => resident.active));
        if (data[0]) setResidentId(data[0].id);
      })
      .catch((cause: unknown) => setError(errorText(cause)));
  }, []);

  useEffect(() => {
    if (!residentId) return;
    let active = true;
    setLoading(true);
    setError("");
    const suffix = eventType === "all" ? "" : `?event_type=${encodeURIComponent(eventType)}`;
    request<ResidentChart>(`/api/residents/${encodeURIComponent(residentId)}/chart${suffix}`)
      .then(({ data, metrics: resultMetrics }) => {
        if (!active) return;
        setChart(data);
        setMetrics(resultMetrics);
      })
      .catch((cause: unknown) => {
        if (!active) return;
        setError(errorText(cause));
        setMetrics(errorMetrics(cause));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => { active = false; };
  }, [residentId, eventType]);

  return (
    <main className="page-shell">
      <header className="topbar">
        <div className="brand"><span className="brand-mark">S</span><span>SRT <strong>GESTÃO</strong></span></div>
        <span className="module-badge">Módulo 6 · Visão 360°</span>
      </header>
      <section className="page-heading">
        <p className="eyebrow">HISTÓRICO INTEGRADO</p>
        <h1>Visão 360° <span>do morador</span></h1>
        <p className="subtitle">Consulte, em uma única linha do tempo, os principais registros de cuidado.</p>
      </section>
      <section className="filters-panel chart-filters" aria-label="Filtros da visão 360">
        <label className="field"><span>Morador</span><select value={residentId} onChange={(event) => setResidentId(event.target.value)}>
          {residents.length === 0 && <option value="">Nenhum morador disponível</option>}
          {residents.map((resident) => <option key={resident.id} value={resident.id}>{resident.name}</option>)}
        </select></label>
        <label className="field"><span>Tipo de evento</span><select value={eventType} onChange={(event) => setEventType(event.target.value as EventType)}>
          {Object.entries(labels).map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select></label>
      </section>
      {error && <div className="notice error-notice" role="alert">{error}</div>}
      {chart && <section className="chart-card card">
        <div className="card-heading"><div><p className="eyebrow">MORADOR</p><h2>{chart.resident.name}</h2></div><span className="resident-count">{chart.events.length} evento(s)</span></div>
        {loading ? <p className="empty-state">Carregando...</p> : chart.events.length === 0 ? <p className="empty-state">Nenhum evento para este filtro.</p> : <div className="record-list">
          {chart.events.map((event) => <article className="record" key={`${event.event_type}-${event.id}`}><time>{formatDate(event.occurred_at)}</time><strong>{event.title}{event.status ? ` · ${event.status}` : ""}</strong><p>{event.detail}</p></article>)}
        </div>}
      </section>}
      <footer className="metrics-bar" aria-live="polite"><span className="metrics-dot" /><strong>Medição da consulta</strong>{metrics ? <span>Resposta <b>{metrics.responseMs.toFixed(1)} ms</b> · Recebido <b>{metrics.responsePayloadBytes} bytes</b></span> : <span>As métricas aparecem após a consulta.</span>}</footer>
    </main>
  );
}
