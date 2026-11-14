import { reactive } from "vue";

const STORAGE_KEY = "rdd-catch-token";

export const auth = reactive({
  token: sessionStorage.getItem(STORAGE_KEY) ?? "",
  required: false,
});

export function currentToken(): string {
  return auth.token;
}

export function saveToken(value: string): void {
  const trimmed = value.trim();
  auth.token = trimmed;
  auth.required = false;
  if (trimmed.length > 0) {
    sessionStorage.setItem(STORAGE_KEY, trimmed);
  } else {
    sessionStorage.removeItem(STORAGE_KEY);
  }
}

export function clearToken(): void {
  saveToken("");
  auth.required = true;
}

export function markRequired(): void {
  auth.required = true;
}
