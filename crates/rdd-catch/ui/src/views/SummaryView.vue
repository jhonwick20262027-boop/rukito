<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { Activity, Bug, RefreshCw, TriangleAlert, Users } from "@lucide/vue";

import AreaChart from "../components/charts/AreaChart.vue";
import LevelBars from "../components/charts/LevelBars.vue";
import LevelBadge from "../components/LevelBadge.vue";
import Button from "../components/ui/Button.vue";
import Card from "../components/ui/Card.vue";
import Input from "../components/ui/Input.vue";
import Select, { type SelectOption } from "../components/ui/Select.vue";
import { describeError, fetchOverview } from "../lib/api";
import { filters } from "../lib/filters";
import { formatNumber, formatPercent, formatRelative } from "../lib/format";
import type { Counted, Overview } from "../lib/model";
import { navigate } from "../lib/router";

const data = ref<Overview | null>(null);
const loading = ref(true);
const error = ref("");

const rangeOptions: SelectOption[] = [
  { value: "1h", label: "Última hora" },
  { value: "6h", label: "Últimas 6 horas" },
  { value: "24h", label: "Últimas 24 horas" },
  { value: "7d", label: "Últimos 7 días" },
  { value: "30d", label: "Últimos 30 días" },
];

const environmentOptions = computed<SelectOption[]>(() => {
  const options: SelectOption[] = [{ value: "", label: "Todos los entornos" }];
  for (const environment of data.value?.environments ?? []) {
    options.push({ value: environment.name, label: environment.name });
  }
  return options;
});

const kpis = computed(() => {
  const totals = data.value?.totals;
  const ratio = totals?.error_ratio ?? 0;
  return [
    {
      label: "Eventos",
      value: formatNumber(totals?.events ?? 0),
      icon: Activity,
      hint: "en el rango elegido",
    },
    {
      label: "Incidencias",
      value: formatNumber(totals?.issues ?? 0),
      icon: Bug,
      hint: "huellas únicas",
    },
    {
      label: "Usuarios",
      value: formatNumber(totals?.users ?? 0),
      icon: Users,
      hint: "afectados",
    },
    {
      label: "Errores",
      value: formatPercent(ratio),
      icon: TriangleAlert,
      hint: "sobre el total",
    },
  ];
});

async function load(): Promise<void> {
  loading.value = true;
  error.value = "";
  try {
    data.value = await fetchOverview(filters);
  } catch (cause) {
    error.value = describeError(cause);
  } finally {
    loading.value = false;
  }
}

function openIssue(fingerprint: string): void {
  navigate({ name: "issue", fingerprint });
}

function panelRows(rows: Counted[]): Counted[] {
  return rows.slice(0, 6);
}

onMounted(() => {
  void load();
});

