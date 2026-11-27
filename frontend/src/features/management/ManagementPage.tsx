import { useEffect, useState, type FormEvent } from "react";

import { download, request, type RequestMetrics } from "../../api/client";
import type { UserRole } from "../../auth/session";

type Props = {
  role: UserRole;
};

type Resident = {
  id: string;
  name: string;
  admitted_at: string | null;
  current_phase: Phase;
  active: boolean;
};

type Phase = "acolhimento" | "adaptacao" | "autonomia" | "reintegracao";

type TeamUser = {
  id: string;
  name: string;
  email: string;
  role: UserRole;
  active: boolean;
};

const phases: Record<Phase, string> = {
  acolhimento: "Acolhimento",
  adaptacao: "Adaptação",
  autonomia: "Autonomia",
  reintegracao: "Reintegração",
};

function localDate(): string {
  const now = new Date();
  return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(
    now.getDate(),
  ).padStart(2, "0")}`;
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : "Não foi possível concluir a operação";
}

function updateMetrics(value: RequestMetrics): string {
  return `${value.responseMs.toFixed(1)} ms · ${value.responsePayloadBytes} B recebidos`;
}

export default function ManagementPage({ role }: Props) {
  const canManageResidents = role === "coordinator" || role === "technical_staff";
  const isCoordinator = role === "coordinator";
  const [residents, setResidents] = useState<Resident[]>([]);
  const [users, setUsers] = useState<TeamUser[]>([]);
  const [reportDate, setReportDate] = useState(localDate);
  const [passwords, setPasswords] = useState({ current: "", next: "" });
  const [residentForm, setResidentForm] = useState({
    name: "",
    admitted_at: localDate(),
    current_phase: "acolhimento" as Phase,
  });
  const [userForm, setUserForm] = useState({
    name: "",
    email: "",
    password: "",
    role: "caregiver" as UserRole,
  });
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const [metrics, setMetrics] = useState<RequestMetrics | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    const loads: Promise<void>[] = [];
    if (canManageResidents) {
      loads.push(
        request<Resident[]>("/api/residents").then(({ data, metrics: resultMetrics }) => {
          if (!active) return;
          setResidents(data);
          setMetrics(resultMetrics);
        }),
      );
    }
    if (isCoordinator) {
      loads.push(
        request<TeamUser[]>("/api/users").then(({ data, metrics: resultMetrics }) => {
          if (!active) return;
          setUsers(data);
          setMetrics(resultMetrics);
        }),
      );
    }
    Promise.all(loads).catch((cause: unknown) => {
      if (active) setError(errorText(cause));
    });
    return () => {
      active = false;
    };
  }, [canManageResidents, isCoordinator]);

  async function submitPassword(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    setError("");
    setNotice("");
    try {
      const result = await request<null>("/api/auth/change-password", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          current_password: passwords.current,
          new_password: passwords.next,
        }),
      });
      setMetrics(result.metrics);
      setPasswords({ current: "", next: "" });
      setNotice("Senha alterada com sucesso.");
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setSaving(false);
    }
  }

  async function submitResident(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    setError("");
    setNotice("");
    try {
      const result = await request<Resident>("/api/residents", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(residentForm),
      });
      setResidents((items) => [...items, result.data].sort((a, b) => a.name.localeCompare(b.name)));
      setMetrics(result.metrics);
      setResidentForm({ name: "", admitted_at: localDate(), current_phase: "acolhimento" });
      setNotice("Morador cadastrado.");
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setSaving(false);
    }
  }

  async function changeResident(
    resident: Resident,
    change: Partial<Pick<Resident, "current_phase" | "active">>,
  ) {
    setError("");
    setNotice("");
    try {
      const result = await request<Resident>(`/api/residents/${encodeURIComponent(resident.id)}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(change),
      });
      setResidents((items) =>
        items.map((item) => (item.id === resident.id ? result.data : item)),
      );
      setMetrics(result.metrics);
      setNotice("Dados do morador atualizados.");
    } catch (cause) {
      setError(errorText(cause));
    }
  }

  async function submitUser(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSaving(true);
    setError("");
    setNotice("");
    try {
      const result = await request<TeamUser>("/api/users", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(userForm),
      });
      setUsers((items) => [...items, result.data].sort((a, b) => a.name.localeCompare(b.name)));
      setMetrics(result.metrics);
      setUserForm({ name: "", email: "", password: "", role: "caregiver" });
      setNotice("Usuário cadastrado.");
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setSaving(false);
    }
  }

  async function toggleUser(user: TeamUser) {
    setError("");
    setNotice("");
    try {
      const result = await request<TeamUser>(
        `/api/users/${encodeURIComponent(user.id)}/status`,
        {
          method: "PATCH",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ active: !user.active }),
        },
      );
      setUsers((items) => items.map((item) => (item.id === user.id ? result.data : item)));
      setMetrics(result.metrics);
      setNotice("Acesso atualizado.");
    } catch (cause) {
      setError(errorText(cause));
    }
  }

  async function exportReport() {
    setError("");
    setNotice("");
    try {
      const result = await download(
        `/api/reports/operational.csv?date=${encodeURIComponent(reportDate)}`,
      );
      const url = URL.createObjectURL(result.data);
      const link = document.createElement("a");
      link.href = url;
      link.download = `relatorio-operacional-${reportDate}.csv`;
      link.click();
      URL.revokeObjectURL(url);
      setMetrics(result.metrics);
      setNotice(`Relatório exportado: ${updateMetrics(result.metrics)}.`);
    } catch (cause) {
      setError(errorText(cause));
    }
  }

  return (
    <main className="page-shell management-page">
      <header className="topbar">
        <a className="brand" href="/" aria-label="SRT Gestão início">
          <span className="brand-mark">S</span>
          <span>SRT <strong>GESTÃO</strong></span>
        </a>
        <span className="module-badge">Gestão da unidade</span>
      </header>

      <section className="page-heading">
        <p className="eyebrow">ADMINISTRAÇÃO DA UNIDADE</p>
        <h1>Gestão da Unidade</h1>
        <p className="subtitle">Acessos, moradores e resumo operacional exportável.</p>
      </section>

      {error && <div className="notice error-notice" role="alert">{error}</div>}
      {notice && <div className="notice success-notice" role="status">{notice}</div>}

      <section className="management-grid">
        <article className="card">
          <div className="card-heading">
            <div className="icon-tile handover-icon" aria-hidden="true">⌑</div>
            <div><p className="eyebrow">SEGURANÇA</p><h2>Alterar minha senha</h2></div>
          </div>
          <form onSubmit={submitPassword}>
            <label className="field">
              <span>Senha atual</span>
              <input
                type="password"
                autoComplete="current-password"
                required
                value={passwords.current}
                onChange={(event) =>
                  setPasswords((value) => ({ ...value, current: event.target.value }))
                }
              />
            </label>
            <label className="field">
              <span>Nova senha (mínimo 10 caracteres)</span>
              <input
                type="password"
                autoComplete="new-password"
                minLength={10}
                maxLength={1024}
                required
                value={passwords.next}
                onChange={(event) =>
                  setPasswords((value) => ({ ...value, next: event.target.value }))
                }
              />
            </label>
            <button className="button button-primary no-print" type="submit" disabled={saving}>
              {saving ? "Salvando..." : "Alterar senha"}
            </button>
          </form>
        </article>

        <article className="card report-card">
          <div className="card-heading">
            <div className="icon-tile evolution-icon" aria-hidden="true">▤</div>
            <div><p className="eyebrow">RETRATO OPERACIONAL</p><h2>Relatórios</h2></div>
          </div>
          <div className="management-actions">
            <label className="field">
              <span>Data do relatório</span>
              <input
                type="date"
                value={reportDate}
                onChange={(event) => setReportDate(event.target.value)}
              />
            </label>
            <div className="button-row no-print">
              <button className="button button-primary" type="button" onClick={exportReport}>
                Exportar Relatório CSV
              </button>
              <button className="button button-secondary" type="button" onClick={() => window.print()}>
                Imprimir Resumo
              </button>
            </div>
            {metrics && <p className="management-metrics">{updateMetrics(metrics)}</p>}
          </div>
        </article>

        {canManageResidents && (
          <article className="card management-wide">
            <div className="card-heading">
              <div className="icon-tile handover-icon" aria-hidden="true">⌂</div>
              <div><p className="eyebrow">ACOLHIMENTO</p><h2>Moradores</h2></div>
            </div>
            <form className="management-form" onSubmit={submitResident}>
              <label className="field">
                <span>Nome</span>
                <input
                  required
                  maxLength={150}
                  value={residentForm.name}
                  onChange={(event) =>
                    setResidentForm((value) => ({ ...value, name: event.target.value }))
                  }
                />
              </label>
              <label className="field">
                <span>Data de admissão</span>
                <input
                  type="date"
                  required
                  value={residentForm.admitted_at}
                  onChange={(event) =>
                    setResidentForm((value) => ({ ...value, admitted_at: event.target.value }))
                  }
                />
              </label>
              <label className="field">
                <span>Fase atual</span>
                <select
                  value={residentForm.current_phase}
                  onChange={(event) =>
                    setResidentForm((value) => ({
                      ...value,
                      current_phase: event.target.value as Phase,
                    }))
                  }
                >
                  {Object.entries(phases).map(([phase, label]) => (
                    <option key={phase} value={phase}>{label}</option>
                  ))}
                </select>
              </label>
              <button className="button button-primary no-print" type="submit" disabled={saving}>
                Cadastrar morador
              </button>
            </form>
            <div className="management-list">
              {residents.map((resident) => (
                <div className="management-list-row" key={resident.id}>
                  <div>
                    <strong>{resident.name}</strong>
                    <span>{resident.admitted_at ?? "Admissão não informada"}</span>
                  </div>
                  <label className="field compact-field">
                    <span>Fase</span>
                    <select
                      value={resident.current_phase}
                      onChange={(event) =>
                        void changeResident(resident, {
                          current_phase: event.target.value as Phase,
                        })
                      }
                    >
                      {Object.entries(phases).map(([phase, label]) => (
                        <option key={phase} value={phase}>{label}</option>
                      ))}
                    </select>
                  </label>
                  <span className={resident.active ? "status-pill" : "status-pill cancelled"}>
                    {resident.active ? "Ativo" : "Alta"}
                  </span>
                  <button
                    className="button button-secondary no-print"
                    type="button"
                    onClick={() => void changeResident(resident, { active: !resident.active })}
                  >
                    {resident.active ? "Registrar alta" : "Reativar"}
                  </button>
                </div>
              ))}
              {residents.length === 0 && <p className="empty-state">Nenhum morador cadastrado.</p>}
            </div>
          </article>
        )}

        {isCoordinator && (
          <article className="card management-wide">
            <div className="card-heading">
              <div className="icon-tile evolution-icon" aria-hidden="true">♙</div>
              <div><p className="eyebrow">CONTROLE DE ACESSO</p><h2>Equipe</h2></div>
            </div>
            <form className="management-form" onSubmit={submitUser}>
              <label className="field">
                <span>Nome</span>
                <input
                  required
                  maxLength={150}
                  value={userForm.name}
                  onChange={(event) => setUserForm((value) => ({ ...value, name: event.target.value }))}
                />
              </label>
              <label className="field">
                <span>E-mail</span>
                <input
                  type="email"
                  required
                  maxLength={254}
                  value={userForm.email}
                  onChange={(event) => setUserForm((value) => ({ ...value, email: event.target.value }))}
                />
              </label>
              <label className="field">
                <span>Senha inicial</span>
                <input
                  type="password"
                  minLength={10}
                  maxLength={1024}
                  required
                  value={userForm.password}
                  onChange={(event) => setUserForm((value) => ({ ...value, password: event.target.value }))}
                />
              </label>
              <label className="field">
                <span>Perfil</span>
                <select
                  value={userForm.role}
                  onChange={(event) =>
                    setUserForm((value) => ({ ...value, role: event.target.value as UserRole }))
                  }
                >
                  <option value="technical_staff">Equipe técnica</option>
                  <option value="caregiver">Cuidador</option>
                  <option value="coordinator">Coordenador</option>
                </select>
              </label>
              <button className="button button-primary no-print" type="submit" disabled={saving}>
                Cadastrar usuário
              </button>
            </form>
            <div className="management-list">
              {users.map((user) => (
                <div className="management-list-row" key={user.id}>
                  <div>
                    <strong>{user.name}</strong>
                    <span>{user.email} · {user.role}</span>
                  </div>
                  <span className={user.active ? "status-pill" : "status-pill cancelled"}>
                    {user.active ? "Ativo" : "Inativo"}
                  </span>
                  <button
                    className="button button-secondary no-print"
                    type="button"
                    onClick={() => void toggleUser(user)}
                  >
                    {user.active ? "Inativar acesso" : "Ativar acesso"}
                  </button>
                </div>
              ))}
              {users.length === 0 && <p className="empty-state">Nenhum usuário cadastrado.</p>}
            </div>
          </article>
        )}
      </section>
    </main>
  );
}
