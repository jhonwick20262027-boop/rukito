<script setup lang="ts">
import { computed } from "vue";
import Badge from "./ui/Badge.vue";
import type { Level } from "../lib/model";

const props = defineProps<{ level: Level }>();

type Variant = "neutral" | "accent" | "success" | "warning" | "danger";

const variant = computed<Variant>(() => {
  switch (props.level) {
    case "fatal":
    case "error":
      return "danger";
    case "warning":
      return "warning";
    case "info":
      return "success";
    default:
      return "neutral";
  }
});
</script>

<template>
  <Badge :variant="variant">{{ props.level }}</Badge>
</template>
