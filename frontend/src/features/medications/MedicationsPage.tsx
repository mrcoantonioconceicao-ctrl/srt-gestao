import { useCallback, useEffect, useState } from "react";

import { ApiError, request, type RequestMetrics } from "../../api/client";
import MedicationScanModal from "./MedicationScanModal";
import type {
  AdministrationResult,
  AdministrationStatus,
  MedicationDashboard,
  MedicationPrescription,
  MedicationSummary,
} from "./types";

type Props = {
  unitId: string;
};

const emptySummary: MedicationSummary = {
  ativas: 0,
  a_vencer_10_dias: 0,
  vencidas: 0,
  estoque_baixo: 0,
  estoque_zerado: 0,
};

function localToday(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(
    now.getDate(),
  ).padStart(2, "0")}`;
}

function dateAfterDays(days: number): string {
  const date = new Date();
  date.setDate(date.getDate() + days);
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(
    date.getDate(),
  ).padStart(2, "0")}`;
}

function formatExpiry(value: string): string {
  return new Intl.DateTimeFormat("pt-BR", { dateStyle: "medium" }).format(
    new Date(`${value}T00:00:00`),
  );
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Não foi possível concluir a operação";
}

function errorMetrics(error: unknown): RequestMetrics | null {
  return error instanceof ApiError ? error.metrics : null;
}

const indicators: {
  key: keyof MedicationSummary;
  label: string;
  tone: string;
}[] = [
  { key: "ativas", label: "Ativas", tone: "green" },
  { key: "a_vencer_10_dias", label: "À vencer", tone: "amber" },
  { key: "vencidas", label: "Vencidas", tone: "red" },
  { key: "estoque_baixo", label: "Estoque baixo", tone: "orange" },
  { key: "estoque_zerado", label: "Estoque zerado", tone: "red" },
];

