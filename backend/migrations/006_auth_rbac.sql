BEGIN;

CREATE TABLE units (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    active BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id UUID NOT NULL REFERENCES units (id),
    name TEXT NOT NULL CHECK (length(trim(name)) > 0),
    email TEXT NOT NULL UNIQUE CHECK (email = lower(trim(email))),
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('coordinator', 'technical_staff', 'caregiver')),
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX users_unit_active_role_idx
    ON users (unit_id, active, role);

CREATE FUNCTION audit_user_changes() RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    user_unit UUID;
    user_id UUID;
    user_action TEXT;
    before_data JSONB;
    after_data JSONB;
BEGIN
    IF TG_OP = 'INSERT' THEN
        user_unit := NEW.unit_id;
        user_id := NEW.id;
        user_action := 'created';
        before_data := NULL;
        after_data := to_jsonb(NEW) - 'password_hash';
    ELSE
        IF ROW(OLD.unit_id, OLD.name, OLD.email, OLD.password_hash, OLD.role, OLD.active)
            IS NOT DISTINCT FROM
           ROW(NEW.unit_id, NEW.name, NEW.email, NEW.password_hash, NEW.role, NEW.active) THEN
            RETURN NEW;
        END IF;
        user_unit := NEW.unit_id;
        user_id := NEW.id;
        user_action := 'updated';
        before_data := to_jsonb(OLD) - 'password_hash';
        after_data := to_jsonb(NEW) - 'password_hash';
    END IF;

    INSERT INTO audit_logs (unit_id, entity_type, entity_id, action, details)
    VALUES (
        user_unit,
        'user',
        user_id,
        user_action,
        jsonb_build_object('before', before_data, 'after', after_data)
    );
    RETURN NEW;
END;
$$;

CREATE TRIGGER users_audit_changes
    AFTER INSERT OR UPDATE ON users
    FOR EACH ROW EXECUTE FUNCTION audit_user_changes();

INSERT INTO units (id, name, active)
VALUES (
    '11111111-1111-4111-8111-111111111111',
    'SRT Unidade Modelo',
    TRUE
)
ON CONFLICT (id) DO UPDATE
SET name = EXCLUDED.name, active = EXCLUDED.active;

COMMIT;
