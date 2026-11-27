<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { Check, Copy, GitBranch, GitPullRequest, Sparkles, Trash, X } from "@lucide/vue";

import Button from "../components/ui/Button.vue";
import Input from "../components/ui/Input.vue";
import Select from "../components/ui/Select.vue";
import { formatDateTime, formatNumber } from "../lib/format";
import { isRecord, number, text, type EventModel, type IssueSummary } from "../lib/model";

const props = defineProps<{ issue: IssueSummary; event: EventModel | null }>();
const emit = defineEmits<{ close: [] }>();

type PrStatus = "draft" | "review";

interface PrRecord {
  id: string;
  fingerprint: string;
  repo: string;
  url: string;
  status: PrStatus;
  at: number;
}

const STORAGE_KEY = "rdd-catch-fixai-prs";
const REPO_KEY = "rdd-catch-fixai-repo";
const BASE_KEY = "rdd-catch-fixai-base";

const providerOptions = [
  { value: "github", label: "GitHub" },
  { value: "gitlab", label: "GitLab" },
];

const statusOptions = [
  { value: "draft", label: "Borrador" },
  { value: "review", label: "Pendiente de revisión" },
];

const provider = ref("github");
const repo = ref(localStorage.getItem(REPO_KEY) ?? "");
const baseBranch = ref(localStorage.getItem(BASE_KEY) ?? "main");
const headBranch = ref(`fix/rdd-catch-${props.issue.fingerprint.slice(0, 8)}`);
const prStatus = ref("draft");
const gitOpen = ref(false);
const prompt = ref(buildPrompt(props.issue, props.event));
const copyState = ref<"idle" | "prompt" | "command" | "error">("idle");
const gitError = ref("");
const generatedUrl = ref("");
const allPrs = ref<PrRecord[]>(loadPrs());

const visiblePrs = computed(() =>
  allPrs.value
    .filter((entry) => entry.fingerprint === props.issue.fingerprint)
    .sort((left, right) => right.at - left.at),
);

function buildPrompt(issue: IssueSummary, event: EventModel | null): string {
  const lines: string[] = [];
  lines.push("# Fix AI — rdd-catch", "");
  lines.push("Actúa como ingeniero de software senior en Rust y en el framework rdd.");
  lines.push("Resuelve la incidencia sin cambiar APIs públicas ni el comportamiento fuera del fallo.", "");
  lines.push("## Contexto de la incidencia");
  lines.push(`- Mensaje: ${issue.message}`);
  lines.push(`- Huella: ${issue.fingerprint}`);
  lines.push(`- Nivel: ${issue.level}`);
  lines.push(`- Entorno: ${event?.environment ?? "—"}`);
  lines.push(`- Release: ${event?.release ?? "—"}`);
  lines.push(`- Ocurrencias: ${formatNumber(issue.count)}`);
  lines.push(`- Usuarios afectados: ${formatNumber(issue.users)}`);
  lines.push(`- Primera aparición: ${formatDateTime(issue.first_seen)}`);
  lines.push(`- Última aparición: ${formatDateTime(issue.last_seen)}`);
  if (event) {
    lines.push(`- Servidor: ${event.server_name ?? "—"}`);
    lines.push(
      `- Usuario: ${
        event.user
          ? `${event.user.id}${event.user.email ? ` <${event.user.email}>` : ""}`
          : "Anónimo"
      }`,
    );
  }
  lines.push("");
  lines.push("## Excepción");
  if (event?.exception) {
    lines.push(`${event.exception.kind}: ${event.exception.value}`, "");
    lines.push("## Stack (las tramas con * son de la aplicación)");
    const frames = event.exception.frames.slice(0, 25);
    if (frames.length === 0) lines.push("Sin tramas.");
    for (const frame of frames) {
      const location = frame.file
        ? `${frame.file}${frame.line ? `:${frame.line}` : ""}`
        : "—";
      lines.push(`- ${frame.in_app ? "*" : " "} ${frame.symbol} — ${location}`);
    }
  } else {
    lines.push("El evento no incluye excepción.", "");
  }
  lines.push("");
  lines.push("## Breadcrumbs");
  const crumbs = event?.breadcrumbs.slice(-15) ?? [];
  if (crumbs.length === 0) lines.push("Sin breadcrumbs.");
  for (const crumb of crumbs) {
    const data = Object.keys(crumb.data).length > 0 ? ` ${JSON.stringify(crumb.data)}` : "";
    lines.push(`- ${crumb.category}: ${crumb.message}${data}`);
  }
  lines.push("");
  lines.push("## Tags");
  const tags = event ? Object.entries(event.tags) : [];
  if (tags.length === 0) lines.push("Sin tags.");
  for (const [key, value] of tags) lines.push(`- ${key}=${value}`);
  lines.push("");
  lines.push("## Petición");
  lines.push(
    event?.request
      ? `${event.request.method} ${event.request.path}${
          event.request.request_id ? ` (request-id ${event.request.request_id})` : ""
        }`
      : "Sin datos de la petición.",
  );
  lines.push("");
  lines.push("## Tarea");
  lines.push("1. Explica la causa raíz con evidencia del stack y los breadcrumbs.");
  lines.push("2. Propón el cambio mínimo; señala archivos y funciones concretas.");
  lines.push("3. Añade o ajusta una prueba que falle antes y pase después.");
  lines.push("4. Verifica con `cargo test`, `cargo clippy -- -D warnings` y `cargo fmt --check`.");
  lines.push("5. Entrega: causa raíz, diff unificado, pruebas y riesgos de regresión.");
  lines.push("");
  lines.push("## Restricciones");
  lines.push("- No inventes rutas, APIs ni dependencias.");
  lines.push("- Respeta la spec de rdd y no alteres el comportamiento fuera del fallo.");
  lines.push("- Si falta información, dilo antes de proponer el diff.");
  return lines.join("\n");
}

