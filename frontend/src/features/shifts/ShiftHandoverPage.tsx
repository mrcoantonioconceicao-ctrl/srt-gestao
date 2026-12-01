import { useEffect, useState, type FormEvent } from "react";

import { ApiError, request, type RequestMetrics } from "../../api/client";
import type {
  Evolution,
  Handover,
  Resident,
  Shift,
} from "./types";

type Props = {
  unitId: string;
  date: string;
  onDateChange: (value: string) => void;
};

const shiftLabels: Record<Shift["shift_type"], string> = {
  morning: "Manhã",
  afternoon: "Tarde",
  night: "Noite",
};
const shiftTypes: Shift["shift_type"][] = ["morning", "afternoon", "night"];

function combineMetrics(metrics: RequestMetrics[]): RequestMetrics {
  return {
    responseMs: Math.max(...metrics.map((item) => item.responseMs)),
    requestPayloadBytes: metrics.reduce(
      (total, item) => total + item.requestPayloadBytes,
      0,
    ),
    responsePayloadBytes: metrics.reduce(
      (total, item) => total + item.responsePayloadBytes,
      0,
    ),
  };
}

function errorMetrics(error: unknown): RequestMetrics | null {
  return error instanceof ApiError ? error.metrics : null;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Não foi possível concluir a operação";
}

function formatDateTime(value: string): string {
  return new Intl.DateTimeFormat("pt-BR", {
    dateStyle: "short",
    timeStyle: "short",
  }).format(new Date(value));
}

function utf8Bytes(value: string): number {
  return new TextEncoder().encode(value).byteLength;
}

