import { useEffect, useState } from "react";

import { clearSession, loadSession, roleLabel, saveSession, type AuthSession } from "./auth/session";
import { request } from "./api/client";
import type { AuthUser } from "./auth/session";
import MedicationsPage from "./features/medications/MedicationsPage";
import CompliancePage from "./features/compliance/CompliancePage";
import LoginPage from "./features/auth/LoginPage";
import ShiftHandoverPage from "./features/shifts/ShiftHandoverPage";
import ManagementPage from "./features/management/ManagementPage";
import ResidentChartPage from "./features/resident-chart/ResidentChartPage";
import CriticalPendenciesPage from "./features/pendencies/CriticalPendenciesPage";
import AssistantPage from "./features/assistant/AssistantPage";

type LoginResponse = {
  access_token: string;
  expires_in: number;
  user: AuthUser;
};

function todayLocal(): string {
  const now = new Date();
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const day = String(now.getDate()).padStart(2, "0");
  return `${now.getFullYear()}-${month}-${day}`;
}

export default function App() {
  const [session, setSession] = useState<AuthSession | null>(loadSession);
  const [sessionNotice, setSessionNotice] = useState("");
  const [loginError, setLoginError] = useState("");
  const [date, setDate] = useState(todayLocal);
  const [activeModule, setActiveModule] = useState<
    | "shifts"
    | "medications"
    | "compliance"
    | "management"
    | "resident-chart"
    | "pendencies"
    | "assistant"
  >("shifts");

  const devAutoLoginEnabled =
    import.meta.env.DEV &&
    import.meta.env.VITE_DEV_AUTO_LOGIN === "true" &&
    Boolean(import.meta.env.VITE_DEV_AUTO_LOGIN_EMAIL) &&
    Boolean(import.meta.env.VITE_DEV_AUTO_LOGIN_PASSWORD);

  useEffect(() => {
    if (session || !devAutoLoginEnabled) return;

    let cancelled = false;

    async function loginAsCoordinator() {
      try {
        const { data } = await request<LoginResponse>("/api/auth/login", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            email: import.meta.env.VITE_DEV_AUTO_LOGIN_EMAIL,
            password: import.meta.env.VITE_DEV_AUTO_LOGIN_PASSWORD,
          }),
        });
        if (cancelled) return;

        const nextSession: AuthSession = {
          accessToken: data.access_token,
          expiresAt: Date.now() + data.expires_in * 1000,
          user: data.user,
        };
        saveSession(nextSession);
        setSession(nextSession);
        setLoginError("");
      } catch (cause) {
        if (!cancelled) {
          setLoginError(
            cause instanceof Error
              ? cause.message
              : "Não foi possível abrir o dashboard",
          );
        }
      }
    }

    void loginAsCoordinator();
    return () => {
      cancelled = true;
    };
  }, [session, devAutoLoginEnabled]);

  useEffect(() => {
    const expireSession = () => {
      clearSession();
      setSession(null);
      setSessionNotice("Sua sessão expirou ou deixou de ser válida. Entre novamente.");
    };
    window.addEventListener("srt-auth-expired", expireSession);
    return () => window.removeEventListener("srt-auth-expired", expireSession);
  }, []);

  function handleLogin(value: AuthSession) {
    saveSession(value);
    setSession(value);
    setSessionNotice("");
  }

  function handleLogout() {
    clearSession();
    setSession(null);
  }

  if (!session) {
    if (!devAutoLoginEnabled) {
      return <LoginPage onLogin={handleLogin} notice={sessionNotice} />;
    }

    return (
      <main className="login-shell">
        <section className="login-card">
          <header className="login-brand">
            <span className="brand-mark">S</span>
            <span>SRT <strong>GESTÃO</strong></span>
          </header>
          <h1>Abrindo o dashboard</h1>
          {(sessionNotice || loginError) && (
            <div className="notice error-notice" role="alert">
              {sessionNotice || loginError}
            </div>
          )}
        </section>
      </main>
    );
  }

  const unitId = session.user.unit_id;

  return (
    <>
      <header className="session-header">
        <div className="session-user">
          <strong>{session.user.name}</strong>
          <span>{roleLabel(session.user.role)}</span>
          <span>{session.user.unit_name}</span>
        </div>
        <button className="button button-secondary" type="button" onClick={handleLogout}>
          Sair
        </button>
      </header>
      <nav className="module-navigation" aria-label="Módulos">
        <div className="module-navigation-inner">
          <button
            className={activeModule === "shifts" ? "module-tab active" : "module-tab"}
            type="button"
            onClick={() => setActiveModule("shifts")}
          >
            Turno e Evoluções
          </button>
          <button
            className={activeModule === "resident-chart" ? "module-tab active" : "module-tab"}
            type="button"
            onClick={() => setActiveModule("resident-chart")}
          >
            Visão 360°
          </button>
          <button
            className={
              activeModule === "medications" ? "module-tab active" : "module-tab"
            }
            type="button"
            onClick={() => setActiveModule("medications")}
          >
            Medicações e Receitas
          </button>
          <button
            className={activeModule === "compliance" ? "module-tab active" : "module-tab"}
            type="button"
            onClick={() => setActiveModule("compliance")}
          >
            Pendências e PAS
          </button>
          <button
            className={activeModule === "pendencies" ? "module-tab active" : "module-tab"}
            type="button"
            onClick={() => setActiveModule("pendencies")}
          >
            Fila Crítica
          </button>
          <button
            className={activeModule === "assistant" ? "module-tab active" : "module-tab"}
            type="button"
            onClick={() => setActiveModule("assistant")}
          >
            Assistente Guiado
          </button>
          <button
            className={activeModule === "management" ? "module-tab active" : "module-tab"}
            type="button"
            onClick={() => setActiveModule("management")}
          >
            Gestão da Unidade
          </button>
        </div>
      </nav>
      {activeModule === "resident-chart" ? (
        <ResidentChartPage />
      ) : activeModule === "assistant" ? (
        <AssistantPage />
      ) : activeModule === "pendencies" ? (
        <CriticalPendenciesPage />
      ) : activeModule === "management" ? (
        <ManagementPage role={session.user.role} />
      ) : activeModule === "shifts" ? (
        <ShiftHandoverPage
          unitId={unitId}
          date={date}
          onDateChange={setDate}
        />
      ) : activeModule === "medications" ? (
        <MedicationsPage unitId={unitId} />
      ) : (
        <CompliancePage unitId={unitId} role={session.user.role} />
      )}
    </>
  );
}
