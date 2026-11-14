import { currentToken, markRequired } from "./auth";
import {
  isRecord,
  parseEvent,
  parseIssueDetail,
  parseIssues,
  parseOverview,
  parseSettings,
  text,
  type EventModel,
  type IssueDetail,
  type IssuesPage,
  type Overview,
  type Settings,
  type SettingsInput,
} from "./model";

declare global {
  interface Window {
    __RDD_CATCH_BASE__?: string;
  }
}

const BASE = window.__RDD_CATCH_BASE__ ?? "/rdd-catch";

export class ApiError extends Error {
  readonly status: number;
  readonly detail: string;

  constructor(status: number, detail: string) {
    super(detail);
    this.name = "ApiError";
    this.status = status;
    this.detail = detail;
  }
}

async function request(path: string, init?: RequestInit): Promise<unknown> {
  const headers = new Headers(init?.headers);
  headers.set("accept", "application/json");
  const bearer = currentToken();
  if (bearer.length > 0) headers.set("authorization", `Bearer ${bearer}`);
  if (init?.body !== undefined) headers.set("content-type", "application/json");

  const response = await fetch(`${BASE}${path}`, { ...init, headers });
  if (!response.ok) {
    let detail = `HTTP ${response.status}`;
    try {
      const body: unknown = await response.json();
      if (isRecord(body) && typeof body.detail === "string") detail = body.detail;
    } catch {
      // el cuerpo de error no era JSON
    }
    if (response.status === 401) markRequired();
    throw new ApiError(response.status, detail);
  }
  if (response.status === 204) return null;
  const body: unknown = await response.json();
  return body;
}

export interface Filters {
  range: string;
  level: string;
  environment: string;
  release: string;
  q: string;
}

function query(values: Record<string, string | number>): string {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(values)) {
    if (typeof value === "number") {
      params.set(key, String(value));
    } else if (value.length > 0) {
      params.set(key, value);
    }
  }
  const raw = params.toString();
  return raw.length > 0 ? `?${raw}` : "";
}

export async function fetchOverview(filters: Filters): Promise<Overview> {
  const body = await request(
    `/api/overview${query({
      range: filters.range,
      environment: filters.environment,
      release: filters.release,
    })}`,
  );
  return parseOverview(body);
}

export async function fetchIssues(
  filters: Filters,
  limit: number,
  offset: number,
): Promise<IssuesPage> {
  const body = await request(
    `/api/issues${query({
      range: filters.range,
      level: filters.level,
      environment: filters.environment,
      release: filters.release,
      q: filters.q,
      limit,
      offset,
    })}`,
  );
  return parseIssues(body);
}

export async function fetchIssue(fingerprint: string): Promise<IssueDetail | null> {
  const body = await request(`/api/issues/${encodeURIComponent(fingerprint)}`);
  return parseIssueDetail(body);
}

export async function fetchEvent(id: string): Promise<EventModel | null> {
  const body = await request(`/api/events/${encodeURIComponent(id)}`);
  return parseEvent(body);
}

export async function fetchSettings(): Promise<Settings> {
  return parseSettings(await request("/api/settings"));
}

export async function saveSettings(input: SettingsInput): Promise<Settings> {
  const body = await request("/api/settings", {
    method: "PUT",
    body: JSON.stringify(input),
  });
  return parseSettings(body);
}

export async function testWebhook(id: string): Promise<boolean> {
  const body = await request("/api/settings/webhooks/test", {
    method: "POST",
    body: JSON.stringify({ id }),
  });
  return isRecord(body) && body.sent === true;
}

export function describeError(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.status === 401) return "falta el Bearer de administración";
    if (error.status === 403) return "el usuario no tiene rol de administración";
    return `${error.detail} (${error.status})`;
  }
  if (error instanceof Error) return error.message;
  return text(error).length > 0 ? text(error) : "error desconocido";
}
