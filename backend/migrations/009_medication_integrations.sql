BEGIN;

CREATE TABLE medication_sync_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    external_event_id TEXT NOT NULL
        CHECK (length(trim(external_event_id)) BETWEEN 1 AND 200),
    prescription_id UUID NOT NULL,
    operation TEXT NOT NULL CHECK (operation IN ('in', 'out')),
    quantity INTEGER NOT NULL CHECK (quantity > 0),
    stock_before INTEGER NOT NULL CHECK (stock_before >= 0),
    stock_after INTEGER NOT NULL CHECK (stock_after >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (prescription_id, unit_id)
        REFERENCES prescriptions (id, unit_id),
    CHECK (
        (operation = 'in' AND stock_after = stock_before + quantity)
        OR (operation = 'out' AND stock_before = stock_after + quantity)
    ),
    UNIQUE (unit_id, external_event_id)
);

CREATE INDEX medication_sync_events_unit_created_idx
    ON medication_sync_events (unit_id, created_at DESC);

REVOKE UPDATE, DELETE, TRUNCATE ON medication_sync_events FROM PUBLIC;

COMMIT;
