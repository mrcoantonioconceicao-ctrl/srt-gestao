# SRT Gestão

MVP local para gestão operacional de Serviço Residencial Terapêutico (SRT),
com módulos de turnos, evoluções, medicação, conformidade e gestão da unidade.
O sistema ainda requer revisão de segurança, privacidade e operação antes de
qualquer exposição pública ou uso com dados reais de saúde.

## Visão geral e arquitetura

- **Backend:** Rust, Axum, Tokio, SQLx e PostgreSQL.
- **Frontend:** React, TypeScript e Vite.
- **Organização:** DDD tático enxuto, com camadas `domain`,
  `application`, `infrastructure` e `presentation`.
- **Multi-tenant:** os dados são escopados por `unit_id`. A unidade é obtida
  do JWT; uma unidade divergente enviada na requisição é rejeitada (`403`).
- **Autenticação e autorização:** JWT HS256; senhas armazenadas com Argon2id;
  RBAC com os perfis `coordinator`, `technical_staff` e `caregiver`.
- **Auditoria:** `audit_logs` é append-only, protegido por trigger contra
  `UPDATE`/`DELETE` e por permissões de banco. A aplicação registra operações
  relevantes sem incluir senhas ou hashes.

Em linhas gerais, o coordenador administra a unidade; a equipe técnica acessa
turnos, evoluções, receitas, PAS e atendimentos técnicos; o cuidador consulta
turnos, medicações e pendências e registra passagens, evoluções e administração
ou recusa de doses. A autorização também é aplicada no backend; ocultar ações
na interface não substitui esses controles.

## Módulos implementados

1. **Turno e Evoluções:** consulta de turnos, passagem de turno e registro de
   evoluções.
2. **Medicações e Receitas:** prescrições, administrações/recusas, indicadores
   e alertas de vencimento e estoque. A baixa de estoque ocorre de forma
   transacional e só para doses administradas.
3. **Pendências e PAS:** painel por unidade para PAS inicial/periódico e
   atendimentos técnicos. PAS periódico atrasado em **5 dias ou mais** é
   crítico; ausência de atendimento técnico por **mais de 30 dias** gera alerta.
4. **Autenticação e isolamento:** login, JWT, RBAC e isolamento estrito por
   `unit_id`.
5. **Gestão da Unidade:** cadastro/atualização de moradores, gestão de usuários
   pelo coordenador, troca da própria senha, auditoria da migration `008` e
   exportação do relatório operacional em CSV.
6. **Visão 360° do Morador:** linha do tempo de evoluções, medicações, PAS e
   atendimentos técnicos, limitada à unidade autenticada.
7. **Fila de Pendências Críticas:** PAS periódico vencido ou com vencimento em
    até 5 dias e ausência de atendimento técnico há 30 dias ou mais.
8. **Assistente Guiado:** rascunhos determinísticos para evolução diária,
    revisão do PAS e relato de incidente. Respostas ausentes são indicadas, e os
    fatos vêm dos registros consultados, sem geração de dados clínicos.

## Execução local

### Requisitos

- Rust e Cargo
- PostgreSQL (neste workspace, porta `5433`)
- Node.js e npm

### 1. Criar banco e aplicar migrations

Crie papéis separados para migrations e execução da aplicação. Use senhas
locais fortes e não as inclua no Git:

```sql
CREATE ROLE srt_migrator LOGIN PASSWORD 'senha-local-do-migrator';
CREATE ROLE srt_app LOGIN PASSWORD 'senha-local-da-aplicacao';
CREATE DATABASE srt_gestao OWNER srt_migrator;
```

Execute no PostgreSQL em `127.0.0.1:5433`. As migrations `001` a `009` devem
ser aplicadas em ordem; os arquivos de seed incluem dados sintéticos locais:

```sh
for migration in backend/migrations/*.sql; do
  psql "postgres://srt_migrator:SENHA@127.0.0.1:5433/srt_gestao" \
    -v ON_ERROR_STOP=1 -f "$migration"
done
```

Se a senha contiver caracteres especiais, codifique-a para uso na URL. Conceda
à aplicação somente as permissões necessárias; não conceda escrita destrutiva
em `audit_logs`:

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
GRANT SELECT, INSERT ON medication_sync_events TO srt_app;
REVOKE UPDATE, DELETE, TRUNCATE ON audit_logs FROM srt_app;
```

### 2. Configurar e iniciar o backend

```sh
cp backend/.env.example backend/.env
```

Configure localmente:

- `DATABASE_URL`: conexão PostgreSQL de `srt_app`, por exemplo
  `postgres://srt_app:SENHA@127.0.0.1:5433/srt_gestao`.
- `JWT_SECRET`: segredo aleatório com pelo menos 32 bytes. Gere-o localmente
  (por exemplo, `openssl rand -hex 32`) e não o compartilhe nem faça commit.
- `FRONTEND_ORIGIN`: origem do Vite; o exemplo permite
  `http://localhost:5173` e `http://127.0.0.1:5173`.
- `BIND_ADDR`: endereço de escuta, por padrão `127.0.0.1:8080`.
- `JWT_TTL_SECONDS`: validade do token, por padrão `3600`.

Inicie o backend:

