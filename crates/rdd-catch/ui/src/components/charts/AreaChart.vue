<script setup lang="ts">
import { computed } from "vue";
import type { Point } from "../../lib/model";
import { formatDay, formatNumber, formatTime } from "../../lib/format";

const props = defineProps<{ points: Point[] }>();

const width = 720;
const height = 170;
const pad = 10;

const peak = computed(() =>
  props.points.reduce((maximum, point) => Math.max(maximum, point.count), 0),
);
const ceiling = computed(() => Math.max(1, peak.value));

const coords = computed(() =>
  props.points.map((point, index) => {
    const x =
      props.points.length <= 1
        ? width / 2
        : pad + (index * (width - pad * 2)) / (props.points.length - 1);
    const y = height - pad - (point.count / ceiling.value) * (height - pad * 2);
    return { x, y };
  }),
);

const line = computed(() =>
  coords.value
    .map((coord, index) => `${index === 0 ? "M" : "L"}${coord.x.toFixed(1)},${coord.y.toFixed(1)}`)
    .join(" "),
);

const area = computed(() => {
  const first = coords.value[0];
  const last = coords.value[coords.value.length - 1];
  if (first === undefined || last === undefined) return "";
  return `${line.value} L${last.x.toFixed(1)},${height - pad} L${first.x.toFixed(1)},${height - pad} Z`;
});

const empty = computed(() => props.points.every((point) => point.count === 0));
const firstPoint = computed(() => props.points[0]);
const lastPoint = computed(() => props.points[props.points.length - 1]);
const longRange = computed(() => {
  const first = firstPoint.value;
  const last = lastPoint.value;
  if (first === undefined || last === undefined) return false;
  return last.timestamp - first.timestamp > 36 * 3600 * 1000;
});
</script>

<template>
  <div class="relative">
    <svg
      :viewBox="`0 0 ${width} ${height}`"
      preserveAspectRatio="none"
      class="h-40 w-full"
      role="img"
      aria-label="Eventos por intervalo"
    >
      <defs>
        <linearGradient id="catch-area" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.35" />
          <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.02" />
        </linearGradient>
      </defs>
      <line
        v-for="index in 4"
        :key="index"
        :x1="0"
        :x2="width"
        :y1="(height / 5) * index"
        :y2="(height / 5) * index"
        stroke="var(--border-muted)"
        stroke-width="1"
        stroke-dasharray="3 5"
      />
      <path v-if="area.length > 0" :d="area" fill="url(#catch-area)" />
      <path
        v-if="line.length > 0"
        :d="line"
        fill="none"
        stroke="var(--accent)"
        stroke-width="2"
        stroke-linejoin="round"
        stroke-linecap="round"
        vector-effect="non-scaling-stroke"
      />
    </svg>
    <div
      v-if="empty"
      class="absolute inset-0 flex items-center justify-center text-[12px] text-faint"
    >
      sin eventos en el rango
    </div>
    <div class="mt-1 flex items-center justify-between text-[10.5px] text-faint">
      <span class="catch-mono">
        {{ firstPoint ? (longRange ? formatDay(firstPoint.timestamp) : formatTime(firstPoint.timestamp)) : "—" }}
      </span>
      <span class="catch-mono">pico {{ formatNumber(peak) }}</span>
      <span class="catch-mono">
        {{ lastPoint ? (longRange ? formatDay(lastPoint.timestamp) : formatTime(lastPoint.timestamp)) : "—" }}
      </span>
    </div>
  </div>
</template>
