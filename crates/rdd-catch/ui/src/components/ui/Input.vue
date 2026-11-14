<script setup lang="ts">
interface Props {
  modelValue: string;
  placeholder?: string;
  type?: "text" | "password" | "number" | "search";
  autocomplete?: string;
  disabled?: boolean;
}

const props = withDefaults(defineProps<Props>(), {
  placeholder: "",
  type: "text",
  autocomplete: "off",
  disabled: false,
});

const emit = defineEmits<{ "update:modelValue": [value: string] }>();

function onInput(event: Event): void {
  const target = event.target;
  if (target instanceof HTMLInputElement) emit("update:modelValue", target.value);
}
</script>

<template>
  <input
    :value="props.modelValue"
    :type="props.type"
    :placeholder="props.placeholder"
    :autocomplete="props.autocomplete"
    :disabled="props.disabled"
    class="h-8 w-full rounded-md border border-line bg-canvas px-2.5 text-[12.5px] text-fg transition-colors placeholder:text-faint focus:border-accent focus:outline-none disabled:opacity-60"
    @input="onInput"
  />
</template>
