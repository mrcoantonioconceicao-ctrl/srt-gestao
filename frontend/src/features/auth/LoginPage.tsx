import { useState, type FormEvent } from "react";

import { ApiError, request, type RequestMetrics } from "../../api/client";
import type { AuthSession, AuthUser } from "../../auth/session";

type Props = {
  onLogin: (session: AuthSession) => void;
  notice?: string;
};

type LoginResponse = {
  access_token: string;
  expires_in: number;
  user: AuthUser;
};

function errorMetrics(error: unknown): RequestMetrics | null {
  return error instanceof ApiError ? error.metrics : null;
}

export default function LoginPage({ onLogin, notice }: Props) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [metrics, setMetrics] = useState<RequestMetrics | null>(null);
  const [loading, setLoading] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setLoading(true);
    setError("");
    try {
      const { data, metrics: requestMetrics } = await request<LoginResponse>(
        "/api/auth/login",
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ email, password }),
        },
      );
      setMetrics(requestMetrics);
      onLogin({
        accessToken: data.access_token,
        expiresAt: Date.now() + data.expires_in * 1000,
        user: data.user,
      });
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Não foi possível autenticar");
      setMetrics(errorMetrics(cause));
    } finally {
      setLoading(false);
    }
  }

  function useDevAccount(account: "coord" | "tecnico" | "cuidador") {
    const emails = {
      coord: "coord@srt.local",
      tecnico: "tecnico@srt.local",
      cuidador: "cuidador@srt.local",
    };
    setEmail(emails[account]);
    setPassword(import.meta.env.VITE_DEV_DEMO_PASSWORD ?? "");
  }

  return (
    <main className="login-shell">
      <section className="login-card">
        <header className="login-brand">
          <span className="brand-mark">S</span>
          <span>SRT <strong>GESTÃO</strong></span>
        </header>
        <p className="eyebrow">ACESSO SEGURO</p>
        <h1>Entrar na unidade</h1>
        <p className="subtitle">Use sua conta para acessar os módulos operacionais.</p>
        {notice && <div className="notice error-notice" role="alert">{notice}</div>}
        <form className="login-form" onSubmit={submit}>
          <label className="field">
            <span>E-mail</span>
            <input
              type="email"
              autoComplete="username"
              required
              value={email}
              onChange={(event) => setEmail(event.target.value)}
            />
          </label>
          <label className="field">
            <span>Senha</span>
            <input
              type="password"
              autoComplete="current-password"
              required
              value={password}
              onChange={(event) => setPassword(event.target.value)}
            />
          </label>
          {error && <div className="notice error-notice" role="alert">{error}</div>}
          <button className="button button-primary login-submit" type="submit" disabled={loading}>
            {loading ? "Validando..." : "Entrar"}
          </button>
        </form>
        {import.meta.env.DEV && (
          <div className="dev-login-options">
            <span>Contas de demonstração</span>
            <div>
              <button type="button" onClick={() => useDevAccount("coord")}>Coordenador</button>
              <button type="button" onClick={() => useDevAccount("tecnico")}>Equipe técnica</button>
              <button type="button" onClick={() => useDevAccount("cuidador")}>Cuidador</button>
            </div>
          </div>
        )}
        <footer className="metrics-bar" aria-live="polite">
          <span className="metrics-dot" />
          <strong>Medição desta sessão</strong>
          {metrics ? (
            <span>
              Resposta <b>{metrics.responseMs.toFixed(1)} ms</b>
              <i>·</i> Enviado <b>{metrics.requestPayloadBytes} B</b>
              <i>·</i> Recebido <b>{metrics.responsePayloadBytes} B</b>
            </span>
          ) : (
            <span>As métricas aparecem após a primeira requisição.</span>
          )}
        </footer>
      </section>
    </main>
  );
}
