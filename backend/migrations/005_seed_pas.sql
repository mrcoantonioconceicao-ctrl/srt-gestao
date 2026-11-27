BEGIN;

UPDATE residents
SET admitted_at = CASE id
        WHEN '11111111-1111-4111-8111-111111111101' THEN CURRENT_DATE - 50
        WHEN '11111111-1111-4111-8111-111111111102' THEN CURRENT_DATE - 90
        WHEN '11111111-1111-4111-8111-111111111103' THEN CURRENT_DATE - 35
    END,
    current_phase = CASE id
        WHEN '11111111-1111-4111-8111-111111111101' THEN 'acolhimento'
        WHEN '11111111-1111-4111-8111-111111111102' THEN 'autonomia'
        WHEN '11111111-1111-4111-8111-111111111103' THEN 'adaptacao'
    END
WHERE unit_id = '11111111-1111-4111-8111-111111111111'
  AND admitted_at IS NULL
  AND id IN (
      '11111111-1111-4111-8111-111111111101',
      '11111111-1111-4111-8111-111111111102',
      '11111111-1111-4111-8111-111111111103'
  );

INSERT INTO pas_plans (
    id, unit_id, resident_id, plan_type, status, due_date, completed_at,
    summary, responsible_name
)
VALUES
    (
        '55555555-5555-4555-8555-555555555501',
        '11111111-1111-4111-8111-111111111111',
        '11111111-1111-4111-8111-111111111101',
        'initial', 'incomplete', CURRENT_DATE, NULL,
        'Plano fictício de demonstração em elaboração.',
        'Equipe técnica Demo'
    ),
    (
        '55555555-5555-4555-8555-555555555502',
        '11111111-1111-4111-8111-111111111111',
        '11111111-1111-4111-8111-111111111102',
        'periodic', 'pending', CURRENT_DATE - 7, NULL,
        'Revisão periódica fictícia pendente de validação.',
        'Equipe técnica Demo'
    ),
    (
        '55555555-5555-4555-8555-555555555503',
        '11111111-1111-4111-8111-111111111111',
        '11111111-1111-4111-8111-111111111102',
        'initial', 'completed', CURRENT_DATE - 20, now() - INTERVAL '20 days',
        'Plano inicial fictício concluído para demonstração.',
        'Equipe técnica Demo'
    ),
    (
        '55555555-5555-4555-8555-555555555504',
        '11111111-1111-4111-8111-111111111111',
        '11111111-1111-4111-8111-111111111103',
        'initial', 'completed', CURRENT_DATE - 30, now() - INTERVAL '30 days',
        'Plano inicial fictício concluído para demonstração.',
        'Equipe técnica Demo'
    )
ON CONFLICT (id) DO NOTHING;

INSERT INTO technical_attendances (
    id, unit_id, resident_id, attended_at, professional_role, notes
)
VALUES
    (
        '66666666-6666-4666-8666-666666666601',
        '11111111-1111-4111-8111-111111111111',
        '11111111-1111-4111-8111-111111111101',
        CURRENT_DATE - INTERVAL '2 days',
        'Profissional técnico Demo',
        'Atendimento fictício para validação do painel.'
    ),
    (
        '66666666-6666-4666-8666-666666666602',
        '11111111-1111-4111-8111-111111111111',
        '11111111-1111-4111-8111-111111111102',
        CURRENT_DATE - INTERVAL '10 days',
        'Profissional técnico Demo',
        'Atendimento fictício para validação do painel.'
    )
ON CONFLICT (id) DO NOTHING;

INSERT INTO audit_logs (id, unit_id, entity_type, entity_id, action, details)
VALUES
    (
        '77777777-7777-4777-8777-777777777701',
        '11111111-1111-4111-8111-111111111111',
        'pas_plan', '55555555-5555-4555-8555-555555555501', 'created',
        jsonb_build_object('seed', '005_seed_pas', 'status', 'incomplete')
    ),
    (
        '77777777-7777-4777-8777-777777777702',
        '11111111-1111-4111-8111-111111111111',
        'pas_plan', '55555555-5555-4555-8555-555555555502', 'created',
        jsonb_build_object('seed', '005_seed_pas', 'status', 'pending')
    ),
    (
        '77777777-7777-4777-8777-777777777703',
        '11111111-1111-4111-8111-111111111111',
        'pas_plan', '55555555-5555-4555-8555-555555555503', 'created',
        jsonb_build_object('seed', '005_seed_pas', 'status', 'completed')
    ),
    (
        '77777777-7777-4777-8777-777777777704',
        '11111111-1111-4111-8111-111111111111',
        'pas_plan', '55555555-5555-4555-8555-555555555504', 'created',
        jsonb_build_object('seed', '005_seed_pas', 'status', 'completed')
    ),
    (
        '77777777-7777-4777-8777-777777777705',
        '11111111-1111-4111-8111-111111111111',
        'technical_attendance', '66666666-6666-4666-8666-666666666601', 'created',
        jsonb_build_object('seed', '005_seed_pas')
    ),
    (
        '77777777-7777-4777-8777-777777777706',
        '11111111-1111-4111-8111-111111111111',
        'technical_attendance', '66666666-6666-4666-8666-666666666602', 'created',
        jsonb_build_object('seed', '005_seed_pas')
    )
ON CONFLICT (id) DO NOTHING;

COMMIT;
