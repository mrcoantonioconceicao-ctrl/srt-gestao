BEGIN;

CREATE TABLE prescriptions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    resident_id UUID NOT NULL,
    medication_name TEXT NOT NULL CHECK (length(trim(medication_name)) > 0),
    dosage TEXT NOT NULL CHECK (length(trim(dosage)) > 0),
    posology TEXT NOT NULL CHECK (length(trim(posology)) > 0),
    expires_at DATE NOT NULL,
    stock_quantity INTEGER NOT NULL DEFAULT 0 CHECK (stock_quantity >= 0),
    low_stock_threshold INTEGER NOT NULL DEFAULT 0 CHECK (low_stock_threshold >= 0),
    alert_expiration BOOLEAN NOT NULL DEFAULT TRUE,
    status TEXT NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'paused', 'cancelled')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (resident_id, unit_id) REFERENCES residents (id, unit_id),
    UNIQUE (id, unit_id)
);

CREATE INDEX prescriptions_unit_status_resident_idx
    ON prescriptions (unit_id, status, resident_id);

CREATE INDEX prescriptions_unit_expiration_idx
    ON prescriptions (unit_id, expires_at)
    WHERE status = 'active';

CREATE INDEX prescriptions_unit_low_stock_idx
    ON prescriptions (unit_id, stock_quantity)
    WHERE status = 'active'
      AND stock_quantity > 0
      AND stock_quantity <= low_stock_threshold;

CREATE INDEX prescriptions_unit_zero_stock_idx
    ON prescriptions (unit_id, id)
    WHERE status = 'active' AND stock_quantity = 0;

CREATE TABLE medication_administrations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    prescription_id UUID NOT NULL,
    dose TEXT NOT NULL CHECK (length(trim(dose)) > 0),
    scheduled_at TIMESTAMPTZ NOT NULL,
    administered_at TIMESTAMPTZ,
    status TEXT NOT NULL CHECK (status IN ('administered', 'refused', 'pending')),
    notes TEXT,
    recorded_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (prescription_id, unit_id) REFERENCES prescriptions (id, unit_id),
    UNIQUE (id, unit_id),
    CHECK (
        (status = 'administered' AND administered_at IS NOT NULL)
        OR (status IN ('refused', 'pending') AND administered_at IS NULL)
    )
);

CREATE INDEX medication_administrations_unit_prescription_scheduled_idx
    ON medication_administrations (unit_id, prescription_id, scheduled_at DESC);

COMMIT;
