<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ArrowLeft, RefreshCw } from "@lucide/vue";

import LevelBadge from "../components/LevelBadge.vue";
import Button from "../components/ui/Button.vue";
import Card from "../components/ui/Card.vue";
import { describeError, fetchIssue } from "../lib/api";
import { formatDateTime, formatNumber, formatRelative, formatTime } from "../lib/format";
import type { EventModel, IssueDetail } from "../lib/model";
import { navigate } from "../lib/router";

const props = defineProps<{ fingerprint: string }>();

const detail = ref<IssueDetail | null>(null);
const loading = ref(true);
const error = ref("");
const selectedId = ref("");

const selected = computed<EventModel | null>(() => {
  const events = detail.value?.events ?? [];
  return events.find((event) => event.id === selectedId.value) ?? events[0] ?? null;
});

async function load(): Promise<void> {
  loading.value = true;
  error.value = "";
  try {
    detail.value = await fetchIssue(props.fingerprint);
    selectedId.value = detail.value?.events[0]?.id ?? "";
  } catch (cause) {
    error.value = describeError(cause);
    detail.value = null;
  } finally {
    loading.value = false;
  }
}

watch(
  () => props.fingerprint,
  () => {
    void load();
  },
  { immediate: true },
);
</script>

<template>
  <div class="space-y-5">
    <div class="flex items-center gap-3">
      <Button variant="ghost" size="sm" @click="navigate({ name: 'issues' })">
        <ArrowLeft class="size-3.5" />
        Incidencias
      </Button>
      <Button variant="secondary" size="sm" class="ml-auto" @click="load">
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

    <Card v-if="detail" :padded="false">
      <div class="border-b border-line p-4">
        <div class="flex flex-wrap items-center gap-2">
          <LevelBadge :level="detail.issue.level" />
          <span v-if="selected?.environment" class="catch-mono text-[10.5px] text-faint">
            {{ selected.environment }}
          </span>
          <span v-if="selected?.release" class="catch-mono text-[10.5px] text-faint">
            · {{ selected.release }}
          </span>
        </div>
        <h2 class="mt-2 text-[16px] leading-snug text-fg">{{ detail.issue.message }}</h2>
        <p class="catch-mono mt-1 truncate text-[10.5px] text-faint">{{ detail.issue.fingerprint }}</p>
        <div class="mt-3 flex flex-wrap gap-x-6 gap-y-1 text-[11.5px] text-muted">
          <span><strong class="text-fg">{{ formatNumber(detail.issue.count) }}</strong> eventos</span>
          <span><strong class="text-fg">{{ formatNumber(detail.issue.users) }}</strong> usuarios</span>
          <span>primero {{ formatDateTime(detail.issue.first_seen) }}</span>
          <span>último {{ formatRelative(detail.issue.last_seen) }}</span>
        </div>
      </div>

      <div class="grid xl:grid-cols-[300px_minmax(0,1fr)]">
        <ul class="max-h-[520px] divide-y divide-line-muted overflow-auto border-b border-line xl:border-r xl:border-b-0">
          <li v-for="event in detail.events" :key="event.id">
            <button
              :class="[
                'flex w-full flex-col gap-1 px-3 py-2 text-left transition-colors hover:bg-inset',
                event.id === selected?.id && 'bg-inset',
              ]"
              @click="selectedId = event.id"
            >
              <span class="flex items-center gap-2">
                <LevelBadge :level="event.level" />
                <span class="catch-mono ml-auto text-[10.5px] text-faint">{{ formatTime(event.timestamp) }}</span>
              </span>
              <span class="line-clamp-2 text-[12px] text-fg">{{ event.message }}</span>
              <span class="catch-mono truncate text-[10px] text-faint">{{ event.id }}</span>
            </button>
          </li>
        </ul>

        <div v-if="selected" class="space-y-5 p-4">
          <section>
            <h3 class="catch-label mb-2">Stack</h3>
            <template v-if="selected.exception">
              <p class="catch-mono mb-2 text-[11.5px] text-danger">
                {{ selected.exception.kind }}: {{ selected.exception.value }}
              </p>
              <ol v-if="selected.exception.frames.length > 0" class="space-y-1">
                <li
                  v-for="(frame, index) in selected.exception.frames"
                  :key="`${frame.symbol}-${index}`"
                  :class="[
                    'catch-mono flex flex-wrap items-baseline gap-x-2 rounded px-2 py-1 text-[11px]',
                    frame.in_app ? 'bg-accent-soft text-fg' : 'text-faint',
                  ]"
                >
                  <span class="text-faint">{{ index }}</span>
                  <span class="font-medium">{{ frame.symbol }}</span>
                  <span v-if="frame.file" class="ml-auto truncate text-[10.5px] text-muted">
                    {{ frame.file }}<template v-if="frame.line">:{{ frame.line }}</template>
                  </span>
                </li>
              </ol>
              <p v-else class="text-[12px] text-faint">El stack no está disponible.</p>
            </template>
            <p v-else class="text-[12px] text-faint">Evento de mensaje sin excepción.</p>
          </section>

          <section v-if="selected.breadcrumbs.length > 0">
            <h3 class="catch-label mb-2">Breadcrumbs</h3>
            <ol class="space-y-1.5 border-l border-line pl-3">
              <li v-for="(crumb, index) in selected.breadcrumbs" :key="index" class="relative">
                <span class="absolute top-1.5 -left-[17px] size-1.5 rounded-full bg-accent" />
                <div class="flex flex-wrap items-center gap-2 text-[11.5px]">
                  <span class="catch-mono text-[10px] text-faint">{{ formatTime(crumb.timestamp) }}</span>
                  <span class="font-medium text-accent-strong">{{ crumb.category }}</span>
                  <span class="text-fg">{{ crumb.message }}</span>
                </div>
                <p v-if="Object.keys(crumb.data).length > 0" class="catch-mono mt-0.5 text-[10px] text-faint">
                  {{ JSON.stringify(crumb.data) }}
                </p>
              </li>
            </ol>
          </section>

          <div class="grid gap-4 md:grid-cols-2">
            <section>
              <h3 class="catch-label mb-2">Tags</h3>
              <div v-if="Object.keys(selected.tags).length > 0" class="flex flex-wrap gap-1.5">
                <span
                  v-for="(value, key) in selected.tags"
                  :key="key"
                  class="catch-mono rounded border border-line bg-inset px-1.5 py-0.5 text-[10.5px] text-muted"
                >
                  <span class="text-accent-strong">{{ key }}</span>={{ value }}
                </span>
              </div>
              <p v-else class="text-[12px] text-faint">—</p>
            </section>

            <section>
              <h3 class="catch-label mb-2">Usuario</h3>
              <template v-if="selected.user">
                <p class="text-[12px] text-fg">{{ selected.user.id }}</p>
                <p v-if="selected.user.email" class="text-[11px] text-muted">{{ selected.user.email }}</p>
              </template>
              <p v-else class="text-[12px] text-faint">Anónimo</p>
            </section>
          </div>

          <section v-if="selected.request">
            <h3 class="catch-label mb-2">Petición</h3>
            <p class="catch-mono text-[11.5px] text-fg">
              {{ selected.request.method }} {{ selected.request.path }}
            </p>
            <p v-if="selected.request.request_id" class="catch-mono text-[10.5px] text-faint">
              request-id {{ selected.request.request_id }}
            </p>
            <dl class="mt-2 grid grid-cols-[140px_minmax(0,1fr)] gap-x-3 gap-y-1 text-[11px]">
              <template v-for="(value, key) in selected.request.headers" :key="key">
                <dt class="catch-mono truncate text-faint">{{ key }}</dt>
                <dd class="catch-mono truncate text-muted">{{ value }}</dd>
              </template>
            </dl>
          </section>

          <section v-if="Object.keys(selected.extra).length > 0">
            <h3 class="catch-label mb-2">Extra</h3>
            <dl class="grid grid-cols-[160px_minmax(0,1fr)] gap-x-3 gap-y-1 text-[11px]">
              <template v-for="(value, key) in selected.extra" :key="key">
                <dt class="catch-mono truncate text-faint">{{ key }}</dt>
                <dd class="catch-mono break-all text-muted">{{ value }}</dd>
              </template>
            </dl>
          </section>

          <p class="catch-mono text-[10px] text-faint">
            {{ selected.id }} · {{ selected.handled ? "capturado" : "no manejado" }}
          </p>
        </div>
      </div>
    </Card>

    <Card v-else-if="!loading" :padded="false">
      <p class="px-4 py-10 text-center text-[12px] text-faint">No se encontró la incidencia.</p>
    </Card>
  </div>
</template>
