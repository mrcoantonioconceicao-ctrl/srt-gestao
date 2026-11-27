# SRT Gestão — Operação SRT

MVP local para passagem de turno/evoluções, controle de medicações/receitas e
pendências/PAS, com autenticação JWT, perfis RBAC e isolamento de unidade.
Ainda é um MVP: não o exponha publicamente nem use dados reais de saúde sem
revisão de segurança, privacidade, operação e infraestrutura.

## Requisitos

- Rust e Cargo
- PostgreSQL
- Node.js e npm

## Banco de dados

Crie papéis separados para migração e execução (substitua as senhas localmente):

```sql
CREATE ROLE srt_migrator LOGIN PASSWORD 'senha-local-do-migrator';
CREATE ROLE srt_app LOGIN PASSWORD 'senha-local-da-aplicacao';
CREATE DATABASE srt_gestao OWNER srt_migrator;
```

Execute a migration como `srt_migrator`:

```sh
psql "postgres://srt_migrator:SENHA@localhost:5433/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/001_init.sql
psql "postgres://srt_migrator:SENHA@localhost:5433/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/002_medications.sql
psql "postgres://srt_migrator:SENHA@localhost:5433/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/003_seed_dev.sql
psql "postgres://srt_migrator:SENHA@localhost:5433/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/004_pas_compliance.sql
psql "postgres://srt_migrator:SENHA@localhost:5433/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/005_seed_pas.sql
psql "postgres://srt_migrator:SENHA@localhost:5433/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/006_auth_rbac.sql
psql "postgres://srt_migrator:SENHA@localhost:5433/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/007_seed_auth.sql
psql "postgres://srt_migrator:SENHA@localhost:5433/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/008_management_audit.sql
```

O seed idempotente usa a unidade de demonstração `11111111-1111-4111-8111-111111111111`
e cria moradores, turnos, passagem/evolução e três receitas sintéticas.

Conceda à aplicação somente leitura e inserção. Não conceda `UPDATE`, `DELETE`
ou `TRUNCATE` em `audit_logs`:

```sql
GRANT CONNECT ON DATABASE srt_gestao TO srt_app;
GRANT USAGE ON SCHEMA public TO srt_app;
GRANT SELECT, INSERT, UPDATE ON residents TO srt_app;
GRANT SELECT ON shifts, units TO srt_app;
GRANT SELECT, INSERT, UPDATE ON users TO srt_app;
GRANT SELECT, INSERT ON shift_handovers, evolutions, audit_logs TO srt_app;
GRANT SELECT, INSERT, UPDATE ON prescriptions TO srt_app;
GRANT SELECT, INSERT ON medication_administrations TO srt_app;
GRANT SELECT, INSERT, UPDATE ON pas_plans TO srt_app;
GRANT SELECT, INSERT ON technical_attendances TO srt_app;
REVOKE UPDATE, DELETE, TRUNCATE ON audit_logs FROM srt_app;
```

A migration também instala trigger que rejeita `UPDATE` e `DELETE` em
`audit_logs`. Os registros de auditoria são inseridos na mesma transação da
passagem/evolução e medicação. Turnos, residentes e receitas podem ser
preparados pelo responsável pela migração:

```sql
INSERT INTO residents (unit_id, full_name)
VALUES ('UUID-DA-UNIDADE', 'Morador de teste')
RETURNING id;

INSERT INTO shifts (unit_id, shift_date, shift_type)
VALUES ('UUID-DA-UNIDADE', CURRENT_DATE, 'morning')
RETURNING id;

INSERT INTO prescriptions (
    unit_id, resident_id, medication_name, dosage, posology, expires_at,
    stock_quantity, low_stock_threshold, alert_expiration
)
VALUES (
    'UUID-DA-UNIDADE', 'UUID-DO-MORADOR', 'Medicamento de teste',
    '1 comprimido', 'A cada 8 horas', CURRENT_DATE + 30, 12, 3, TRUE
)
RETURNING id;
```

Para verificar a proteção do trigger, insira um registro de teste como
`srt_migrator` e tente alterar/excluir o UUID retornado em comandos separados;
ambas as operações devem falhar com SQLSTATE `55000`:

```sql
INSERT INTO audit_logs (unit_id, entity_type, entity_id, action)
VALUES ('UUID-DA-UNIDADE', 'verification', gen_random_uuid(), 'test')
RETURNING id;

UPDATE audit_logs SET action = 'changed' WHERE id = 'UUID-DO-LOG';
DELETE FROM audit_logs WHERE id = 'UUID-DO-LOG';
```

