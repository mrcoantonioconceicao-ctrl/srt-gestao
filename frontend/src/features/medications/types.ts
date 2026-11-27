export type PrescriptionStatus = "active" | "paused" | "cancelled";
export type AdministrationStatus = "administered" | "refused" | "pending";

export type MedicationPrescription = {
  id: string;
  unit_id: string;
  resident_id: string;
  resident_name: string;
  medication_name: string;
  dosage: string;
  posology: string;
  expires_at: string;
  stock_quantity: number;
  low_stock_threshold: number;
  alert_expiration: boolean;
  status: PrescriptionStatus;
  created_at: string;
  updated_at: string;
};

export type MedicationSummary = {
  ativas: number;
  a_vencer_10_dias: number;
  vencidas: number;
  estoque_baixo: number;
  estoque_zerado: number;
};

export type MedicationDashboard = {
  prescriptions: MedicationPrescription[];
  summary: MedicationSummary;
};

export type AdministrationResult = {
  administration: {
    id: string;
    status: AdministrationStatus;
  };
  stock_quantity: number;
  low_stock: boolean;
};
