export type ComplianceSummary = {
  pas_initial_incomplete: number;
  pas_periodic_pending: number;
  pas_periodic_critical: number;
  no_technical_attendance_over_30_days: number;
};

export type ComplianceResident = {
  resident_id: string;
  resident_name: string;
  admitted_at: string | null;
  current_phase: "acolhimento" | "adaptacao" | "autonomia" | "reintegracao";
  initial_pas_id: string | null;
  initial_pas_status: "missing" | "incomplete" | "pending" | "completed";
  periodic_pas_id: string | null;
  periodic_pas_status: "incomplete" | "pending" | "completed" | null;
  periodic_due_date: string | null;
  days_overdue: number | null;
  periodic_critical: boolean;
  last_attended_at: string | null;
  days_without_attendance: number | null;
  technical_attendance_overdue: boolean;
  attendance_reference_missing: boolean;
};

export type ComplianceDashboard = {
  as_of: string;
  summary: ComplianceSummary;
  residents: ComplianceResident[];
};

export type PasPlan = {
  id: string;
  unit_id: string;
  resident_id: string;
  plan_type: "initial" | "periodic";
  status: "incomplete" | "pending" | "completed";
  due_date: string;
  completed_at: string | null;
  summary: string | null;
  responsible_name: string;
  created_at: string;
  updated_at: string;
};

export type TechnicalAttendance = {
  id: string;
  unit_id: string;
  resident_id: string;
  attended_at: string;
  professional_role: string;
  notes: string | null;
  created_at: string;
};