function loadPrs(): PrRecord[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw === null) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const out: PrRecord[] = [];
    for (const item of parsed) {
      if (!isRecord(item)) continue;
      const id = text(item.id);
      const fingerprint = text(item.fingerprint);
      const repoValue = text(item.repo);
      const url = text(item.url);
      const at = number(item.at);
      const status: PrStatus = item.status === "review" ? "review" : "draft";
      if (id !== "" && fingerprint !== "" && repoValue !== "" && url !== "") {
        out.push({ id, fingerprint, repo: repoValue, url, status, at });
      }
    }
    return out;
  } catch {
    return [];
  }
}

function persistPrs(): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(allPrs.value));
  } catch {
    // Sin almacenamiento local la solicitud solo vive en esta pestaña.
  }
}

function normalizeRepo(value: string): { host: string; path: string } | null {
  const trimmed = value.trim().replace(/\.git$/, "").replace(/\/+$/, "");
  if (trimmed === "") return null;
  if (trimmed.includes("://")) {
    try {
      const parsed = new URL(trimmed);
      const path = parsed.pathname.replace(/^\/+|\/+$/g, "");
      if (path === "") return null;
      const host = parsed.hostname.toLowerCase();
      if (host === "github.com" || host === "www.github.com") return { host: "github", path };
      if (host === "gitlab.com" || host === "www.gitlab.com") return { host: "gitlab", path };
      return null;
    } catch {
      return null;
    }
  }
  const parts = trimmed.split("/");
  if (parts.length !== 2 || parts[0] === "" || parts[1] === "") return null;
  return { host: provider.value === "gitlab" ? "gitlab" : "github", path: `${parts[0]}/${parts[1]}` };
}

function compareUrl(): string {
  const target = normalizeRepo(repo.value);
  const base = baseBranch.value.trim();
  const head = headBranch.value.trim();
  if (target === null || base === "" || head === "") return "";
  if (target.host === "gitlab") {
    return `https://gitlab.com/${target.path}/-/compare/${encodeURIComponent(base)}...${encodeURIComponent(head)}`;
  }
  return `https://github.com/${target.path}/compare/${encodeURIComponent(base)}...${encodeURIComponent(head)}?expand=1`;
}

function shellQuote(value: string): string {
  return `'${value.replace(/'/g, "'\\''")}'`;
}

function command(): string {
  const target = normalizeRepo(repo.value);
  const base = baseBranch.value.trim();
  const head = headBranch.value.trim();
  if (target === null || base === "" || head === "") return "";
  const draft = prStatus.value === "draft" ? " --draft" : "";
  const title = `fix(rdd-catch): ${props.issue.message}`.replace(/\s+/g, " ").slice(0, 120);
  const body = `Incidencia ${props.issue.fingerprint}: ${props.issue.message}`;
  if (target.host === "gitlab") {
    return `glab mr create${draft} --source-branch ${shellQuote(head)} --target-branch ${shellQuote(base)} --title ${shellQuote(title)} --description ${shellQuote(body)}`;
  }
  return `gh pr create${draft} --base ${shellQuote(base)} --head ${shellQuote(head)} --title ${shellQuote(title)} --body ${shellQuote(body)}`;
}

