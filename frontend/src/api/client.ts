import { accessToken, clearSession } from "../auth/session";

export type RequestMetrics = {
  responseMs: number;
  requestPayloadBytes: number;
  responsePayloadBytes: number;
};

export type ApiResult<T> = {
  data: T;
  metrics: RequestMetrics;
};

export class ApiError extends Error {
  constructor(
    message: string,
    public readonly metrics: RequestMetrics,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

const apiUrl = (import.meta.env.VITE_API_URL || "http://127.0.0.1:8080").replace(
  /\/$/,
  "",
);

export async function request<T>(
  path: string,
  options: RequestInit = {},
): Promise<ApiResult<T>> {
  const startedAt = performance.now();
  const requestPayloadBytes = options.body
    ? new TextEncoder().encode(options.body.toString()).byteLength
    : 0;
  let response: Response;
  let raw: string;
  const headers = new Headers(options.headers);
  const token = accessToken();
  if (token && path !== "/api/auth/login") {
    headers.set("Authorization", `Bearer ${token}`);
  }

  try {
    response = await fetch(`${apiUrl}${path}`, { ...options, headers });
    raw = await response.text();
  } catch (error) {
    throw new ApiError(
      error instanceof Error ? error.message : "Falha de comunicação com a API",
      {
        responseMs: performance.now() - startedAt,
        requestPayloadBytes,
        responsePayloadBytes: 0,
      },
    );
  }

  const metrics = {
    responseMs: performance.now() - startedAt,
    requestPayloadBytes,
    responsePayloadBytes: new TextEncoder().encode(raw).byteLength,
  };

  if (response.status === 401 && path !== "/api/auth/login") {
    clearSession();
    window.dispatchEvent(new Event("srt-auth-expired"));
  }

  let data: unknown;
  try {
    data = raw ? JSON.parse(raw) : null;
  } catch {
    throw new ApiError("A API retornou uma resposta inválida", metrics);
  }

  if (!response.ok) {
    const message =
      typeof data === "object" &&
      data !== null &&
      "error" in data &&
      typeof data.error === "string"
        ? data.error
        : `Falha HTTP ${response.status}`;
    throw new ApiError(message, metrics);
  }

  return { data: data as T, metrics };
}