```sh
cd backend
cargo run
```

### 3. Configurar e iniciar o frontend

Em outro terminal, na raiz do repositório:

```sh
cp frontend/.env.example frontend/.env
npm --prefix frontend install
npm --prefix frontend run dev
```

`VITE_API_URL` aponta para a API e `VITE_DEV_AUTO_LOGIN=false` desativa o
login automático por padrão. Defina `VITE_DEV_AUTO_LOGIN=true` somente para
desenvolvimento local: o app tentará autenticar automaticamente com a conta
de coordenador de demonstração. Com o valor padrão, é exibida a tela de login.

Abra <http://localhost:5173>. Os arquivos `.env` são locais e não devem ser
versionados.

### Contas de demonstração

Após aplicar as migrations e seeds, estão disponíveis as contas sintéticas:

| Perfil | E-mail |
|---|---|
| Coordenador | `coord@srt.local` |
| Equipe técnica | `tecnico@srt.local` |
| Cuidador | `cuidador@srt.local` |

Senha local de demonstração: `SenhaForte123!`. Use essas credenciais apenas
para desenvolvimento; troque-as ou remova-as antes de qualquer implantação.
Unidade sintética: `11111111-1111-4111-8111-111111111111` (`SRT Unidade Modelo`).

## API principal

- `GET /health` — estado e latência da consulta ao PostgreSQL; não exige JWT.
- `POST /api/auth/login` — autentica e emite JWT.
- `GET /api/residents`, `POST /api/residents`,
  `PATCH /api/residents/{id}` — consulta e gestão de moradores conforme perfil.
- `GET /api/shifts?date=AAAA-MM-DD` e rotas de passagens/evoluções em
  `/api/shifts/{shift_id}`.
- `GET /api/medications` e rotas de receitas/administrações em
  `/api/medications/prescriptions`.
- `POST /api/integrations/medications/sync` — sincroniza entrada (`in`) ou
  saída (`out`) por `prescription_id`; `external_event_id` é idempotente por
  unidade e exige perfil de coordenador ou equipe técnica.
- `GET /api/compliance/dashboard` e rotas PAS/atendimentos em
  `/api/compliance`.
- `GET /api/pendencies` — fila crítica da unidade; o filtro `kind` é opcional
  (`pas_due_soon` ou `no_attendance_30d`); retorna `as_of` e `items`.
- `POST /api/assistant/draft` — gera rascunho autenticado a partir do morador,
  modelo e respostas informadas. Consulta medicações ativas, último atendimento
  técnico e pendências PAS/atendimento; retorna `draft_text`, `missing_fields`,
  `grounded_facts` e `audit_id`, registrando conteúdo e fatos em `audit_logs`.
  A revisão do PAS respeita o RBAC existente.
- `GET /api/users`, `POST /api/users`,
  `PATCH /api/users/{id}/status` — gestão de usuários exclusiva do coordenador.
- `POST /api/auth/change-password` — troca da própria senha.
- `GET /api/reports/operational.csv?date=AAAA-MM-DD` — relatório CSV autenticado.

Todas as rotas `/api/*`, exceto o login, exigem
`Authorization: Bearer <token>`. O backend deriva unidade e autoria da sessão.
O estoque é reduzido apenas quando uma dose é registrada como administrada;
recusa ou pendência não reduz a quantidade.

Exemplo de corpo para `POST /api/assistant/draft`:

```json
{
  "resident_id": "<uuid>",
  "template": "daily_evolution",
  "answers": {
    "observations": "Participou da atividade",
    "interventions": "Acompanhamento realizado",
    "response": "Resposta observada"
  }
}
```

## Métricas observadas

A aplicação mede latência e bytes de payload. A tabela abaixo registra
medições locais via `curl` em **27/11/2026**; são amostras de desenvolvimento,
não metas de desempenho. Bytes representam corpo enviado/recebido, sem headers.

| Requisição | HTTP | Latência | Enviado / recebido |
|---|---:|---:|---:|
| `GET /health` | 200 | 1,93 ms | 0 / 50 B |
| `POST /api/auth/login` (coordenador) | 200 | 693,62 ms | 55 / 567 B |
| `GET /api/residents` (coordenador) | 200 | 1,71 ms | 0 / 566 B |
| `GET /api/users` (coordenador) | 200 | 2,15 ms | 0 / 567 B |
| `GET /api/reports/operational.csv` (coordenador) | 200 | 63,54 ms | 0 / 855 B |

O tempo de login inclui a verificação de senha Argon2id. Latência e tamanho das
respostas variam conforme ambiente e dados cadastrados.

## Verificações

Execute na raiz do repositório:

```sh
cargo fmt --manifest-path backend/Cargo.toml --all -- --check
cargo test --manifest-path backend/Cargo.toml
cargo check --manifest-path backend/Cargo.toml
npm --prefix frontend run build
```

## Segurança e uso de dados

Auto-login, senhas e registros de demonstração são exclusivamente para
desenvolvimento local. Não exponha a API publicamente, não use dados reais de
saúde e não reutilize credenciais de exemplo. Uma implantação requer revisão de
segurança, privacidade, gestão de segredos, backup, monitoramento e controles
operacionais apropriados.
