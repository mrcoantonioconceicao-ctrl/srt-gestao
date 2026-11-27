BEGIN;

INSERT INTO users (id, unit_id, name, email, password_hash, role, active)
VALUES
    (
        '88888888-8888-4888-8888-888888888801',
        '11111111-1111-4111-8111-111111111111',
        'Coordenador Demo',
        'coord@srt.local',
        '$argon2id$v=19$m=19456,t=2,p=1$9h3HG/i4SVUytoMeu4T+rw$DdYLwnWegxh8OsK5i3OXtqpSKY1aNuUpo2KWgofGyBM',
        'coordinator',
        TRUE
    ),
    (
        '88888888-8888-4888-8888-888888888802',
        '11111111-1111-4111-8111-111111111111',
        'Equipe Técnica Demo',
        'tecnico@srt.local',
        '$argon2id$v=19$m=19456,t=2,p=1$xr62/C5WXqbfgs3lo4GZfw$dzXtpdaH017JPXP65XqWgoxC6jezVUpFKvlyBcsLcIQ',
        'technical_staff',
        TRUE
    ),
    (
        '88888888-8888-4888-8888-888888888803',
        '11111111-1111-4111-8111-111111111111',
        'Cuidador Demo',
        'cuidador@srt.local',
        '$argon2id$v=19$m=19456,t=2,p=1$dMpsusq89yEDUEBUH3sntQ$Cg2599Llbecmq+OTYAZ+UdpMePj1WJtax+Np68kuOPI',
        'caregiver',
        TRUE
    )
ON CONFLICT (email) DO UPDATE
SET unit_id = EXCLUDED.unit_id,
    name = EXCLUDED.name,
    password_hash = EXCLUDED.password_hash,
    role = EXCLUDED.role,
    active = EXCLUDED.active;

COMMIT;
