<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ChevronLeft, ChevronRight, RefreshCw, Search } from "@lucide/vue";

import LevelBadge from "../components/LevelBadge.vue";
import Button from "../components/ui/Button.vue";
import Card from "../components/ui/Card.vue";
import Input from "../components/ui/Input.vue";
import Select, { type SelectOption } from "../components/ui/Select.vue";
import { describeError, fetchIssues } from "../lib/api";
import { filters } from "../lib/filters";
import { formatNumber, formatRelative } from "../lib/format";
import type { IssuesPage } from "../lib/model";
import { navigate } from "../lib/router";

const PAGE_SIZE = 50;

const data = ref<IssuesPage | null>(null);
const loading = ref(true);
const error = ref("");
const offset = ref(0);

const rangeOptions: SelectOption[] = [
  { value: "1h", label: "Última hora" },
  { value: "6h", label: "Últimas 6 horas" },
  { value: "24h", label: "Últimas 24 horas" },
  { value: "7d", label: "Últimos 7 días" },
  { value: "30d", label: "Últimos 30 días" },
];

const levelOptions: SelectOption[] = [
  { value: "", label: "Todos los niveles" },
  { value: "fatal", label: "Fatal" },
  { value: "error", label: "Error" },
  { value: "warning", label: "Warning" },
  { value: "info", label: "Info" },
  { value: "debug", label: "Debug" },
];

const pageLabel = computed(() => {
  const total = data.value?.total ?? 0;
  if (total === 0) return "0 de 0";
  const start = offset.value + 1;
  const end = Math.min(offset.value + PAGE_SIZE, total);
  return `${formatNumber(start)}–${formatNumber(end)} de ${formatNumber(total)}`;
});

const canPrevious = computed(() => offset.value > 0);
const canNext = computed(() => offset.value + PAGE_SIZE < (data.value?.total ?? 0));

let debounce: ReturnType<typeof setTimeout> | undefined;

async function load(): Promise<void> {
  loading.value = true;
  error.value = "";
  try {
    data.value = await fetchIssues(filters, PAGE_SIZE, offset.value);
  } catch (cause) {
    error.value = describeError(cause);
  } finally {
    loading.value = false;
  }
}

function schedule(): void {
  if (debounce !== undefined) clearTimeout(debounce);
  debounce = setTimeout(() => {
    offset.value = 0;
    void load();
  }, 250);
}

function previous(): void {
  offset.value = Math.max(0, offset.value - PAGE_SIZE);
  void load();
}

function next(): void {
  offset.value += PAGE_SIZE;
  void load();
}

function applyRelease(): void {
  offset.value = 0;
  void load();
}

onMounted(() => {
  void load();
});

onBeforeUnmount(() => {
  if (debounce !== undefined) clearTimeout(debounce);
});

watch(
  () => [filters.range, filters.level, filters.environment, filters.q],
  schedule,
);
</script>

<template>
  <div class="space-y-5">
    <div class="catch-panel flex flex-wrap items-end gap-3 p-3">
      <label class="flex flex-col gap-1">
        <span class="catch-label">Rango</span>
        <Select v-model="filters.range" :options="rangeOptions" />
      </label>
      <label class="flex flex-col gap-1">
        <span class="catch-label">Nivel</span>
        <Select v-model="filters.level" :options="levelOptions" />
      </label>
      <label class="flex flex-col gap-1">
        <span class="catch-label">Entorno</span>
        <Input v-model="filters.environment" placeholder="todos" class="w-32" @change="applyRelease" />
      </label>
      <label class="flex flex-col gap-1">
        <span class="catch-label">Release</span>
        <Input v-model="filters.release" placeholder="todas" class="w-32" @change="applyRelease" />
      </label>
      <label class="flex min-w-56 flex-1 flex-col gap-1">
        <span class="catch-label">Buscar</span>
        <div class="relative">
          <Search class="pointer-events-none absolute top-2.5 left-2.5 size-3.5 text-faint" />
          <Input v-model="filters.q" placeholder="mensaje, tag o huella" class="pl-8" />
        </div>
      </label>
      <Button variant="secondary" size="sm" @click="load">
        <RefreshCw :class="['size-3.5', loading && 'rdd-spin']" />
        Refrescar
      </Button>
    </div>

    <div
      v-if="error.length > 0"
      class="rounded-md border border-danger/40 bg-danger-soft px-3 py-2 text-[12px] text-danger"
    >
      {{ error }}
    </div>

    <Card :padded="false">
      <div class="grid grid-cols-[110px_minmax(0,1fr)_72px_72px_110px] gap-3 border-b border-line px-4 py-2 text-[10.5px] font-semibold tracking-[0.06em] text-faint uppercase">
        <span>Nivel</span>
        <span>Mensaje</span>
        <span class="text-right">Eventos</span>
        <span class="text-right">Usuarios</span>
        <span class="text-right">Último</span>
      </div>
      <ul v-if="(data?.issues.length ?? 0) > 0" class="divide-y divide-line-muted">
        <li v-for="issue in data?.issues ?? []" :key="issue.fingerprint">
          <button
            class="grid w-full grid-cols-[110px_minmax(0,1fr)_72px_72px_110px] items-center gap-3 px-4 py-2.5 text-left transition-colors hover:bg-inset"
            @click="navigate({ name: 'issue', fingerprint: issue.fingerprint })"
          >
            <LevelBadge :level="issue.level" />
            <span class="truncate text-[12.5px] text-fg">{{ issue.message }}</span>
            <span class="catch-mono text-right text-[11.5px] text-muted">{{ formatNumber(issue.count) }}</span>
            <span class="catch-mono text-right text-[11.5px] text-muted">{{ formatNumber(issue.users) }}</span>
            <span class="text-right text-[11px] text-faint">{{ formatRelative(issue.last_seen) }}</span>
          </button>
        </li>
      </ul>
      <p v-else class="px-4 py-10 text-center text-[12px] text-faint">
        {{ loading ? "Cargando incidencias…" : "No hay incidencias con estos filtros." }}
      </p>
      <div class="flex items-center justify-between border-t border-line px-4 py-2">
        <span class="catch-mono text-[11px] text-faint">{{ pageLabel }}</span>
        <div class="flex items-center gap-2">
          <Button variant="ghost" size="icon" :disabled="!canPrevious" @click="previous">
            <ChevronLeft class="size-4" />
          </Button>
          <Button variant="ghost" size="icon" :disabled="!canNext" @click="next">
            <ChevronRight class="size-4" />
          </Button>
        </div>
      </div>
    </Card>
  </div>
</template>