export default function MedicationsPage({ unitId }: Props) {
  const [prescriptions, setPrescriptions] = useState<MedicationPrescription[]>([]);
  const [summary, setSummary] = useState(emptySummary);
  const [metrics, setMetrics] = useState<RequestMetrics | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [loading, setLoading] = useState(false);
  const [savingId, setSavingId] = useState("");
  const [scanModalOpen, setScanModalOpen] = useState(false);
  const [searchTerm, setSearchTerm] = useState("");

  const updateMetrics = useCallback((value: RequestMetrics) => {
    setMetrics(value);
  }, []);

  useEffect(() => {
    if (!unitId.trim()) {
      setPrescriptions([]);
      setSummary(emptySummary);
      setMetrics(null);
      return;
    }

    let active = true;
    setLoading(true);
    setError("");
    setNotice("");
    const query = new URLSearchParams({ unit_id: unitId.trim() });

    request<MedicationDashboard>(`/api/medications?${query.toString()}`)
      .then(({ data, metrics: requestMetrics }) => {
        if (!active) return;
        setPrescriptions(data.prescriptions);
        setSummary(data.summary);
        setMetrics(requestMetrics);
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
  }, [unitId]);

  async function registerDose(
    prescription: MedicationPrescription,
    status: Extract<AdministrationStatus, "administered" | "refused">,
  ) {
    setSavingId(prescription.id);
    setError("");
    setNotice("");
    const now = new Date().toISOString();
    try {
      const { data, metrics: requestMetrics } = await request<AdministrationResult>(
        `/api/medications/prescriptions/${encodeURIComponent(prescription.id)}/administrations`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            unit_id: unitId.trim(),
            scheduled_at: now,
            administered_at: status === "administered" ? now : null,
            status,
          }),
        },
      );

      const previouslyLow =
        prescription.stock_quantity > 0 &&
        prescription.stock_quantity <= prescription.low_stock_threshold;
      const nowZero = data.stock_quantity === 0;
      setPrescriptions((current) =>
        current.map((item) =>
          item.id === prescription.id
            ? { ...item, stock_quantity: data.stock_quantity }
            : item,
        ),
      );
      setSummary((current) => ({
        ...current,
        estoque_baixo:
          current.estoque_baixo -
          Number(previouslyLow) +
          Number(data.low_stock),
        estoque_zerado:
          current.estoque_zerado -
          Number(prescription.stock_quantity === 0) +
          Number(nowZero),
      }));
      setMetrics(requestMetrics);
      setNotice(
        status === "administered"
          ? data.low_stock
            ? "Dose registrada. Atenção: o estoque está baixo."
            : `Dose registrada. Estoque restante: ${data.stock_quantity}.`
          : "Recusa registrada; o estoque não foi alterado.",
      );
    } catch (cause) {
      setError(errorMessage(cause));
      setMetrics(errorMetrics(cause));
    } finally {
      setSavingId("");
    }
  }

  const search = searchTerm.trim().toLocaleLowerCase("pt-BR");
  const filteredPrescriptions = prescriptions.filter((prescription) =>
    [
      prescription.resident_name,
      prescription.medication_name,
      prescription.active_ingredient ?? "",
      prescription.barcode ?? "",
    ].some((value) => value.toLocaleLowerCase("pt-BR").includes(search)),
  );
  const grouped = filteredPrescriptions.reduce<Map<string, MedicationPrescription[]>>(
    (groups, prescription) => {
      const residentPrescriptions = groups.get(prescription.resident_id) ?? [];
      residentPrescriptions.push(prescription);
      groups.set(prescription.resident_id, residentPrescriptions);
      return groups;
    },
    new Map(),
  );

  return (
    <main className="page-shell medication-page">
      <header className="topbar">
        <a className="brand" href="/" aria-label="SRT Gestão início">
          <span className="brand-mark">S</span>
          <span>SRT <strong>GESTÃO</strong></span>
        </a>
        <span className="module-badge">Módulo de cuidado</span>
      </header>

      <section className="page-heading">
        <p className="eyebrow">SEGURANÇA E CONTINUIDADE DO CUIDADO</p>
        <h1>Medicações <span>&</span> receitas</h1>
        <p className="subtitle">
          Acompanhe validade, estoque e registros de administração por morador.
        </p>
      </section>

      <section className="medication-indicators" aria-label="Indicadores de medicação">
        {indicators.map((indicator) => (
          <article className={`indicator-card ${indicator.tone}`} key={indicator.key}>
            <span>{indicator.label}</span>
            <strong>{summary[indicator.key]}</strong>
          </article>
        ))}
      </section>

      {error && <div className="notice error-notice" role="alert">{error}</div>}
      {notice && <div className="notice success-notice" role="status">{notice}</div>}
      {!unitId.trim() && (
        <div className="notice">
          Informe a unidade para carregar as prescrições e os alertas.
        </div>
      )}
      {unitId.trim() && !loading && prescriptions.length === 0 && !error && (
        <div className="notice">
          Nenhuma prescrição cadastrada para esta unidade.
        </div>
      )}

      <div className="medication-toolbar">
        <label className="field">
          Busca rápida por morador, medicamento ou código de barras
          <input
            type="search"
            value={searchTerm}
            onChange={(event) => setSearchTerm(event.target.value)}
            placeholder="Digite ou leia o código"
          />
        </label>
        <button
          className="button button-primary"
          type="button"
          disabled={!unitId.trim()}
          onClick={() => setScanModalOpen(true)}
        >
          Cadastrar por foto
        </button>
      </div>
      {search && filteredPrescriptions.length === 0 && (
        <div className="notice">Nenhuma medicação corresponde a “{searchTerm}”.</div>
      )}

      <section className="medication-list" aria-label="Prescrições por morador">
        {[...grouped.entries()].map(([residentId, residentPrescriptions]) => (
          <section className="resident-group" key={residentId}>
            <header className="resident-heading">
              <span className="resident-avatar" aria-hidden="true">
                {residentPrescriptions[0].resident_name.slice(0, 1).toLocaleUpperCase("pt-BR")}
              </span>
              <div>
                <p className="eyebrow">MORADOR(A)</p>
                <h2>{residentPrescriptions[0].resident_name}</h2>
              </div>
              <span className="resident-count">
                {residentPrescriptions.length}{" "}
                {residentPrescriptions.length === 1 ? "prescrição" : "prescrições"}
              </span>
            </header>
            <div className="prescription-grid">
              {residentPrescriptions.map((prescription) => {
                const expired = prescription.expires_at < localToday();
                const inactive = prescription.status !== "active" || expired;
                const lowStock =
                  prescription.stock_quantity > 0 &&
                  prescription.stock_quantity <= prescription.low_stock_threshold;
                return (
                  <article className="prescription-card" key={prescription.id}>
                    <div className="prescription-title-row">
                      <div>
                        <h3>{prescription.medication_name}</h3>
                        <p>{prescription.dosage}</p>
                      </div>
                      <span className={`status-pill ${expired ? "expired" : prescription.status}`}>
                        {expired ? "Vencida" : statusLabel(prescription.status)}
                      </span>
                    </div>
                    <p className="posology">{prescription.posology}</p>
                    <div className="prescription-facts">
                      <span>
                        Validade <strong>{formatExpiry(prescription.expires_at)}</strong>
                      </span>
                      <span>
                        Estoque{" "}
                        <strong className={lowStock || prescription.stock_quantity === 0 ? "stock-alert" : ""}>
                          {prescription.stock_quantity} doses
                        </strong>
                      </span>
                    </div>
                    {prescription.stock_quantity === 0 && (
                      <p className="prescription-warning">Estoque zerado</p>
                    )}
                    {lowStock && (
                      <p className="prescription-warning">Abaixo do limite definido</p>
                    )}
                    <div className="dose-actions">
                      <button
                        className="button button-primary"
                        type="button"
                        disabled={
                          inactive ||
                          prescription.stock_quantity < 1 ||
                          savingId !== ""
                        }
                        onClick={() => registerDose(prescription, "administered")}
                      >
                        Dose administrada
                      </button>
                      <button
                        className="button button-refusal"
                        type="button"
                        disabled={inactive || savingId !== ""}
                        onClick={() => registerDose(prescription, "refused")}
                      >
                        Recusa
                      </button>
                    </div>
                  </article>
                );
              })}
            </div>
          </section>
        ))}
      </section>

      {scanModalOpen && (
        <MedicationScanModal
          onClose={() => setScanModalOpen(false)}
          onBarcodeDetected={setSearchTerm}
          onMetrics={updateMetrics}
          onSaved={(prescription, requestMetrics) => {
            setPrescriptions((current) => [prescription, ...current]);
            const active = prescription.status === "active";
            const today = localToday();
            const expiresWithinTenDays =
              prescription.expires_at >= today &&
              prescription.expires_at <= dateAfterDays(10);
            setSummary((current) => ({
              ...current,
              ativas: current.ativas + Number(active),
              a_vencer_10_dias:
                current.a_vencer_10_dias +
                Number(active && prescription.alert_expiration && expiresWithinTenDays),
              vencidas:
                current.vencidas +
                Number(active && prescription.expires_at < today),
              estoque_baixo:
                current.estoque_baixo +
                Number(
                  active &&
                    prescription.stock_quantity > 0 &&
                    prescription.stock_quantity <= prescription.low_stock_threshold,
                ),
              estoque_zerado:
                current.estoque_zerado +
                Number(active && prescription.stock_quantity === 0),
            }));
            setMetrics(requestMetrics);
            setNotice("Prescrição cadastrada após conferência humana.");
            setError("");
            setScanModalOpen(false);
          }}
        />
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

function statusLabel(status: MedicationPrescription["status"]): string {
  switch (status) {
    case "active":
      return "Ativa";
    case "paused":
      return "Pausada";
    case "cancelled":
      return "Cancelada";
  }
}
