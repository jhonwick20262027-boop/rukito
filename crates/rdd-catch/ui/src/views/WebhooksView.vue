<script setup lang="ts">
import { onMounted, reactive, ref } from "vue";
import { KeyRound, Plus, Send, Trash2 } from "@lucide/vue";

import Badge from "../components/ui/Badge.vue";
import Button from "../components/ui/Button.vue";
import Card from "../components/ui/Card.vue";
import Input from "../components/ui/Input.vue";
import Select, { type SelectOption } from "../components/ui/Select.vue";
import { describeError, fetchSettings, saveSettings, testWebhook } from "../lib/api";
import { formatNumber } from "../lib/format";
import { parseLevel, type Settings, type WebhookInput, type WebhookModel } from "../lib/model";

interface FormState {
  url: string;
  secret: string;
  min_level: string;
  environments: string;
  enabled: boolean;
}

const settings = ref<Settings | null>(null);
const loading = ref(true);
const error = ref("");
const notice = ref("");
const editing = ref("");

const form = reactive<FormState>({
  url: "",
  secret: "",
  min_level: "error",
  environments: "",
  enabled: true,
});

const levelOptions: SelectOption[] = [
  { value: "fatal", label: "Solo fatal" },
  { value: "error", label: "Error y fatal" },
  { value: "warning", label: "Warning y superiores" },
  { value: "info", label: "Info y superiores" },
  { value: "debug", label: "Todo" },
];

async function load(): Promise<void> {
  loading.value = true;
  error.value = "";
  try {
    settings.value = await fetchSettings();
  } catch (cause) {
    error.value = describeError(cause);
  } finally {
    loading.value = false;
  }
}

function resetForm(): void {
  form.url = "";
  form.secret = "";
  form.min_level = "error";
  form.environments = "";
  form.enabled = true;
}

function startNew(): void {
  editing.value = "new";
  notice.value = "";
  resetForm();
}

function startEdit(webhook: WebhookModel): void {
  editing.value = webhook.id;
  notice.value = "";
  form.url = webhook.url;
  form.secret = "";
  form.min_level = webhook.min_level;
  form.environments = webhook.environments.join(", ");
  form.enabled = webhook.enabled;
}

function cancel(): void {
  editing.value = "";
  resetForm();
}

function toInput(webhook: WebhookModel, enabled: boolean): WebhookInput {
  return {
    id: webhook.id,
    url: webhook.url,
    enabled,
    min_level: webhook.min_level,
    environments: webhook.environments,
  };
}

function parseEnvironments(value: string): string[] {
  return value
    .split(",")
    .map((item) => item.trim())
    .filter((item) => item.length > 0);
}

async function persist(webhooks: WebhookInput[]): Promise<void> {
  if (settings.value === null) return;
  const saved = await saveSettings({
    webhooks,
    retention_hours: settings.value.retention_hours,
  });
  settings.value = saved;
}

async function save(): Promise<void> {
  if (settings.value === null) return;
  const url = form.url.trim();
  if (url.length === 0) {
    error.value = "la URL del webhook es obligatoria";
    return;
  }
  error.value = "";
  notice.value = "";
  try {
    const others = settings.value.webhooks
      .filter((webhook) => webhook.id !== editing.value)
      .map((webhook) => toInput(webhook, webhook.enabled));
    const target: WebhookInput = {
      url,
      enabled: form.enabled,
      min_level: parseLevel(form.min_level),
      environments: parseEnvironments(form.environments),
    };
    if (editing.value !== "new") target.id = editing.value;
    const secret = form.secret.trim();
    if (secret.length > 0) target.secret = secret;
    await persist([...others, target]);
    editing.value = "";
    resetForm();
    notice.value = "webhook guardado";
  } catch (cause) {
    error.value = describeError(cause);
  }
}

async function toggle(webhook: WebhookModel): Promise<void> {
  if (settings.value === null) return;
  error.value = "";
  try {
    const webhooks = settings.value.webhooks.map((item) =>
      item.id === webhook.id
        ? toInput(item, !webhook.enabled)
        : toInput(item, item.enabled),
    );
    await persist(webhooks);
    notice.value = webhook.enabled ? "webhook deshabilitado" : "webhook habilitado";
  } catch (cause) {
    error.value = describeError(cause);
  }
}

async function remove(webhook: WebhookModel): Promise<void> {
  if (settings.value === null) return;
  if (!window.confirm(`¿Eliminar el webhook ${webhook.url}?`)) return;
  error.value = "";
  try {
    const webhooks = settings.value.webhooks
      .filter((item) => item.id !== webhook.id)
      .map((item) => toInput(item, item.enabled));
    await persist(webhooks);
    notice.value = "webhook eliminado";
  } catch (cause) {
    error.value = describeError(cause);
  }
}

async function send(webhook: WebhookModel): Promise<void> {
  error.value = "";
  notice.value = "";
  try {
    const sent = await testWebhook(webhook.id);
    notice.value = sent ? "evento de prueba enviado" : "el destino no confirmó el envío";
  } catch (cause) {
    error.value = describeError(cause);
  }
}

onMounted(() => {
  void load();
});
</script>