export default function ShiftHandoverPage({
  unitId,
  date,
  onDateChange,
}: Props) {
  const [residents, setResidents] = useState<Resident[]>([]);
  const [shifts, setShifts] = useState<Shift[]>([]);
  const [shiftId, setShiftId] = useState("");
  const [shiftTypeToOpen, setShiftTypeToOpen] =
    useState<Shift["shift_type"]>("morning");
  const [residentId, setResidentId] = useState("");
  const [handovers, setHandovers] = useState<Handover[]>([]);
  const [evolutions, setEvolutions] = useState<Evolution[]>([]);
  const [handoverText, setHandoverText] = useState("");
  const [evolutionText, setEvolutionText] = useState("");
  const [metrics, setMetrics] = useState<RequestMetrics | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [openingShift, setOpeningShift] = useState(false);

  useEffect(() => {
    if (!unitId.trim() || !date) {
      setResidents([]);
      setShifts([]);
      setShiftId("");
      return;
    }

    let active = true;
    setLoading(true);
    setError("");
    const startedAt = performance.now();
    const query = new URLSearchParams({ unit_id: unitId.trim(), date });

    Promise.all([
      request<Resident[]>(`/api/residents?unit_id=${encodeURIComponent(unitId.trim())}`),
      request<Shift[]>(`/api/shifts?${query.toString()}`),
    ])
      .then(([residentResult, shiftResult]) => {
        if (!active) return;
        setResidents(residentResult.data.filter((resident) => resident.active));
        setShifts(shiftResult.data);
        setShiftId((current) =>
          shiftResult.data.some((shift) => shift.id === current)
            ? current
            : (shiftResult.data[0]?.id ?? ""),
        );
        setResidentId((current) =>
          residentResult.data.some((resident) => resident.id === current)
            ? current
            : (residentResult.data[0]?.id ?? ""),
        );
        setMetrics({
          ...combineMetrics([residentResult.metrics, shiftResult.metrics]),
          responseMs: performance.now() - startedAt,
        });
      })
      .catch((cause: unknown) => {
        if (!active) return;
        setError(errorMessage(cause));
        setMetrics(errorMetrics(cause));
        setResidents([]);
        setShifts([]);
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    return () => {
      active = false;
    };
  }, [unitId, date]);

  useEffect(() => {
    if (!unitId.trim() || !shiftId) {
      setHandovers([]);
      setEvolutions([]);
      return;
    }

    let active = true;
    const startedAt = performance.now();
    const query = `unit_id=${encodeURIComponent(unitId.trim())}`;
    Promise.all([
      request<Handover[]>(
        `/api/shifts/${encodeURIComponent(shiftId)}/handovers?${query}`,
      ),
      request<Evolution[]>(
        `/api/shifts/${encodeURIComponent(shiftId)}/evolutions?${query}`,
      ),
    ])
      .then(([handoverResult, evolutionResult]) => {
        if (!active) return;
        setHandovers(handoverResult.data);
        setEvolutions(evolutionResult.data);
        setMetrics({
          ...combineMetrics([handoverResult.metrics, evolutionResult.metrics]),
          responseMs: performance.now() - startedAt,
        });
      })
      .catch((cause: unknown) => {
        if (!active) return;
        setError(errorMessage(cause));
        setMetrics(errorMetrics(cause));
      });

    return () => {
      active = false;
    };
  }, [unitId, shiftId]);

  async function submitHandover(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!shiftId) return;
    setSaving(true);
    setError("");
    try {
      const result = await request<Handover>(
        `/api/shifts/${encodeURIComponent(shiftId)}/handovers`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ unit_id: unitId.trim(), content: handoverText }),
        },
      );
      setHandovers((current) => [result.data, ...current]);
      setHandoverText("");
      setMetrics(result.metrics);
    } catch (cause) {
      setError(errorMessage(cause));
      setMetrics(errorMetrics(cause));
    } finally {
      setSaving(false);
    }
  }

  async function openShift(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!date) return;
    setOpeningShift(true);
    setError("");
    try {
      const result = await request<Shift>("/api/shifts", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          shift_date: date,
          shift_type: shiftTypeToOpen,
        }),
      });
      setShifts((current) =>
        [...current.filter((shift) => shift.id !== result.data.id), result.data].sort(
          (left, right) => left.shift_type.localeCompare(right.shift_type),
        ),
      );
      setShiftId(result.data.id);
      setMetrics(result.metrics);
    } catch (cause) {
      setError(errorMessage(cause));
      setMetrics(errorMetrics(cause));
    } finally {
      setOpeningShift(false);
    }
  }

  async function submitEvolution(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!shiftId || !residentId) return;
    setSaving(true);
    setError("");
    try {
      const result = await request<Evolution>(
        `/api/shifts/${encodeURIComponent(shiftId)}/evolutions`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            unit_id: unitId.trim(),
            resident_id: residentId,
            content: evolutionText,
          }),
        },
      );
      setEvolutions((current) => [result.data, ...current]);
      setEvolutionText("");
      setMetrics(result.metrics);
    } catch (cause) {
      setError(errorMessage(cause));
      setMetrics(errorMetrics(cause));
    } finally {
      setSaving(false);
    }
  }

  const selectedShift = shifts.find((shift) => shift.id === shiftId);

  return (
    <main className="page-shell">
      <header className="topbar">
        <a className="brand" href="/" aria-label="SRT Gestão início">
          <span className="brand-mark">S</span>
          <span>SRT <strong>GESTÃO</strong></span>
        </a>
        <span className="module-badge">Módulo operacional</span>
      </header>

      <section className="page-heading">
        <p className="eyebrow">ROTINA DE CUIDADO</p>
        <h1>Passagem de turno <span>&</span> evolução rápida</h1>
        <p className="subtitle">
          Registre o essencial do plantão e mantenha a equipe alinhada.
        </p>
      </section>

      <section className="filters-panel shift-filters" aria-label="Filtros de turno">
        <label className="field date-field">
          <span>Data do turno</span>
          <input
            type="date"
            value={date}
            disabled={openingShift}
            onChange={(event) => onDateChange(event.target.value)}
          />
        </label>
        <label className="field shift-field">
          <span>Turno</span>
          <select
            value={shiftId}
            onChange={(event) => setShiftId(event.target.value)}
            disabled={shifts.length === 0}
          >
            {shifts.length === 0 && <option value="">Sem turno cadastrado</option>}
            {shifts.map((shift) => (
              <option key={shift.id} value={shift.id}>
                {shiftLabels[shift.shift_type]}
              </option>
            ))}
          </select>
        </label>
      </section>

      {error && <div className="notice error-notice" role="alert">{error}</div>}
      {!unitId.trim() && (
        <div className="notice">
          Informe a unidade para carregar os turnos e residentes disponíveis.
        </div>
      )}
      {unitId.trim() && !loading && shifts.length === 0 && (
        <div className="notice shift-open-notice">
          <p>Nenhum turno encontrado para esta unidade e data.</p>
          <form onSubmit={openShift}>
            <label className="field">
              <span>Turno para abrir</span>
              <select
                value={shiftTypeToOpen}
                onChange={(event) => {
                  const value = shiftTypes.find(
                    (shiftType) => shiftType === event.target.value,
                  );
                  if (value) setShiftTypeToOpen(value);
                }}
                disabled={openingShift}
              >
                {shiftTypes.map((shiftType) => (
                  <option key={shiftType} value={shiftType}>
                    {shiftLabels[shiftType]}
                  </option>
                ))}
              </select>
            </label>
            <button
              className="button button-primary"
              type="submit"
              disabled={openingShift}
            >
              {openingShift ? "Abrindo turno..." : "Abrir turno para esta data"}
            </button>
          </form>
        </div>
      )}

      <section className="workspace-grid">
        <article className="card">
          <div className="card-heading">
            <div className="icon-tile handover-icon" aria-hidden="true">↗</div>
            <div>
              <p className="eyebrow">COMUNICAÇÃO DA EQUIPE</p>
              <h2>Passagem de turno</h2>
            </div>
          </div>
          <form onSubmit={submitHandover}>
            <label className="field">
              <span>Resumo para a próxima equipe</span>
              <textarea
                value={handoverText}
                onChange={(event) => setHandoverText(event.target.value)}
                placeholder="Rotina, pontos de atenção e informações importantes..."
                maxLength={10000}
                rows={5}
                required
              />
            </label>
            <div className="form-footer">
              <span className="character-count">{utf8Bytes(handoverText)}/10000 B</span>
              <button
                className="button button-primary"
                type="submit"
                disabled={
                  !selectedShift ||
                  !handoverText.trim() ||
                  utf8Bytes(handoverText) > 10000 ||
                  saving
                }
              >
                {saving ? "Salvando..." : "Registrar passagem"}
              </button>
            </div>
          </form>
          <div className="record-list">
            {handovers.map((handover) => (
              <div className="record" key={handover.id}>
                <time>{formatDateTime(handover.created_at)}</time>
                <p>{handover.content}</p>
              </div>
            ))}
            {selectedShift && handovers.length === 0 && (
              <p className="empty-state">Ainda não há passagens registradas neste turno.</p>
            )}
          </div>
        </article>

        <article className="card">
          <div className="card-heading">
            <div className="icon-tile evolution-icon" aria-hidden="true">✳</div>
            <div>
              <p className="eyebrow">REGISTRO INDIVIDUAL</p>
              <h2>Evolução rápida</h2>
            </div>
          </div>
          <form onSubmit={submitEvolution}>
            <label className="field">
              <span>Morador(a)</span>
              <select
                value={residentId}
                onChange={(event) => setResidentId(event.target.value)}
                disabled={residents.length === 0}
                required
              >
                {residents.length === 0 && <option value="">Sem moradores ativos</option>}
                {residents.map((resident) => (
                  <option key={resident.id} value={resident.id}>
                    {resident.name}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>Registro do acompanhamento</span>
              <textarea
                value={evolutionText}
                onChange={(event) => setEvolutionText(event.target.value)}
                placeholder="Descreva observações e cuidados relevantes..."
                maxLength={10000}
                rows={4}
                required
              />
            </label>
            <div className="form-footer">
              <span className="character-count">{utf8Bytes(evolutionText)}/10000 B</span>
              <button
                className="button button-primary"
                type="submit"
                disabled={
                  !selectedShift ||
                  !residentId ||
                  !evolutionText.trim() ||
                  utf8Bytes(evolutionText) > 10000 ||
                  saving
                }
              >
                {saving ? "Salvando..." : "Salvar evolução"}
              </button>
            </div>
          </form>
          <div className="record-list">
            {evolutions.map((evolution) => {
              const resident = residents.find((item) => item.id === evolution.resident_id);
              return (
                <div className="record" key={evolution.id}>
                  <time>{formatDateTime(evolution.occurred_at)}</time>
                  <strong>{resident?.name ?? "Morador(a)"}</strong>
                  <p>{evolution.content}</p>
                </div>
              );
            })}
            {selectedShift && evolutions.length === 0 && (
              <p className="empty-state">Ainda não há evoluções neste turno.</p>
            )}
          </div>
        </article>
      </section>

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