watch(
  () => [filters.range, filters.environment],
  () => {
    void load();
  },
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
        <span class="catch-label">Entorno</span>
        <Select v-model="filters.environment" :options="environmentOptions" />
      </label>
      <label class="flex flex-col gap-1">
        <span class="catch-label">Release</span>
        <Input
          v-model="filters.release"
          placeholder="todas"
          class="w-36"
          @change="load"
          @keyup.enter="load"
        />
      </label>
      <div class="ml-auto flex items-center gap-2">
        <span v-if="loading" class="text-[11px] text-faint">actualizando…</span>
        <Button variant="secondary" size="sm" @click="load">
          <RefreshCw :class="['size-3.5', loading && 'rdd-spin']" />
          Refrescar
        </Button>
      </div>
    </div>

    <div
      v-if="error.length > 0"
      class="rounded-md border border-danger/40 bg-danger-soft px-3 py-2 text-[12px] text-danger"
    >
      {{ error }}
    </div>

    <div class="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
      <Card v-for="kpi in kpis" :key="kpi.label" class="relative">
        <div class="flex items-start justify-between">
          <span class="catch-label">{{ kpi.label }}</span>
          <component :is="kpi.icon" class="size-4 text-accent" />
        </div>
        <p class="mt-2 font-display text-[26px] leading-none text-fg">{{ kpi.value }}</p>
        <p class="mt-1 text-[11px] text-faint">{{ kpi.hint }}</p>
      </Card>
    </div>

    <div class="grid gap-4 xl:grid-cols-[minmax(0,2fr)_minmax(280px,1fr)]">
      <Card title="Eventos por intervalo" :subtitle="`${formatNumber(data?.totals.events ?? 0)} eventos en el rango`">
        <AreaChart :points="data?.series ?? []" />
      </Card>
      <Card title="Distribución por nivel">
        <LevelBars v-if="data" :levels="data.levels" />
        <p v-else class="text-[12px] text-faint">Cargando…</p>
      </Card>
    </div>

    <div class="grid gap-4 xl:grid-cols-2">
      <Card title="Top de incidencias" :subtitle="`${formatNumber(data?.issue_total ?? 0)} incidencias únicas`">
        <ul v-if="(data?.top_issues.length ?? 0) > 0" class="divide-y divide-line-muted">
          <li v-for="issue in data?.top_issues ?? []" :key="issue.fingerprint">
            <button
              class="flex w-full items-center gap-3 py-2 text-left transition-colors hover:bg-inset"
              @click="openIssue(issue.fingerprint)"
            >
              <LevelBadge :level="issue.level" />
              <span class="min-w-0 flex-1 truncate text-[12.5px] text-fg">{{ issue.message }}</span>
              <span class="catch-mono text-[11.5px] text-muted">{{ formatNumber(issue.count) }}</span>
              <span class="w-16 text-right text-[10.5px] text-faint">{{ formatRelative(issue.last_seen) }}</span>
            </button>
          </li>
        </ul>
        <p v-else class="py-3 text-[12px] text-faint">Todavía no hay incidencias.</p>
      </Card>

      <Card title="Culprits" subtitle="primer frame de la aplicación">
        <ul v-if="(data?.culprits.length ?? 0) > 0" class="space-y-1.5">
          <li
            v-for="row in panelRows(data?.culprits ?? [])"
            :key="row.name"
            class="flex items-center justify-between gap-3"
          >
            <span class="catch-mono truncate text-[11.5px] text-muted">{{ row.name }}</span>
            <span class="catch-mono text-[11.5px] text-fg">{{ formatNumber(row.count) }}</span>
          </li>
        </ul>
        <p v-else class="text-[12px] text-faint">Sin stacks todavía.</p>
      </Card>
    </div>

    <div class="grid gap-4 md:grid-cols-3">
      <Card title="Entornos">
        <ul v-if="(data?.environments.length ?? 0) > 0" class="space-y-1.5">
          <li
            v-for="row in panelRows(data?.environments ?? [])"
            :key="row.name"
            class="flex items-center justify-between gap-3 text-[12px]"
          >
            <span class="truncate text-muted">{{ row.name }}</span>
            <span class="catch-mono text-fg">{{ formatNumber(row.count) }}</span>
          </li>
        </ul>
        <p v-else class="text-[12px] text-faint">—</p>
      </Card>
      <Card title="Releases">
        <ul v-if="(data?.releases.length ?? 0) > 0" class="space-y-1.5">
          <li
            v-for="row in panelRows(data?.releases ?? [])"
            :key="row.name"
            class="flex items-center justify-between gap-3 text-[12px]"
          >
            <span class="truncate text-muted">{{ row.name }}</span>
            <span class="catch-mono text-fg">{{ formatNumber(row.count) }}</span>
          </li>
        </ul>
        <p v-else class="text-[12px] text-faint">—</p>
      </Card>
      <Card title="Tags" subtitle="eventos por etiqueta">
        <ul v-if="(data?.tags.length ?? 0) > 0" class="space-y-1.5">
          <li
            v-for="row in panelRows(data?.tags ?? [])"
            :key="row.name"
            class="flex items-center justify-between gap-3 text-[12px]"
          >
            <span class="truncate text-muted">{{ row.name }}</span>
            <span class="catch-mono text-fg">{{ formatNumber(row.count) }}</span>
          </li>
        </ul>
        <p v-else class="text-[12px] text-faint">—</p>
      </Card>
    </div>
  </div>
</template>
