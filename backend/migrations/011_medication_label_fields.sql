BEGIN;

ALTER TABLE prescriptions
    ADD COLUMN IF NOT EXISTS active_ingredient TEXT,
    ADD COLUMN IF NOT EXISTS pharmaceutical_form TEXT,
    ADD COLUMN IF NOT EXISTS batch_number TEXT,
    ADD COLUMN IF NOT EXISTS barcode TEXT,
    ADD COLUMN IF NOT EXISTS is_high_alert BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS nursing_notes TEXT;

CREATE INDEX IF NOT EXISTS prescriptions_unit_barcode_idx
    ON prescriptions (unit_id, barcode)
    WHERE barcode IS NOT NULL;

COMMIT;
