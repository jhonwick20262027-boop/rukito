<script setup lang="ts">
export interface SelectOption {
  value: string;
  label: string;
}

interface Props {
  modelValue: string;
  options: SelectOption[];
  disabled?: boolean;
}

const props = withDefaults(defineProps<Props>(), { disabled: false });

const emit = defineEmits<{ "update:modelValue": [value: string] }>();

function onChange(event: Event): void {
  const target = event.target;
  if (target instanceof HTMLSelectElement) emit("update:modelValue", target.value);
}
</script>

<template>
  <select
    :value="props.modelValue"
    :disabled="props.disabled"
    class="h-8 rounded-md border border-line bg-canvas px-2 text-[12.5px] text-fg transition-colors focus:border-accent focus:outline-none disabled:opacity-60"
    @change="onChange"
  >
    <option v-for="option in props.options" :key="option.value" :value="option.value">
      {{ option.label }}
    </option>
  </select>
</template>
