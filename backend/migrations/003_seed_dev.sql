BEGIN;

INSERT INTO residents (id, unit_id, full_name, active)
VALUES
    ('11111111-1111-4111-8111-111111111101', '11111111-1111-4111-8111-111111111111', 'Ana Demo', TRUE),
    ('11111111-1111-4111-8111-111111111102', '11111111-1111-4111-8111-111111111111', 'Bruno Demo', TRUE),
    ('11111111-1111-4111-8111-111111111103', '11111111-1111-4111-8111-111111111111', 'Caio Demo', TRUE)
ON CONFLICT (id) DO NOTHING;

INSERT INTO shifts (id, unit_id, shift_date, shift_type)
VALUES
    ('22222222-2222-4222-8222-222222222201', '11111111-1111-4111-8111-111111111111', CURRENT_DATE, 'morning'),
    ('22222222-2222-4222-8222-222222222202', '11111111-1111-4111-8111-111111111111', CURRENT_DATE, 'night')
ON CONFLICT (id) DO NOTHING;

INSERT INTO shift_handovers (id, unit_id, shift_id, content, created_at)
VALUES (
    '33333333-3333-4333-8333-333333333301',
    '11111111-1111-4111-8111-111111111111',
    '22222222-2222-4222-8222-222222222201',
    'Registro fictício de demonstração: rotina da manhã concluída, sem intercorrências.',
    now() - INTERVAL '2 hours'
)
ON CONFLICT (id) DO NOTHING;

INSERT INTO evolutions (id, unit_id, shift_id, resident_id, content, occurred_at)
VALUES (
    '33333333-3333-4333-8333-333333333302',
    '11111111-1111-4111-8111-111111111111',
    '22222222-2222-4222-8222-222222222201',
    '11111111-1111-4111-8111-111111111101',
    'Registro fictício de validação: participou da atividade planejada e manteve rotina habitual.',
    now() - INTERVAL '90 minutes'
)
ON CONFLICT (id) DO NOTHING;

INSERT INTO prescriptions (
    id, unit_id, resident_id, medication_name, dosage, posology, expires_at,
    stock_quantity, low_stock_threshold, alert_expiration, status
)
VALUES
    (
        '44444444-4444-4444-8444-444444444401',
        '11111111-1111-4111-8111-111111111111',
        '11111111-1111-4111-8111-111111111101',
        'Medicamento Demo A', '1 comprimido', 'A cada 8 horas',
        CURRENT_DATE + 60, 30, 5, TRUE, 'active'
    ),
    (
        '44444444-4444-4444-8444-444444444402',
        '11111111-1111-4111-8111-111111111111',
        '11111111-1111-4111-8111-111111111102',
        'Medicamento Demo B', '1 cápsula', 'Uma vez ao dia',
        CURRENT_DATE + 5, 12, 3, TRUE, 'active'
    ),
    (
        '44444444-4444-4444-8444-444444444403',
        '11111111-1111-4111-8111-111111111111',
        '11111111-1111-4111-8111-111111111103',
        'Medicamento Demo C', '5 ml', 'Duas vezes ao dia',
        CURRENT_DATE + 90, 2, 5, TRUE, 'active'
    )
ON CONFLICT (id) DO NOTHING;

COMMIT;
