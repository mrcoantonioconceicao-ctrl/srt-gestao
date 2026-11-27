BEGIN;

CREATE TABLE residents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    full_name TEXT NOT NULL CHECK (length(trim(full_name)) > 0),
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, unit_id)
);

CREATE INDEX residents_unit_active_name_idx
    ON residents (unit_id, active, full_name);

CREATE TABLE shifts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    shift_date DATE NOT NULL,
    shift_type TEXT NOT NULL CHECK (shift_type IN ('morning', 'afternoon', 'night')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, unit_id),
    CONSTRAINT shifts_unit_date_type_key UNIQUE (unit_id, shift_date, shift_type)
);

CREATE TABLE shift_handovers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    shift_id UUID NOT NULL,
    content TEXT NOT NULL CHECK (length(trim(content)) > 0),
    author_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (shift_id, unit_id) REFERENCES shifts (id, unit_id),
    UNIQUE (id, unit_id)
);

CREATE INDEX shift_handovers_unit_shift_created_idx
    ON shift_handovers (unit_id, shift_id, created_at DESC);

CREATE TABLE evolutions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    shift_id UUID NOT NULL,
    resident_id UUID NOT NULL,
    content TEXT NOT NULL CHECK (length(trim(content)) > 0),
    author_id UUID,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (shift_id, unit_id) REFERENCES shifts (id, unit_id),
    FOREIGN KEY (resident_id, unit_id) REFERENCES residents (id, unit_id),
    UNIQUE (id, unit_id)
);

CREATE INDEX evolutions_unit_shift_occurred_idx
    ON evolutions (unit_id, shift_id, occurred_at DESC);

CREATE INDEX evolutions_unit_resident_occurred_idx
    ON evolutions (unit_id, resident_id, occurred_at DESC);

CREATE TABLE audit_logs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL,
    actor_id UUID,
    entity_type TEXT NOT NULL,
    entity_id UUID NOT NULL,
    action TEXT NOT NULL,
    details JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX audit_logs_unit_created_idx
    ON audit_logs (unit_id, created_at DESC);

CREATE INDEX audit_logs_unit_entity_created_idx
    ON audit_logs (unit_id, entity_type, entity_id, created_at DESC);

CREATE FUNCTION prevent_audit_log_mutation() RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'audit_logs is append-only; % is not allowed', TG_OP
        USING ERRCODE = '55000';
END;
$$;

CREATE TRIGGER audit_logs_append_only
    BEFORE UPDATE OR DELETE ON audit_logs
    FOR EACH ROW EXECUTE FUNCTION prevent_audit_log_mutation();

REVOKE UPDATE, DELETE, TRUNCATE ON audit_logs FROM PUBLIC;

COMMIT;
