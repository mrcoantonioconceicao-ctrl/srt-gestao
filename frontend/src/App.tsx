import { useEffect, useState } from "react";

import { clearSession, loadSession, roleLabel, saveSession, type AuthSession } from "./auth/session";
import LoginPage from "./features/auth/LoginPage";
import MedicationsPage from "./features/medications/MedicationsPage";
import CompliancePage from "./features/compliance/CompliancePage";
import ShiftHandoverPage from "./features/shifts/ShiftHandoverPage";

function todayLocal(): string {
  const now = new Date();
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const day = String(now.getDate()).padStart(2, "0");
  return `${now.getFullYear()}-${month}-${day}`;
}

export default function App() {
  const [session, setSession] = useState<AuthSession | null>(loadSession);
  const [date, setDate] = useState(todayLocal);
  const [activeModule, setActiveModule] = useState<
    "shifts" | "medications" | "compliance"
  >("shifts");

  useEffect(() => {
    const expireSession = () => {
      clearSession();
      setSession(null);
    };
    window.addEventListener("srt-auth-expired", expireSession);
    return () => window.removeEventListener("srt-auth-expired", expireSession);
  }, []);

  function handleLogin(value: AuthSession) {
    saveSession(value);
    setSession(value);
  }

  function handleLogout() {
    clearSession();
    setSession(null);
  }

  if (!session) return <LoginPage onLogin={handleLogin} />;

  const unitId = session.user.unit_id;

  return (
    <>
      <header className="session-header">
        <div className="session-user">
          <strong>{session.user.name}</strong>
          <span>{roleLabel(session.user.role)}</span>
          <span>{session.user.unit_name}</span>
        </div>
        <button className="button button-refusal" type="button" onClick={handleLogout}>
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
        </div>
      </nav>
      {activeModule === "shifts" ? (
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
