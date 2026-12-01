import { useEffect, useRef, useState, type ChangeEvent, type FormEvent } from "react";
import type { Html5Qrcode } from "html5-qrcode";

import { ApiError, request, type RequestMetrics } from "../../api/client";
import type { MedicationLabelScan, MedicationPrescription } from "./types";

type Props = {
  onClose: () => void;
  onBarcodeDetected: (barcode: string) => void;
  onMetrics: (metrics: RequestMetrics) => void;
  onSaved: (prescription: MedicationPrescription, metrics: RequestMetrics) => void;
};

type Resident = { id: string; name: string; active: boolean };
type ImageData = { base64: string; preview: string };
type PrescriptionForm = {
  resident_id: string;
  medication_name: string;
  active_ingredient: string;
  dosage: string;
  pharmaceutical_form: string;
  posology: string;
  expires_at: string;
  batch_number: string;
  barcode: string;
  is_high_alert: boolean;
  nursing_notes: string;
  stock_quantity: string;
  low_stock_threshold: string;
};

const initialForm: PrescriptionForm = {
  resident_id: "",
  medication_name: "",
  active_ingredient: "",
  dosage: "",
  pharmaceutical_form: "",
  posology: "",
  expires_at: "",
  batch_number: "",
  barcode: "",
  is_high_alert: false,
  nursing_notes: "",
  stock_quantity: "0",
  low_stock_threshold: "0",
};

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : "Não foi possível concluir a operação";
}

function scanErrorMessage(error: unknown): string {
  if (!(error instanceof ApiError)) return errorMessage(error);
  if (error.status === 401) {
    return "A sessão expirou ou deixou de ser válida. Entre novamente para continuar.";
  }
  if (error.status === 403) {
    return "Sua conta não tem permissão para ler ou cadastrar medicações nesta unidade.";
  }
  if (error.status === undefined) {
    return `Não foi possível conectar à API de leitura: ${error.message}`;
  }
  return `Falha HTTP ${error.status} na leitura: ${error.message}`;
}

function errorMetrics(error: unknown): RequestMetrics | null {
  return error instanceof ApiError ? error.metrics : null;
}

function compressImage(file: File): Promise<ImageData> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    const objectUrl = URL.createObjectURL(file);
    image.onload = () => {
      URL.revokeObjectURL(objectUrl);
      const ratio = Math.min(1, 1024 / image.width);
      const canvas = document.createElement("canvas");
      canvas.width = Math.max(1, Math.round(image.width * ratio));
      canvas.height = Math.max(1, Math.round(image.height * ratio));
      const context = canvas.getContext("2d");
      if (!context) {
        reject(new Error("Não foi possível processar a imagem neste navegador"));
        return;
      }
      context.drawImage(image, 0, 0, canvas.width, canvas.height);
      canvas.toBlob(
        (blob) => {
          if (!blob) {
            reject(new Error("Não foi possível comprimir a imagem"));
            return;
          }
          if (blob.size > 2 * 1024 * 1024) {
            reject(new Error("A imagem comprimida excede o limite de 2 MB"));
            return;
          }
          const reader = new FileReader();
          reader.onload = () => {
            if (typeof reader.result !== "string") {
              reject(new Error("Não foi possível ler a imagem comprimida"));
              return;
            }
            resolve({
              base64: reader.result.slice(reader.result.indexOf(",") + 1),
              preview: reader.result,
            });
          };
          reader.onerror = () => reject(new Error("Não foi possível ler a imagem comprimida"));
          reader.readAsDataURL(blob);
        },
        "image/jpeg",
        0.7,
      );
    };
    image.onerror = () => {
      URL.revokeObjectURL(objectUrl);
      reject(new Error("O arquivo selecionado não é uma imagem válida"));
    };
    image.src = objectUrl;
  });
}

