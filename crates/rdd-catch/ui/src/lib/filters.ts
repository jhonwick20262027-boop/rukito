import { reactive } from "vue";

export const filters = reactive({
  range: "24h",
  level: "",
  environment: "",
  release: "",
  q: "",
});

export function resetFilters(): void {
  filters.level = "";
  filters.environment = "";
  filters.release = "";
  filters.q = "";
}