function openGit(): void {
  gitOpen.value = true;
  gitError.value = "";
}

async function copy(value: string, kind: "prompt" | "command"): Promise<void> {
  if (value.trim() === "") {
    gitError.value = "Completa el repositorio y las ramas antes de continuar.";
    return;
  }
  try {
    await navigator.clipboard.writeText(value);
    copyState.value = kind;
    gitError.value = "";
  } catch {
    copyState.value = "error";
    gitError.value = "El navegador bloqueó el portapapeles; selecciona el texto y cópialo a mano.";
  }
}

function generatePr(): void {
  gitError.value = "";
  const url = compareUrl();
  const target = normalizeRepo(repo.value);
  if (url === "" || target === null) {
    gitError.value = "Indica el repositorio y las ramas en formato owner/repo o URL.";
    return;
  }
  try {
    localStorage.setItem(REPO_KEY, repo.value.trim());
    localStorage.setItem(BASE_KEY, baseBranch.value.trim());
  } catch {
    // Preferencias de Git sin persistencia: no bloquean la generación.
  }
  const status: PrStatus = prStatus.value === "draft" ? "draft" : "review";
  const existing = allPrs.value.find((item) => item.url === url);
  const entry: PrRecord = {
    id: existing?.id ?? crypto.randomUUID(),
    fingerprint: props.issue.fingerprint,
    repo: target.path,
    url,
    status,
    at: Date.now(),
  };
  allPrs.value = [entry, ...allPrs.value.filter((item) => item.url !== url)];
  persistPrs();
  generatedUrl.value = url;
  window.open(url, "_blank", "noopener");
}

function setStatus(entry: PrRecord, status: PrStatus): void {
  allPrs.value = allPrs.value.map((item) =>
    item.id === entry.id ? { ...item, status } : item,
  );
  persistPrs();
}

function discard(entry: PrRecord): void {
  allPrs.value = allPrs.value.filter((item) => item.id !== entry.id);
  persistPrs();
}

function statusLabel(status: PrStatus): string {
  return status === "draft" ? "Borrador" : "Pendiente de revisión";
}

function onKey(event: KeyboardEvent): void {
  if (event.key === "Escape") emit("close");
}

