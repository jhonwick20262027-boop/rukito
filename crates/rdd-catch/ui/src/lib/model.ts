export type Level = "fatal" | "error" | "warning" | "info" | "debug";

export const LEVELS: Level[] = ["fatal", "error", "warning", "info", "debug"];

export interface Counted {
  name: string;
  count: number;
}

export interface Point {
  timestamp: number;
  count: number;
}

export interface RangeInfo {
  from: number;
  to: number;
  interval_ms: number;
}

export interface Totals {
  events: number;
  issues: number;
  users: number;
  error_ratio: number;
}

export interface IssueSummary {
  fingerprint: string;
  message: string;
  level: Level;
  count: number;
  users: number;
  first_seen: number;
  last_seen: number;
}

export interface Overview {
  range: RangeInfo;
  totals: Totals;
  series: Point[];
  levels: Record<Level, number>;
  top_issues: IssueSummary[];
  issue_total: number;
  tags: Counted[];
  environments: Counted[];
  releases: Counted[];
  culprits: Counted[];
}

export interface IssuesPage {
  total: number;
  issues: IssueSummary[];
}

export interface StackFrame {
  symbol: string;
  file: string | null;
  line: number | null;
  column: number | null;
  in_app: boolean;
}

export interface Exception {
  kind: string;
  value: string;
  frames: StackFrame[];
}

export interface Breadcrumb {
  timestamp: number;
  category: string;
  message: string;
  level: Level;
  data: Record<string, string>;
}

export interface RequestInfo {
  method: string;
  path: string;
  headers: Record<string, string>;
  request_id: string | null;
}

export interface UserInfo {
  id: string;
  email: string | null;
}

export interface EventModel {
  id: string;
  timestamp: number;
  level: Level;
  message: string;
  exception: Exception | null;
  tags: Record<string, string>;
  extra: Record<string, string>;
  breadcrumbs: Breadcrumb[];
  user: UserInfo | null;
  request: RequestInfo | null;
  environment: string | null;
  release: string | null;
  server_name: string | null;
  handled: boolean;
  fingerprint: string;
}

export interface IssueDetail {
  issue: IssueSummary;
  events: EventModel[];
}

export interface WebhookModel {
  id: string;
  url: string;
  enabled: boolean;
  min_level: Level;
  environments: string[];
  has_secret: boolean;
}

export interface Settings {
  webhooks: WebhookModel[];
  retention_hours: number;
}

export interface WebhookInput {
  id?: string;
  url: string;
  secret?: string;
  enabled: boolean;
  min_level: Level;
  environments: string[];
}

