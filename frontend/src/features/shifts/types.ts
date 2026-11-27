export type Resident = {
  id: string;
  unit_id: string;
  full_name: string;
  active: boolean;
};

export type Shift = {
  id: string;
  unit_id: string;
  shift_date: string;
  shift_type: "morning" | "afternoon" | "night";
};

export type Handover = {
  id: string;
  unit_id: string;
  shift_id: string;
  content: string;
  author_id: string | null;
  created_at: string;
};

export type Evolution = {
  id: string;
  unit_id: string;
  shift_id: string;
  resident_id: string;
  content: string;
  author_id: string | null;
  occurred_at: string;
};
