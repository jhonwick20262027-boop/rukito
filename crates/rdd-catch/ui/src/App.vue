<script setup lang="ts">
import { computed, ref, type Component } from "vue";
import { Activity, Bug, KeyRound, Layers, Settings, ShieldCheck, Webhook, X } from "@lucide/vue";

import Button from "./components/ui/Button.vue";
import Input from "./components/ui/Input.vue";
import { auth, saveToken } from "./lib/auth";
import { navigate, route } from "./lib/router";
import IssueView from "./views/IssueView.vue";
import IssuesView from "./views/IssuesView.vue";
import SettingsView from "./views/SettingsView.vue";
import SummaryView from "./views/SummaryView.vue";
import WebhooksView from "./views/WebhooksView.vue";

interface NavItem {
  name: "summary" | "issues" | "webhooks" | "settings";
  label: string;
  icon: Component;
}

const nav: NavItem[] = [
  { name: "summary", label: "Resumen", icon: Activity },
  { name: "issues", label: "Incidencias", icon: Bug },
  { name: "webhooks", label: "Webhooks", icon: Webhook },
  { name: "settings", label: "Ajustes", icon: Settings },
];

const headings: Record<string, { title: string; subtitle: string }> = {
  summary: {
    title: "Resumen",
    subtitle: "Eventos, incidencias y salud de la captura en el rango elegido.",
  },
  issues: {
    title: "Incidencias",
    subtitle: "Errores agrupados por huella estable, con usuarios afectados y última aparición.",
  },
  webhooks: {
    title: "Webhooks",
    subtitle: "Destinos firmados que reciben cada evento guardado.",
  },
  settings: {
    title: "Ajustes",
    subtitle: "Conexión, retención y variables del SDK.",
  },
};

const showConnect = ref(false);
const draft = ref(auth.token);

const active = computed(() => (route.current.name === "issue" ? "issues" : route.current.name));
const heading = computed(() => headings[active.value] ?? headings.summary);
const fingerprint = computed(() =>
  route.current.name === "issue" ? route.current.fingerprint : "",
);
const needsToken = computed(() => auth.required && auth.token.length === 0);

function openConnect(): void {
  draft.value = auth.token;
  showConnect.value = true;
}

function submitConnect(): void {
  saveToken(draft.value);
  showConnect.value = false;
}

function clearConnection(): void {
  saveToken("");
  draft.value = "";
  showConnect.value = false;
}

function go(name: NavItem["name"]): void {
  switch (name) {
    case "summary":
      navigate({ name: "summary" });
      break;
    case "issues":
      navigate({ name: "issues" });
      break;
    case "webhooks":
      navigate({ name: "webhooks" });
      break;
    case "settings":
      navigate({ name: "settings" });
      break;
  }
}
</script>

<template>
  <div class="flex h-full overflow-hidden bg-canvas">
    <aside class="flex w-60 shrink-0 flex-col border-r border-line bg-subtle">
      <div class="flex items-center gap-2.5 px-4 py-4">
        <span
          class="flex size-8 items-center justify-center rounded-md [background-image:var(--grad-rust)] text-[#1a0d05]"
        >
          <Bug class="size-4" />
        </span>
        <div class="leading-tight">
          <p class="font-display text-[14px] font-semibold text-fg">rdd · catch</p>
          <p class="text-[10.5px] text-faint">captura de errores</p>
        </div>
      </div>

      <nav class="flex flex-1 flex-col gap-0.5 px-2">
        <button
          v-for="item in nav"
          :key="item.name"
          :class="[
            'flex items-center gap-2.5 rounded-md px-2.5 py-2 text-left text-[12.5px] transition-colors',
            active === item.name
              ? 'bg-accent-soft font-semibold text-accent-strong'
              : 'text-muted hover:bg-inset hover:text-fg',
          ]"
          @click="go(item.name)"
        >
          <component :is="item.icon" class="size-4" />
          {{ item.label }}
        </button>
      </nav>

      <div class="space-y-2 border-t border-line px-3 py-3">
        <button
          class="flex w-full items-center gap-2 rounded-md border border-line bg-canvas px-2.5 py-2 text-left text-[11.5px] transition-colors hover:border-line-strong"
          @click="openConnect"
        >
          <ShieldCheck :class="['size-4', auth.token.length > 0 ? 'text-success' : 'text-faint']" />
          <span class="min-w-0 flex-1 truncate">
            {{ auth.token.length > 0 ? "Bearer conectado" : "Conectar Bearer" }}
          </span>
          <KeyRound class="size-3 text-faint" />
        </button>
        <p class="text-[10px] leading-relaxed text-faint">
          Ingesta firmada · HMAC-SHA256<br />
          Store SQL / Redis · Vue 3 + shadcn-vue
        </p>
      </div>
    </aside>

    <main class="min-w-0 flex-1 overflow-auto">
      <header class="sticky top-0 z-10 flex flex-wrap items-center gap-3 border-b border-line bg-canvas/95 px-5 py-3 backdrop-blur">
        <div class="min-w-0">
          <h1 class="font-display text-[15px] font-semibold text-fg">{{ heading.title }}</h1>
          <p class="truncate text-[11px] text-faint">{{ heading.subtitle }}</p>
        </div>
        <div class="ml-auto flex items-center gap-2">
          <span class="catch-mono hidden text-[10px] text-faint sm:inline">/rdd-catch</span>
          <Button variant="secondary" size="sm" @click="navigate({ name: 'summary' })">
            <Layers class="size-3.5" />
            Resumen
          </Button>
        </div>
      </header>

      <div v-if="needsToken" class="border-b border-attention/40 bg-attention-soft px-5 py-2 text-[11.5px] text-attention">
        La API de captura exige un Bearer de administración.
        <button class="font-semibold underline underline-offset-2" @click="openConnect">
          Conectar ahora
        </button>
      </div>

      <div class="p-5">
        <SummaryView v-if="route.current.name === 'summary'" />
        <IssuesView v-else-if="route.current.name === 'issues'" />
        <IssueView v-else-if="route.current.name === 'issue'" :fingerprint="fingerprint" />
        <WebhooksView v-else-if="route.current.name === 'webhooks'" />
        <SettingsView v-else />
      </div>
    </main>

    <div
      v-if="showConnect"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
      @click.self="showConnect = false"
    >
      <div class="catch-panel w-full max-w-md p-5 shadow-[var(--shadow)]">
        <div class="mb-3 flex items-start justify-between gap-3">
          <div>
            <h2 class="font-display text-[15px] font-semibold text-fg">Conectar el dashboard</h2>
            <p class="mt-0.5 text-[11.5px] text-faint">
              Pega el JWT de un usuario con rol de administración. Se guarda solo en esta pestaña.
            </p>
          </div>
          <Button variant="ghost" size="icon" aria-label="Cerrar" @click="showConnect = false">
            <X class="size-4" />
          </Button>
        </div>
        <label class="flex flex-col gap-1">
          <span class="catch-label">Bearer</span>
          <Input v-model="draft" type="password" placeholder="eyJ…" autocomplete="off" />
        </label>
        <div class="mt-4 flex items-center justify-end gap-2">
          <Button variant="ghost" size="sm" @click="clearConnection">
            Borrar
          </Button>
          <Button variant="primary" size="sm" @click="submitConnect">Conectar</Button>
        </div>
      </div>
    </div>
  </div>
</template>