export default function MedicationScanModal({
  onClose,
  onBarcodeDetected,
  onMetrics,
  onSaved,
}: Props) {
  const [residents, setResidents] = useState<Resident[]>([]);
  const [loadingResidents, setLoadingResidents] = useState(true);
  const [image, setImage] = useState<ImageData | null>(null);
  const [form, setForm] = useState(initialForm);
  const [confirmed, setConfirmed] = useState(false);
  const [scannerActive, setScannerActive] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [scanNotice, setScanNotice] = useState("");
  const scannerRef = useRef<Html5Qrcode | null>(null);

  useEffect(() => {
    let active = true;
    request<Resident[]>("/api/residents")
      .then(({ data, metrics }) => {
        if (!active) return;
        const availableResidents = data
          .filter((resident) => resident.active)
          .sort((left, right) => left.name.localeCompare(right.name, "pt-BR"));
        setResidents(availableResidents);
        setForm((current) => ({
          ...current,
          resident_id: availableResidents[0]?.id ?? "",
        }));
        onMetrics(metrics);
      })
      .catch((cause: unknown) => {
        if (active) setError(errorMessage(cause));
      })
      .finally(() => {
        if (active) setLoadingResidents(false);
      });

    return () => {
      active = false;
      const scanner = scannerRef.current;
      if (scanner?.isScanning) {
        void scanner.stop().then(() => scanner.clear()).catch((cause: unknown) => {
          console.error("Could not stop the medication barcode camera", cause);
          scanner.clear();
        });
      } else {
        scanner?.clear();
      }
    };
  }, [onMetrics]);

  function updateForm<K extends keyof PrescriptionForm>(key: K, value: PrescriptionForm[K]) {
    setForm((current) => ({ ...current, [key]: value }));
    setConfirmed(false);
  }

  async function handleImageChange(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    setError("");
    setScanNotice("");
    setImage(null);
    try {
      setImage(await compressImage(file));
    } catch (cause) {
      setError(errorMessage(cause));
    }
  }

  async function scanLabel() {
    if (!image) {
      setError("Selecione ou fotografe o rótulo antes de iniciar a leitura");
      return;
    }
    setScanning(true);
    setError("");
    setScanNotice("");
    try {
      const { data, metrics } = await request<MedicationLabelScan>(
        "/api/medications/scan-label",
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ image_base64: image.base64, mime_type: "image/jpeg" }),
        },
      );
      setForm((current) => ({
        ...current,
        medication_name: data.commercial_name,
        active_ingredient: data.active_ingredient ?? "",
        dosage: data.dosage ?? "",
        pharmaceutical_form: data.pharmaceutical_form ?? "",
        expires_at: data.expiration_date ?? "",
        batch_number: data.batch_number ?? "",
        barcode: data.barcode ?? current.barcode,
        is_high_alert: data.is_high_alert,
        nursing_notes: data.nursing_notes ?? "",
      }));
      setConfirmed(false);
      setScanNotice("Leitura concluída. Confira e corrija os campos antes de salvar.");
      onMetrics(metrics);
      if (data.barcode) onBarcodeDetected(data.barcode);
    } catch (cause) {
      setError(scanErrorMessage(cause));
      const metrics = errorMetrics(cause);
      if (metrics) onMetrics(metrics);
    } finally {
      setScanning(false);
    }
  }

  async function stopBarcodeScanner() {
    const scanner = scannerRef.current;
    if (!scanner) return;
    try {
      if (scanner.isScanning) await scanner.stop();
      scanner.clear();
      scannerRef.current = null;
      setScannerActive(false);
    } catch (cause) {
      setError(errorMessage(cause));
    }
  }

  async function startBarcodeScanner() {
    setError("");
    try {
      const { Html5Qrcode, Html5QrcodeSupportedFormats } = await import("html5-qrcode");
      const scanner = new Html5Qrcode("medication-barcode-reader", {
        verbose: false,
        formatsToSupport: [
          Html5QrcodeSupportedFormats.QR_CODE,
          Html5QrcodeSupportedFormats.EAN_13,
          Html5QrcodeSupportedFormats.EAN_8,
          Html5QrcodeSupportedFormats.UPC_A,
          Html5QrcodeSupportedFormats.UPC_E,
          Html5QrcodeSupportedFormats.CODE_128,
          Html5QrcodeSupportedFormats.CODE_39,
        ],
      });
      scannerRef.current = scanner;
      await scanner.start(
        { facingMode: "environment" },
        { fps: 10, qrbox: { width: 260, height: 130 } },
        (decodedText) => {
          updateForm("barcode", decodedText);
          onBarcodeDetected(decodedText);
          setScanNotice("Código detectado. O filtro da lista também foi atualizado.");
          void stopBarcodeScanner();
        },
        () => undefined,
      );
      setScannerActive(true);
    } catch (cause) {
      const scanner = scannerRef.current;
      scannerRef.current = null;
      scanner?.clear();
      setError(errorMessage(cause));
    }
  }

  async function savePrescription(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!confirmed) {
      setError("Confirme a conferência humana de todos os campos antes de salvar");
      return;
    }
    setSaving(true);
    setError("");
    try {
      const { data, metrics } = await request<MedicationPrescription>(
        "/api/medications/prescriptions",
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            resident_id: form.resident_id,
            medication_name: form.medication_name.trim(),
            active_ingredient: form.active_ingredient.trim() || null,
            dosage: form.dosage.trim(),
            pharmaceutical_form: form.pharmaceutical_form.trim() || null,
            posology: form.posology.trim(),
            expires_at: form.expires_at,
            batch_number: form.batch_number.trim() || null,
            barcode: form.barcode.trim() || null,
            is_high_alert: form.is_high_alert,
            nursing_notes: form.nursing_notes.trim() || null,
            stock_quantity: Number(form.stock_quantity),
            low_stock_threshold: Number(form.low_stock_threshold),
            alert_expiration: true,
            status: "active",
          }),
        },
      );
      onSaved(data, metrics);
    } catch (cause) {
      setError(errorMessage(cause));
      const metrics = errorMetrics(cause);
      if (metrics) onMetrics(metrics);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="scan-modal-backdrop" role="presentation">
      <section
        className="scan-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="scan-modal-title"
      >
        <header className="scan-modal-heading">
          <div>
            <p className="eyebrow">CADASTRO COM CONFERÊNCIA HUMANA</p>
            <h2 id="scan-modal-title">Ler rótulo de medicação</h2>
          </div>
          <button className="scan-close-button" type="button" onClick={onClose} aria-label="Fechar">
            ×
          </button>
        </header>

        {error && <div className="notice error-notice" role="alert">{error}</div>}
        {scanNotice && <div className="notice" role="status">{scanNotice}</div>}

        <div className="scan-image-row">
          <label className="button button-refusal scan-file-label">
            Fotografar ou enviar imagem
            <input
              className="scan-file-input"
              type="file"
              accept="image/*"
              capture="environment"
              onChange={handleImageChange}
            />
          </label>
          {image && (
            <div className="scan-preview">
              <img src={image.preview} alt="Prévia comprimida do rótulo" />
              <span>JPEG · máximo 1024 px · qualidade 0,7</span>
            </div>
          )}
          <button
            className="button button-primary"
            type="button"
            disabled={!image || scanning}
            onClick={scanLabel}
          >
            {scanning ? "Lendo rótulo…" : "Ler com OCR"}
          </button>
        </div>

        <div className="barcode-scan-section">
          <button
            className="button button-refusal"
            type="button"
            disabled={scannerActive}
            onClick={startBarcodeScanner}
          >
            Ler código de barras / QR
          </button>
          {scannerActive && (
            <button className="button button-refusal" type="button" onClick={stopBarcodeScanner}>
              Parar câmera
            </button>
          )}
          <div
            id="medication-barcode-reader"
            className={scannerActive ? "barcode-reader active" : "barcode-reader"}
          />
        </div>

        <form className="scan-form" onSubmit={savePrescription}>
          <div className="scan-fields-grid">
            <label className="field">
              Morador(a)
              <select
                required
                value={form.resident_id}
                disabled={loadingResidents || residents.length === 0}
                onChange={(event) => updateForm("resident_id", event.target.value)}
              >
                {residents.map((resident) => (
                  <option value={resident.id} key={resident.id}>{resident.name}</option>
                ))}
              </select>
            </label>
            <label className="field">
              Nome comercial
              <input
                required
                value={form.medication_name}
                onChange={(event) => updateForm("medication_name", event.target.value)}
                maxLength={160}
              />
            </label>
            <label className="field">
              Princípio ativo
              <input
                value={form.active_ingredient}
                onChange={(event) => updateForm("active_ingredient", event.target.value)}
                maxLength={200}
              />
            </label>
            <label className="field">
              Dosagem
              <input
                required
                value={form.dosage}
                onChange={(event) => updateForm("dosage", event.target.value)}
                maxLength={80}
              />
            </label>
            <label className="field">
              Forma farmacêutica
              <input
                value={form.pharmaceutical_form}
                onChange={(event) => updateForm("pharmaceutical_form", event.target.value)}
                maxLength={80}
              />
            </label>
            <label className="field">
              Lote
              <input
                value={form.batch_number}
                onChange={(event) => updateForm("batch_number", event.target.value)}
                maxLength={80}
              />
            </label>
            <label className="field">
              Validade
              <input
                required
                type="date"
                value={form.expires_at}
                onChange={(event) => updateForm("expires_at", event.target.value)}
              />
            </label>
            <label className="field">
              Código de barras / QR
              <input
                value={form.barcode}
                onChange={(event) => updateForm("barcode", event.target.value)}
                maxLength={100}
              />
            </label>
            <label className="field">
              Posologia / orientação
              <input
                required
                value={form.posology}
                onChange={(event) => updateForm("posology", event.target.value)}
                maxLength={500}
              />
            </label>
            <label className="field">
              Estoque inicial (doses)
              <input
                required
                type="number"
                min="0"
                step="1"
                value={form.stock_quantity}
                onChange={(event) => updateForm("stock_quantity", event.target.value)}
              />
            </label>
            <label className="field">
              Limite de estoque baixo
              <input
                required
                type="number"
                min="0"
                step="1"
                value={form.low_stock_threshold}
                onChange={(event) => updateForm("low_stock_threshold", event.target.value)}
              />
            </label>
            <label className="field scan-notes-field">
              Observações de enfermagem
              <textarea
                rows={3}
                value={form.nursing_notes}
                onChange={(event) => updateForm("nursing_notes", event.target.value)}
                maxLength={1000}
              />
            </label>
          </div>

          <label className={form.is_high_alert ? "high-alert-toggle is-high-alert" : "high-alert-toggle"}>
            <input
              type="checkbox"
              checked={form.is_high_alert}
              onChange={(event) => updateForm("is_high_alert", event.target.checked)}
            />
            <span>
              <strong>Medicamento de alta vigilância (MAV)</strong>
              {form.is_high_alert && <small>Alerta identificado: confira concentração e administração com atenção.</small>}
            </span>
          </label>

          <label className="human-confirmation">
            <input
              required
              type="checkbox"
              checked={confirmed}
              onChange={(event) => setConfirmed(event.target.checked)}
            />
            Conferi e corrigi os dados do rótulo; confirmo que estão corretos para cadastro.
          </label>

          <footer className="scan-form-footer">
            <button className="button button-refusal" type="button" onClick={onClose}>
              Cancelar
            </button>
            <button
              className="button button-primary"
              type="submit"
              disabled={
                saving ||
                loadingResidents ||
                residents.length === 0 ||
                !confirmed
              }
            >
              {saving ? "Salvando…" : "Confirmar e salvar"}
            </button>
          </footer>
        </form>
      </section>
    </div>
  );
}
