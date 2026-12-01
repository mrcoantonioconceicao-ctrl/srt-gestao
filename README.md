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
9. **Leitura de rótulos:** leitura assistida por Gemini, câmera/upload comprimido,
    código de barras/QR e revisão humana obrigatória antes do cadastro.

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

Execute no PostgreSQL em `127.0.0.1:5433`. Em desenvolvimento local, aplique as
migrations `001` a `011` em ordem; os arquivos de seed incluem dados sintéticos:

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
- `GEMINI_API_KEY`: opcional para iniciar o servidor; obrigatória para usar
  `POST /api/medications/scan-label`. Mantenha-a somente em configuração local
  ignorada pelo Git ou em um secret manager. O scanner usa o endpoint global do
  Vertex AI Express Mode e o header `x-goog-api-key`. Não a imprima nem a compartilhe.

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
- `POST /api/medications/scan-label` — leitura autenticada de rótulo; aceita
  JPEG/PNG/WebP até 2 MiB e retorna campos estruturados sem salvar a imagem ou
  criar prescrição. A gravação exige revisão humana no fluxo de cadastro.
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

## Deploy containerizado

O Compose é um scaffold de deploy, não uma certificação para uso público ou
com dados reais de saúde. Requer Docker Engine e Docker Compose v2. O arquivo
`.env` usado pelo Compose fica na raiz do repositório, é ignorado pelo Git e
deve ser preenchido por um operador ou secret manager; não o versione. Configure:

- `POSTGRES_DB`, `POSTGRES_USER`, `POSTGRES_PASSWORD` para a inicialização do
  container PostgreSQL. Use o usuário inicial para migrations/backup.
- `DATABASE_URL` para o usuário de aplicação com privilégios mínimos, usando
  `db:5432` como host/porta e senha percent-encoded na URL.
- `JWT_SECRET` com pelo menos 32 bytes aleatórios e `FRONTEND_ORIGIN` com a
  origem pública exata.
- `GEMINI_API_KEY` opcional; deixe-a ausente se o OCR não for usado.
- `HTTP_PORT` opcional (padrão `8080`) e `HTTP_BIND_ADDRESS` opcional
  (padrão `127.0.0.1`). Deixe `VITE_API_URL` vazio para o frontend usar o proxy
  same-origin do Nginx (`/api` → backend).

Antes de iniciar, prepare o banco e aplique, uma única vez e em ordem, as
migrations de schema `001`, `002`, `004`, `006`, `008`, `009`, `010` e `011`.
Não aplique `003_seed_dev.sql`, `005_seed_pas.sql` nem `007_seed_auth.sql` em
produção: contêm dados/contas de demonstração. A migration `006` também cria
uma unidade de exemplo; revise/remova esse registro e provisione a unidade e
o primeiro coordenador por um procedimento administrativo controlado antes de
habilitar o acesso. O backend não aplica migrations automaticamente nem mantém
um ledger de migrations.

Com `.env` configurado e o banco provisionado:

```sh
docker compose -f docker-compose.prod.yml config --quiet
docker compose -f docker-compose.prod.yml up --build -d
```

O frontend Nginx publica a porta `HTTP_PORT`, serve a SPA e encaminha `/api/`
para o backend; o PostgreSQL não publica porta no host. Termine TLS em um
reverse proxy confiável antes de expor o serviço à internet. Para gerar um
backup custom-format com `pg_dump`, execute `./scripts/backup-db.sh`; o arquivo
é criado em `backups/` com permissões restritas. Armazene backups cifrados fora
do host e defina retenção/monitoramento operacional.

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
cargo clippy --manifest-path backend/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path backend/Cargo.toml
(cd frontend && npx tsc --noEmit)
npm --prefix frontend run build
```

## Segurança e uso de dados

Auto-login, senhas e registros de demonstração são exclusivamente para
desenvolvimento local. Não exponha a API publicamente, não use dados reais de
saúde e não reutilize credenciais de exemplo. Uma implantação requer revisão de
segurança, privacidade, gestão de segredos, backup, monitoramento e controles
operacionais apropriados.
