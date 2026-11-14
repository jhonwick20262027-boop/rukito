<script setup lang="ts">
import { cn } from "../../lib/utils";

interface Props {
  title?: string;
  subtitle?: string;
  padded?: boolean;
}

const props = withDefaults(defineProps<Props>(), {
  title: "",
  subtitle: "",
  padded: true,
});
</script>

<template>
  <section :class="cn('catch-panel overflow-hidden', props.padded && 'p-4')">
    <header v-if="props.title" class="mb-3 flex items-start justify-between gap-3">
      <div>
        <h2 class="text-[13px] font-semibold text-fg">{{ props.title }}</h2>
        <p v-if="props.subtitle" class="mt-0.5 text-[11.5px] text-faint">{{ props.subtitle }}</p>
      </div>
      <slot name="actions" />
    </header>
    <slot />
  </section>
</template>