onMounted(() => window.addEventListener("keydown", onKey));
onUnmounted(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div
    class="fixed inset-0 z-50 flex items-start justify-center overflow-y-auto bg-black/60 p-4 md:items-center"
    @click.self="emit('close')"
  >
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="fix-ai-title"
      class="catch-panel w-full max-w-3xl p-5 shadow-[var(--shadow)]"
    >
      <div class="flex items-start justify-between gap-3">
        <div>
          <h2
            id="fix-ai-title"
            class="flex items-center gap-2 font-display text-[15px] font-semibold text-fg"
          >
            <Sparkles class="size-4 text-accent" />
            Fix AI
          </h2>
          <p class="mt-0.5 text-[11.5px] text-faint">
            Prompt estructurado para resolver la incidencia y propuesta de PR en borrador o
            pendiente de revisión.
          </p>
        </div>
        <Button variant="ghost" size="icon" aria-label="Cerrar" @click="emit('close')">
          <X class="size-4" />
        </Button>
      </div>

      <section class="mt-4">
        <div class="flex flex-wrap items-center gap-2">
          <h3 class="catch-label">Prompt para el agente</h3>
          <Button
            variant="secondary"
            size="sm"
            class="ml-auto"
            @click="copy(prompt, 'prompt')"
          >
            <Check v-if="copyState === 'prompt'" class="size-3.5 text-success" />
            <Copy v-else class="size-3.5" />
            {{ copyState === "prompt" ? "Copiado" : "Copiar prompt" }}
          </Button>
        </div>
        <textarea
          v-model="prompt"
          spellcheck="false"
          class="catch-mono mt-2 h-64 w-full resize-y rounded-md border border-line bg-canvas p-3 text-[11px] leading-relaxed text-fg focus:border-accent focus:outline-none"
        />
      </section>

      <section class="mt-4 rounded-md border border-line bg-subtle p-3">
        <div class="flex flex-wrap items-center gap-2">
          <h3 class="catch-label flex items-center gap-1.5">
            <GitBranch class="size-3.5" />
            Git y PR
          </h3>
          <Button v-if="!gitOpen" variant="secondary" size="sm" class="ml-auto" @click="openGit">
            Conectar Git
          </Button>
        </div>

        <template v-if="gitOpen">
          <div class="mt-3 grid gap-3 md:grid-cols-2">
            <label class="flex flex-col gap-1">
              <span class="catch-label">Proveedor</span>
              <Select
                :model-value="provider"
                :options="providerOptions"
                @update:model-value="provider = $event"
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="catch-label">Repositorio</span>
              <Input v-model="repo" placeholder="owner/repo o https://github.com/owner/repo" />
            </label>
            <label class="flex flex-col gap-1">
              <span class="catch-label">Rama base</span>
              <Input v-model="baseBranch" placeholder="main" />
            </label>
            <label class="flex flex-col gap-1">
              <span class="catch-label">Rama de trabajo</span>
              <Input v-model="headBranch" placeholder="fix/rdd-catch-…" />
            </label>
            <label class="flex flex-col gap-1 md:col-span-2">
              <span class="catch-label">Estado del PR</span>
              <Select
                :model-value="prStatus"
                :options="statusOptions"
                @update:model-value="prStatus = $event"
              />
            </label>
          </div>

          <p v-if="gitError.length > 0" class="mt-2 text-[11.5px] text-danger">{{ gitError }}</p>

          <div class="mt-3 flex flex-wrap items-center gap-2">
            <Button variant="primary" size="sm" @click="generatePr">
              <GitPullRequest class="size-3.5" />
              Abrir compare y registrar PR
            </Button>
            <Button variant="secondary" size="sm" @click="copy(command(), 'command')">
              <Copy class="size-3.5" />
              Copiar comando {{ provider === "gitlab" ? "glab" : "gh" }}
            </Button>
            <span v-if="copyState === 'command'" class="text-[11px] text-success">
              comando copiado
            </span>
          </div>

          <p class="mt-2 text-[10.5px] leading-relaxed text-faint">
            El estado elegido se guarda solo en esta pestaña. El PR se crea como borrador si usas
            el comando con <code class="catch-mono">--draft</code> o marcas la casilla al crearlo.
            No se guardan credenciales de Git.
          </p>
          <p v-if="generatedUrl.length > 0" class="mt-1 break-all text-[10.5px] text-muted">
            Compare abierto:
            <a
              :href="generatedUrl"
              target="_blank"
              rel="noopener"
              class="text-accent-strong underline underline-offset-2"
            >
              {{ generatedUrl }}
            </a>
          </p>
        </template>
      </section>

      <section v-if="visiblePrs.length > 0" class="mt-4">
        <h3 class="catch-label">Solicitudes de esta incidencia</h3>
        <ul class="mt-2 divide-y divide-line-muted rounded-md border border-line">
          <li
            v-for="entry in visiblePrs"
            :key="entry.id"
            class="flex flex-wrap items-center gap-2 px-3 py-2"
          >
            <span
              :class="[
                'catch-mono rounded border px-1.5 py-0.5 text-[10px]',
                entry.status === 'review'
                  ? 'border-success/40 bg-success-soft text-success'
                  : 'border-line bg-inset text-muted',
              ]"
            >
              {{ statusLabel(entry.status) }}
            </span>
            <a
              :href="entry.url"
              target="_blank"
              rel="noopener"
              class="catch-mono min-w-0 flex-1 truncate text-[11px] text-accent-strong underline underline-offset-2"
            >
              {{ entry.repo }}
            </a>
            <Button
              v-if="entry.status === 'draft'"
              variant="ghost"
              size="sm"
              @click="setStatus(entry, 'review')"
            >
              Pendiente de revisión
            </Button>
            <Button v-else variant="ghost" size="sm" @click="setStatus(entry, 'draft')">
              Volver a borrador
            </Button>
            <Button
              variant="ghost"
              size="icon"
              aria-label="Descartar"
              title="Descartar"
              @click="discard(entry)"
            >
              <Trash class="size-3.5 text-danger" />
            </Button>
          </li>
        </ul>
      </section>
    </div>
  </div>
</template>
