CREATE OR REPLACE FUNCTION audit_user_changes() RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
DECLARE
    user_unit UUID;
    user_id UUID;
    actor UUID;
    user_action TEXT;
    before_data JSONB;
    after_data JSONB;
BEGIN
    actor := nullif(current_setting('app.actor_id', TRUE), '')::uuid;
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
        user_action := CASE
            WHEN OLD.password_hash IS DISTINCT FROM NEW.password_hash THEN 'password_changed'
            ELSE 'updated'
        END;
        before_data := to_jsonb(OLD) - 'password_hash';
        after_data := to_jsonb(NEW) - 'password_hash';
    END IF;

    INSERT INTO audit_logs (unit_id, actor_id, entity_type, entity_id, action, details)
    VALUES (
        user_unit,
        actor,
        'user',
        user_id,
        user_action,
        jsonb_build_object('before', before_data, 'after', after_data)
    );
    RETURN NEW;
END;
$$;
