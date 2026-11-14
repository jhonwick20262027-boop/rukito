<script setup lang="ts">
import { computed } from "vue";
import { LEVELS, type Level } from "../../lib/model";
import { formatNumber, formatPercent } from "../../lib/format";

const props = defineProps<{ levels: Record<Level, number> }>();

const color: Record<Level, string> = {
  fatal: "bg-danger",
  error: "bg-danger/70",
  warning: "bg-attention",
  info: "bg-success",
  debug: "bg-faint",
};

const rows = computed(() => {
  const total = LEVELS.reduce((sum, level) => sum + props.levels[level], 0);
  return LEVELS.map((level) => {
    const count = props.levels[level];
    const share = total === 0 ? 0 : count / total;
    return { level, count, share };
  });
});
</script>

<template>
  <div class="space-y-2.5">
    <div v-for="row in rows" :key="row.level" class="grid grid-cols-[64px_1fr_52px] items-center gap-2">
      <span class="text-[11.5px] font-medium capitalize text-muted">{{ row.level }}</span>
      <div class="h-2 overflow-hidden rounded-full bg-inset">
        <div
          :class="['h-full rounded-full transition-[width] duration-500', color[row.level]]"
          :style="{ width: `${Math.max(row.share * 100, row.count > 0 ? 3 : 0)}%` }"
        />
      </div>
      <span class="catch-mono text-right text-[11px] text-faint">
        {{ formatNumber(row.count) }} · {{ formatPercent(row.share) }}
      </span>
    </div>
  </div>
</template>