Use UUIDs de teste; não inclua nomes ou dados de saúde reais neste MVP.

## Executar

Terminal 1 — backend:

```sh
cp backend/.env.example backend/.env
# Configure DATABASE_URL e JWT_SECRET localmente; mantenha o segredo fora do Git.
cd backend
cargo run
```

Terminal 2 — frontend:

```sh
cp frontend/.env.example frontend/.env
cd frontend
npm install
npm run dev
```

Abra <http://localhost:5173>. O backend usa `127.0.0.1:8080` por padrão.
Defina `FRONTEND_ORIGIN` se o frontend usar outra origem local. Neste workspace,
o PostgreSQL local escuta na porta `5433`; o JWT requer um segredo aleatório de
pelo menos 32 bytes em `JWT_SECRET`. A expiração é configurável por
`JWT_TTL_SECONDS` (padrão: 3600 segundos).

## API inicial

- `POST /api/auth/login` — recebe `{"email":"...","password":"..."}` e devolve JWT.
- As demais rotas `/api/*` requerem `Authorization: Bearer <token>`.
- O `unit_id` é derivado do token quando omitido; qualquer unidade divergente é
  rejeitada com `403`. Autoria e responsável PAS são derivados do usuário autenticado.
- `coordinator` e `technical_staff` podem administrar moradores, receitas e PAS;
  `caregiver` tem leitura de moradores, registra passagens/evoluções e administra ou
  recusa doses.
- `GET /api/residents`, `POST /api/residents` e `PATCH /api/residents/{id}` —
  leitura para todos os perfis autenticados; escrita apenas para coordenador/equipe técnica.
- `POST /api/auth/change-password` — troca a senha do próprio usuário; exige
  senha atual e senha nova com pelo menos 10 caracteres.
- `GET /api/users`, `POST /api/users` e `PATCH /api/users/{id}/status` —
  exclusivos do coordenador; a criação e mudanças de acesso são auditadas sem senha/hash.
- `GET /api/reports/operational.csv?date=AAAA-MM-DD` — exportação CSV autenticada
  com turnos/evoluções, alertas de medicação e pendências críticas; a exportação é auditada.
- A unidade de demonstração é `11111111-1111-4111-8111-111111111111`.
- Contas somente para desenvolvimento: `coord@srt.local`, `tecnico@srt.local` e
  `cuidador@srt.local`, senha `SenhaForte123!`. Troque/remova essas contas antes
  de qualquer implantação que não seja local.

- `GET /health` — status e latência da consulta ao PostgreSQL em ms.
- `GET /api/residents`
- `GET /api/shifts?date=AAAA-MM-DD`
- `GET|POST /api/shifts/{shift_id}/handovers`
- `GET|POST /api/shifts/{shift_id}/evolutions`
- `GET /api/medications` — lista e indicadores em uma resposta.
- `POST /api/medications/prescriptions` — cria receita.
- `PUT /api/medications/prescriptions/{prescription_id}` — atualiza receita.
- `POST /api/medications/prescriptions/{prescription_id}/administrations` —
  registra dose administrada, recusada ou pendente.
- `GET /api/compliance/dashboard`
- `POST /api/compliance/pas` e `PATCH /api/compliance/pas/{id}/complete`
- `POST /api/compliance/attendances`

O backend deriva unidade e autoria do token autenticado. A interface mede a
latência e os bytes da resposta, inclusive para downloads CSV. Administração
desconta uma unidade de estoque na mesma transação; recusa e pendência não
descontam estoque. Alterações, trocas de senha, exportações e tentativas de login
são auditadas; os logs não contêm senhas nem hashes.

Após configurar o banco, verifique a saúde com:

```sh
curl -i http://127.0.0.1:8080/health
curl -i -X POST http://127.0.0.1:8080/api/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"email":"coord@srt.local","password":"SenhaForte123!"}'
```

Para registrar uma dose administrada, use o ID da prescrição e da unidade:

```sh
curl -i -X POST \
  http://127.0.0.1:8080/api/medications/prescriptions/UUID-DA-RECEITA/administrations \
  -H 'Authorization: Bearer TOKEN' \
  -H 'Content-Type: application/json' \
  -d '{"scheduled_at":"2026-11-26T18:00:00Z","administered_at":"2026-11-26T18:00:00Z","status":"administered"}'
```

Use `"status":"refused"` e omita `administered_at` para verificar que a recusa
gera auditoria sem reduzir o estoque. O token limita o resumo à unidade do usuário.

## Verificações

```sh
cd backend && cargo fmt --all -- --check && cargo test && cargo check
cd frontend && npm run build
```
