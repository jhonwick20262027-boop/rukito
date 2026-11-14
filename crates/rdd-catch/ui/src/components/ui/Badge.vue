<script setup lang="ts">
import { computed } from "vue";
import { cva, type VariantProps } from "class-variance-authority";

const badge = cva(
  "inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[10.5px] font-semibold uppercase tracking-[0.06em]",
  {
    variants: {
      variant: {
        neutral: "border-line bg-inset text-muted",
        accent: "border-accent/40 bg-accent-soft text-accent-strong",
        success: "border-success/40 bg-success-soft text-success",
        warning: "border-attention/40 bg-attention-soft text-attention",
        danger: "border-danger/40 bg-danger-soft text-danger",
      },
    },
    defaultVariants: { variant: "neutral" },
  },
);

type Variants = VariantProps<typeof badge>;

const props = withDefaults(defineProps<{ variant?: Variants["variant"] }>(), {
  variant: "neutral",
});

const classes = computed(() => badge({ variant: props.variant }));
</script>

<template>
  <span :class="classes"><slot /></span>
</template>
