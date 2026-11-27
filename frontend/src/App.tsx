import { useState } from "react";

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
  const [unitId, setUnitId] = useState(import.meta.env.VITE_UNIT_ID ?? "");
  const [date, setDate] = useState(todayLocal);
  const [activeModule, setActiveModule] = useState<
    "shifts" | "medications" | "compliance"
  >("shifts");

  return (
    <>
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
          onUnitIdChange={setUnitId}
          onDateChange={setDate}
        />
      ) : activeModule === "medications" ? (
        <MedicationsPage unitId={unitId} onUnitIdChange={setUnitId} />
      ) : (
        <CompliancePage unitId={unitId} onUnitIdChange={setUnitId} />
      )}
    </>
  );
}
