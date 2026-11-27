# SRT Gestão — Operação SRT

MVP local para passagem de turno/evoluções e controle de medicações/receitas.
A API não inclui autenticação e não deve ser exposta em rede nem usada com dados
reais de saúde antes de implementar autenticação, autorização por unidade e
controles de privacidade.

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
psql "postgres://srt_migrator:SENHA@localhost:5432/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/001_init.sql
psql "postgres://srt_migrator:SENHA@localhost:5432/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/002_medications.sql
psql "postgres://srt_migrator:SENHA@localhost:5432/srt_gestao" \
  -v ON_ERROR_STOP=1 -f backend/migrations/003_seed_dev.sql
```

O seed idempotente usa a unidade de demonstração `11111111-1111-4111-8111-111111111111`
e cria moradores, turnos, passagem/evolução e três receitas sintéticas.

Conceda à aplicação somente leitura e inserção. Não conceda `UPDATE`, `DELETE`
ou `TRUNCATE` em `audit_logs`:

```sql
GRANT CONNECT ON DATABASE srt_gestao TO srt_app;
GRANT USAGE ON SCHEMA public TO srt_app;
GRANT SELECT ON residents, shifts TO srt_app;
GRANT SELECT, INSERT ON shift_handovers, evolutions, audit_logs TO srt_app;
GRANT SELECT, INSERT, UPDATE ON prescriptions TO srt_app;
GRANT SELECT, INSERT ON medication_administrations TO srt_app;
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
# Configure DATABASE_URL com o usuário srt_app e senha local.
cd backend
cargo run
```

Terminal 2 — frontend:

```sh
cp frontend/.env.example frontend/.env
# Configure VITE_UNIT_ID com o UUID da unidade de teste.
cd frontend
npm install
npm run dev
```

Abra <http://localhost:5173>. O backend usa `127.0.0.1:8080` por padrão.
Defina `FRONTEND_ORIGIN` se o frontend usar outra origem local.
Neste workspace, o PostgreSQL local escuta na porta `5433`; ajuste `DATABASE_URL`
para essa porta se estiver usando esse cluster (a porta PostgreSQL usual é `5432`).

## API inicial

- `GET /health` — status e latência da consulta ao PostgreSQL em ms.
- `GET /api/residents?unit_id=UUID`
- `GET /api/shifts?unit_id=UUID&date=AAAA-MM-DD`
- `GET|POST /api/shifts/{shift_id}/handovers?unit_id=UUID`
- `GET|POST /api/shifts/{shift_id}/evolutions?unit_id=UUID`
- `GET /api/medications?unit_id=UUID` — lista e indicadores em uma resposta.
- `POST /api/medications/prescriptions` — cria receita.
- `PUT /api/medications/prescriptions/{prescription_id}` — atualiza receita.
- `POST /api/medications/prescriptions/{prescription_id}/administrations` —
  registra dose administrada, recusada ou pendente.

Os `POST` recebem `unit_id`, `content` e, para evolução, `resident_id`.
`author_id` é opcional neste MVP. A interface exibe o tempo medido pelo cliente
e os bytes do corpo enviado/recebido para a última chamada. Administração
desconta uma unidade de estoque na mesma transação; recusa e pendência não
descontam estoque. Alterações de receita e registros de dose são auditados.

Após configurar o banco, verifique a saúde com:

```sh
curl -i http://127.0.0.1:8080/health
```

Para registrar uma dose administrada, use o ID da prescrição e da unidade:

```sh
curl -i -X POST \
  http://127.0.0.1:8080/api/medications/prescriptions/UUID-DA-RECEITA/administrations \
  -H 'Content-Type: application/json' \
  -d '{"unit_id":"UUID-DA-UNIDADE","scheduled_at":"2026-11-26T18:00:00Z","administered_at":"2026-11-26T18:00:00Z","status":"administered"}'
```

Use `"status":"refused"` e omita `administered_at` para verificar que a recusa
gera auditoria sem reduzir o estoque. O resumo da unidade pode ser consultado
em `GET /api/medications?unit_id=UUID-DA-UNIDADE`.

## Verificações

```sh
cd backend && cargo fmt --all -- --check && cargo test && cargo check
cd frontend && npm run build
```