<template>
  <div class="space-y-5">
    <div class="flex flex-wrap items-center gap-2">
      <p class="text-[12px] text-muted">
        Cada evento guardado se firma con HMAC-SHA256 y se envía a los destinos habilitados.
      </p>
      <Button variant="primary" size="sm" class="ml-auto" @click="startNew">
        <Plus class="size-3.5" />
        Nuevo webhook
      </Button>
    </div>

    <div
      v-if="error.length > 0"
      class="rounded-md border border-danger/40 bg-danger-soft px-3 py-2 text-[12px] text-danger"
    >
      {{ error }}
    </div>
    <div
      v-if="notice.length > 0"
      class="rounded-md border border-success/40 bg-success-soft px-3 py-2 text-[12px] text-success"
    >
      {{ notice }}
    </div>

    <Card :padded="false">
      <div class="grid grid-cols-[minmax(0,1fr)_120px_120px_90px] gap-3 border-b border-line px-4 py-2 text-[10.5px] font-semibold tracking-[0.06em] text-faint uppercase">
        <span>Destino</span>
        <span>Nivel mínimo</span>
        <span>Entornos</span>
        <span class="text-right">Acciones</span>
      </div>
      <ul v-if="(settings?.webhooks.length ?? 0) > 0" class="divide-y divide-line-muted">
        <li
          v-for="webhook in settings?.webhooks ?? []"
          :key="webhook.id"
          class="grid grid-cols-[minmax(0,1fr)_120px_120px_90px] items-center gap-3 px-4 py-2.5"
        >
          <div class="min-w-0">
            <p class="catch-mono truncate text-[11.5px] text-fg">{{ webhook.url }}</p>
            <div class="mt-1 flex flex-wrap items-center gap-1.5">
              <Badge :variant="webhook.enabled ? 'success' : 'neutral'">
                {{ webhook.enabled ? "activo" : "pausado" }}
              </Badge>
              <Badge v-if="webhook.has_secret" variant="accent">
                <KeyRound class="size-2.5" />
                firmado
              </Badge>
              <Badge v-else variant="warning">sin secreto</Badge>
            </div>
          </div>
          <span class="text-[11.5px] capitalize text-muted">{{ webhook.min_level }}</span>
          <span class="truncate text-[11px] text-faint">
            {{ webhook.environments.length > 0 ? webhook.environments.join(", ") : "todos" }}
          </span>
          <div class="flex justify-end gap-1">
            <Button variant="ghost" size="icon" title="Probar" @click="send(webhook)">
              <Send class="size-3.5" />
            </Button>
            <Button variant="ghost" size="sm" @click="startEdit(webhook)">Editar</Button>
            <Button variant="ghost" size="icon" title="Eliminar" @click="remove(webhook)">
              <Trash2 class="size-3.5 text-danger" />
            </Button>
          </div>
        </li>
      </ul>
      <p v-else class="px-4 py-10 text-center text-[12px] text-faint">
        {{ loading ? "Cargando webhooks…" : "Sin webhooks configurados." }}
      </p>
      <div class="flex items-center justify-between border-t border-line px-4 py-2">
        <span class="text-[11px] text-faint">
          {{ formatNumber(settings?.webhooks.length ?? 0) }} destinos · {{ formatNumber(settings?.retention_hours ?? 0) }} h de retención
        </span>
        <div class="flex items-center gap-1">
          <span v-for="webhook in settings?.webhooks ?? []" :key="webhook.id">
            <button
              class="h-1.5 w-3 rounded-full"
              :class="webhook.enabled ? 'bg-success' : 'bg-line-strong'"
              :title="webhook.enabled ? 'deshabilitar' : 'habilitar'"
              :aria-label="webhook.enabled ? 'deshabilitar' : 'habilitar'"
              @click="toggle(webhook)"
            />
          </span>
        </div>
      </div>
    </Card>

    <Card
      v-if="editing.length > 0"
      :title="editing === 'new' ? 'Nuevo webhook' : 'Editar webhook'"
      subtitle="El secreto nunca se devuelve; déjalo vacío para conservar el anterior."
    >
      <div class="grid gap-3 md:grid-cols-2">
        <label class="flex flex-col gap-1 md:col-span-2">
          <span class="catch-label">URL</span>
          <Input v-model="form.url" placeholder="https://example.com/rdd-catch" />
        </label>
        <label class="flex flex-col gap-1">
          <span class="catch-label">Secreto HMAC</span>
          <Input v-model="form.secret" type="password" placeholder="nuevo secreto" autocomplete="new-password" />
        </label>
        <label class="flex flex-col gap-1">
          <span class="catch-label">Nivel mínimo</span>
          <Select v-model="form.min_level" :options="levelOptions" />
        </label>
        <label class="flex flex-col gap-1">
          <span class="catch-label">Entornos</span>
          <Input v-model="form.environments" placeholder="production, staging" />
        </label>
        <label class="flex items-center gap-2 self-end text-[12px] text-muted">
          <input v-model="form.enabled" type="checkbox" class="size-3.5 accent-accent" />
          Habilitado
        </label>
      </div>
      <div class="mt-4 flex items-center gap-2">
        <Button variant="primary" size="sm" @click="save">Guardar</Button>
        <Button variant="ghost" size="sm" @click="cancel">Cancelar</Button>
      </div>
    </Card>
  </div>
</template>
