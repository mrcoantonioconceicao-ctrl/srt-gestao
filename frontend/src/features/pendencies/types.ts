export type CriticalPendencyKind = "pas_due_soon" | "no_attendance_30d";

export type CriticalPendency = {
  resident_id: string;
  resident_name: string;
  kind: CriticalPendencyKind;
  due_date: string | null;
  days_until_due: number | null;
  admitted_at: string | null;
  last_attended_at: string | null;
  days_without_attendance: number | null;
};

export type CriticalPendencyQueue = {
  as_of: string;
  items: CriticalPendency[];
};
