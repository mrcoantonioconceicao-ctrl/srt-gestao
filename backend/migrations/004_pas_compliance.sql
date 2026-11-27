BEGIN;

ALTER TABLE residents
    ADD COLUMN IF NOT EXISTS admitted_at DATE,
    ADD COLUMN IF NOT EXISTS current_phase TEXT NOT NULL DEFAULT 'acolhimento';

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM pg_constraint
        WHERE conname = 'residents_current_phase_check'
          AND conrelid = 'residents'::regclass
    ) THEN
        ALTER TABLE residents
            ADD CONSTRAINT residents_current_phase_check
            CHECK (current_phase IN ('acolhimento', 'adaptacao', 'autonomia', 'reintegracao'));
    END IF;
END;
$$;

CREATE TABLE pas_plans (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    resident_id UUID NOT NULL,
    plan_type TEXT NOT NULL CHECK (plan_type IN ('initial', 'periodic')),
    status TEXT NOT NULL CHECK (status IN ('incomplete', 'pending', 'completed')),
    due_date DATE NOT NULL,
    completed_at TIMESTAMPTZ,
    summary TEXT,
    responsible_name TEXT NOT NULL CHECK (length(trim(responsible_name)) > 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (resident_id, unit_id) REFERENCES residents (id, unit_id),
    UNIQUE (id, unit_id),
    CHECK (
        (status = 'completed' AND completed_at IS NOT NULL)
        OR (status <> 'completed' AND completed_at IS NULL)
    )
);

CREATE INDEX pas_plans_unit_type_status_due_idx
    ON pas_plans (unit_id, plan_type, status, due_date);

CREATE INDEX pas_plans_unit_resident_created_idx
    ON pas_plans (unit_id, resident_id, plan_type, created_at DESC);

CREATE TABLE technical_attendances (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    resident_id UUID NOT NULL,
    attended_at TIMESTAMPTZ NOT NULL,
    professional_role TEXT NOT NULL CHECK (length(trim(professional_role)) > 0),
    notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (resident_id, unit_id) REFERENCES residents (id, unit_id),
    UNIQUE (id, unit_id)
);

CREATE INDEX technical_attendances_unit_resident_attended_idx
    ON technical_attendances (unit_id, resident_id, attended_at DESC);

CREATE INDEX technical_attendances_unit_attended_idx
    ON technical_attendances (unit_id, attended_at DESC);

COMMIT;
