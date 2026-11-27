export type UserRole = "coordinator" | "technical_staff" | "caregiver";

export type AuthUser = {
  id: string;
  unit_id: string;
  unit_name: string;
  name: string;
  email: string;
  role: UserRole;
};

export type AuthSession = {
  accessToken: string;
  expiresAt: number;
  user: AuthUser;
};

const storageKey = "srt-gestao.auth-session";

export function loadSession(): AuthSession | null {
  if (typeof window === "undefined") return null;
  const raw = window.sessionStorage.getItem(storageKey);
  if (!raw) return null;
  try {
    const session = JSON.parse(raw) as AuthSession;
    if (!session.accessToken || session.expiresAt <= Date.now()) {
      clearSession();
      return null;
    }
    return session;
  } catch {
    clearSession();
    return null;
  }
}

export function saveSession(session: AuthSession): void {
  window.sessionStorage.setItem(storageKey, JSON.stringify(session));
}

export function clearSession(): void {
  if (typeof window !== "undefined") {
    window.sessionStorage.removeItem(storageKey);
  }
}

export function accessToken(): string | null {
  return loadSession()?.accessToken ?? null;
}

export function roleLabel(role: UserRole): string {
  switch (role) {
    case "coordinator":
      return "Coordenador";
    case "technical_staff":
      return "Equipe técnica";
    case "caregiver":
      return "Cuidador";
  }
}
