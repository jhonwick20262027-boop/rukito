<script setup lang="ts">
import { onMounted, ref } from "vue";
import { KeyRound, RefreshCw } from "@lucide/vue";

import Button from "../components/ui/Button.vue";
import Card from "../components/ui/Card.vue";
import Input from "../components/ui/Input.vue";
import { describeError, fetchSettings, saveSettings } from "../lib/api";
import { auth, clearToken, saveToken } from "../lib/auth";
import type { Settings, WebhookInput } from "../lib/model";

const settings = ref<Settings | null>(null);
const retention = ref("720");
const tokenDraft = ref(auth.token);
const loading = ref(true);
const error = ref("");
const notice = ref("");

async function load(): Promise<void> {
  loading.value = true;
  error.value = "";
  try {
    settings.value = await fetchSettings();
    retention.value = String(settings.value.retention_hours);
  } catch (cause) {
    error.value = describeError(cause);
  } finally {
    loading.value = false;
  }
}

async function saveRetention(): Promise<void> {
  if (settings.value === null) return;
  const hours = Number.parseInt(retention.value, 10);
  if (!Number.isFinite(hours) || hours < 1 || hours > 8760) {
    error.value = "la retención debe estar entre 1 y 8760 horas";
    return;
  }
  error.value = "";
  notice.value = "";
  try {
    const webhooks: WebhookInput[] = settings.value.webhooks.map((webhook) => ({
      id: webhook.id,
      url: webhook.url,
      enabled: webhook.enabled,
      min_level: webhook.min_level,
      environments: webhook.environments,
    }));
    settings.value = await saveSettings({ webhooks, retention_hours: hours });
    notice.value = "retención guardada";
  } catch (cause) {
    error.value = describeError(cause);
  }
}

function connect(): void {
  saveToken(tokenDraft.value);
  notice.value = tokenDraft.value.trim().length > 0 ? "Bearer guardado" : "Bearer eliminado";
}

function disconnect(): void {
  clearToken();
  tokenDraft.value = "";
  notice.value = "sesión local borrada";
}

onMounted(() => {
  void load();
});
</script>

<template>
  <div class="space-y-5">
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

    <Card title="Conexión" subtitle="El Bearer se guarda en sessionStorage; nunca viaja en la URL ni en el HTML.">
      <div class="flex flex-wrap items-end gap-3">
        <label class="flex min-w-64 flex-1 flex-col gap-1">
          <span class="catch-label">Bearer de administración</span>
          <Input
            v-model="tokenDraft"
            type="password"
            placeholder="pega el JWT del usuario admin"
            autocomplete="off"
          />
        </label>
        <Button variant="primary" size="sm" @click="connect">
          <KeyRound class="size-3.5" />
          {{ auth.token.length > 0 ? "Reemplazar" : "Conectar" }}
        </Button>
        <Button v-if="auth.token.length > 0" variant="ghost" size="sm" @click="disconnect">
          Borrar
        </Button>
      </div>
      <p class="mt-3 text-[11px] text-faint">
        La ingesta no usa este Bearer: los SDK envían
        <code class="catch-mono rounded bg-inset px-1">x-rdd-catch-auth: RddCatch key=…</code>
        con la clave pública del DSN.
      </p>
    </Card>

    <Card title="Retención" subtitle="Horas que se conservan los eventos al podar.">
      <div class="flex flex-wrap items-end gap-3">
        <label class="flex w-40 flex-col gap-1">
          <span class="catch-label">Horas</span>
          <Input v-model="retention" type="number" />
        </label>
        <Button variant="primary" size="sm" :disabled="loading" @click="saveRetention">
          Guardar
        </Button>
        <Button variant="ghost" size="sm" @click="load">
          <RefreshCw :class="['size-3.5', loading && 'rdd-spin']" />
          Recargar
        </Button>
      </div>
      <p class="mt-3 text-[11px] text-faint">
        El store por defecto es SQL (SQLite) sobre el adaptador de la aplicación; también admite
        Redis con la feature <code class="catch-mono rounded bg-inset px-1">redis</code>.
      </p>
    </Card>

    <Card title="Configuración del SDK" subtitle="Variables que lee CatchConfig::from_env.">
      <dl class="grid gap-2 text-[11.5px] md:grid-cols-[220px_minmax(0,1fr)]">
        <dt class="catch-mono text-accent-strong">RDD_CATCH_DSN</dt>
        <dd class="text-muted">https://clave@host/proyecto; sin DSN, la captura escribe en el store local.</dd>
        <dt class="catch-mono text-accent-strong">RDD_CATCH_ENVIRONMENT</dt>
        <dd class="text-muted">development por defecto.</dd>
        <dt class="catch-mono text-accent-strong">RDD_CATCH_RELEASE</dt>
        <dd class="text-muted">versión del crate por defecto.</dd>
        <dt class="catch-mono text-accent-strong">RDD_CATCH_TAGS</dt>
        <dd class="text-muted">lista clave=valor separada por comas.</dd>
        <dt class="catch-mono text-accent-strong">RDD_CATCH_SAMPLE_RATE</dt>
        <dd class="text-muted">0 a 1, muestreo determinista por evento.</dd>
      </dl>
      <pre class="catch-mono mt-3 overflow-auto rounded-md border border-line bg-canvas p-3 text-[11px] text-muted">rdd::catch::init(rdd::catch::CatchConfig::from_env()?, store)?;
rdd::catch::install_panic_hook();

if let Err(err) = tarea().await {
    rdd::catch(&amp;err);
}</pre>
    </Card>
  </div>
</template>