export interface SettingsInput {
  webhooks: WebhookInput[];
  retention_hours: number;
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function record(value: unknown): Record<string, unknown> {
  return isRecord(value) ? value : {};
}

export function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

export function number(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

export function optionalNumber(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

export function flag(value: unknown): boolean {
  return value === true;
}

export function list(value: unknown): unknown[] {
  return Array.isArray(value) ? Array.from<unknown>(value) : [];
}

export function parseLevel(value: unknown): Level {
  switch (value) {
    case "fatal":
    case "error":
    case "warning":
    case "info":
    case "debug":
      return value;
    default:
      return "error";
  }
}

export function stringMap(value: unknown): Record<string, string> {
  const result: Record<string, string> = {};
  if (!isRecord(value)) return result;
  for (const [key, item] of Object.entries(value)) {
    if (typeof item === "string") {
      result[key] = item;
    } else if (item !== null && item !== undefined) {
      result[key] = JSON.stringify(item);
    }
  }
  return result;
}

export function counted(value: unknown): Counted[] {
  return Object.entries(record(value))
    .map(([name, total]) => ({ name, count: number(total) }))
    .sort((left, right) => right.count - left.count);
}

export function parseIssue(value: unknown): IssueSummary | null {
  const item = record(value);
  const fingerprint = text(item.fingerprint);
  if (fingerprint.length === 0) return null;
  return {
    fingerprint,
    message: text(item.message),
    level: parseLevel(item.level),
    count: number(item.count),
    users: number(item.users),
    first_seen: number(item.first_seen),
    last_seen: number(item.last_seen),
  };
}

function parseFrame(value: unknown): StackFrame {
  const item = record(value);
  return {
    symbol: text(item.symbol),
    file: text(item.file).length > 0 ? text(item.file) : null,
    line: optionalNumber(item.line),
    column: optionalNumber(item.column),
    in_app: flag(item.in_app),
  };
}

function parseBreadcrumb(value: unknown): Breadcrumb {
  const item = record(value);
  return {
    timestamp: number(item.timestamp),
    category: text(item.category),
    message: text(item.message),
    level: parseLevel(item.level),
    data: stringMap(item.data),
  };
}

function parseRequest(value: unknown): RequestInfo | null {
  if (!isRecord(value)) return null;
  return {
    method: text(value.method),
    path: text(value.path),
    headers: stringMap(value.headers),
    request_id: text(value.request_id).length > 0 ? text(value.request_id) : null,
  };
}

function parseUser(value: unknown): UserInfo | null {
  if (!isRecord(value)) return null;
  return {
    id: text(value.id),
    email: text(value.email).length > 0 ? text(value.email) : null,
  };
}

function parseException(value: unknown): Exception | null {
  if (!isRecord(value)) return null;
  return {
    kind: text(value.kind),
    value: text(value.value),
    frames: list(value.frames).map(parseFrame),
  };
}

export function parseEvent(value: unknown): EventModel | null {
  const item = record(value);
  const id = text(item.id);
  if (id.length === 0) return null;
  return {
    id,
    timestamp: number(item.timestamp),
    level: parseLevel(item.level),
    message: text(item.message),
    exception: parseException(item.exception),
    tags: stringMap(item.tags),
    extra: stringMap(item.extra),
    breadcrumbs: list(item.breadcrumbs).map(parseBreadcrumb),
    user: parseUser(item.user),
    request: parseRequest(item.request),
    environment: text(item.environment).length > 0 ? text(item.environment) : null,
    release: text(item.release).length > 0 ? text(item.release) : null,
    server_name: text(item.server_name).length > 0 ? text(item.server_name) : null,
    handled: flag(item.handled),
    fingerprint: text(item.fingerprint),
  };
}

export function parseOverview(value: unknown): Overview {
  const item = record(value);
  const range = record(item.range);
  const totals = record(item.totals);
  const levels = record(item.levels);
  return {
    range: {
      from: number(range.from),
      to: number(range.to),
      interval_ms: number(range.interval_ms),
    },
    totals: {
      events: number(totals.events),
      issues: number(totals.issues),
      users: number(totals.users),
      error_ratio: number(totals.error_ratio),
    },
    series: list(item.series).map((point) => {
      const entry = record(point);
      return { timestamp: number(entry.timestamp), count: number(entry.count) };
    }),
    levels: {
      fatal: number(levels.fatal),
      error: number(levels.error),
      warning: number(levels.warning),
      info: number(levels.info),
      debug: number(levels.debug),
    },
    top_issues: list(item.top_issues)
      .map(parseIssue)
      .filter((issue): issue is IssueSummary => issue !== null),
    issue_total: number(item.issue_total),
    tags: counted(item.tags),
    environments: counted(item.environments),
    releases: counted(item.releases),
    culprits: list(item.culprits).map((entry) => {
      const item = record(entry);
      return { name: text(item.culprit), count: number(item.count) };
    }),
  };
}

export function parseIssues(value: unknown): IssuesPage {
  const item = record(value);
  return {
    total: number(item.total),
    issues: list(item.issues)
      .map(parseIssue)
      .filter((issue): issue is IssueSummary => issue !== null),
  };
}

export function parseIssueDetail(value: unknown): IssueDetail | null {
  const item = record(value);
  const issue = parseIssue(item.issue);
  if (issue === null) return null;
  return {
    issue,
    events: list(item.events)
      .map(parseEvent)
      .filter((event): event is EventModel => event !== null),
  };
}

export function parseWebhook(value: unknown): WebhookModel | null {
  const item = record(value);
  const id = text(item.id);
  if (id.length === 0) return null;
  return {
    id,
    url: text(item.url),
    enabled: flag(item.enabled),
    min_level: parseLevel(item.min_level),
    environments: list(item.environments).map(text).filter((value) => value.length > 0),
    has_secret: flag(item.has_secret),
  };
}

export function parseSettings(value: unknown): Settings {
  const item = record(value);
  return {
    webhooks: list(item.webhooks)
      .map(parseWebhook)
      .filter((webhook): webhook is WebhookModel => webhook !== null),
    retention_hours: number(item.retention_hours),
  };
}
