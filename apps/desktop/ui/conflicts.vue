<script setup lang="ts">
import { computed, ref } from 'vue';

export type DesktopConflictChoice = 'local' | 'remote' | 'manual';

export interface DesktopConflictItem {
  id: string;
  label: string;
  baseValue: string;
  localValue: string;
  remoteValue: string;
  choices: DesktopConflictChoice[];
}

const props = defineProps<{
  tabId: string;
  items: DesktopConflictItem[];
  revoked?: boolean;
  staleMessage?: string | null;
  canExport?: boolean;
}>();

const emit = defineEmits<{
  apply: [payload: { tabId: string; resolutions: Array<{ id: string; choice: DesktopConflictChoice; text?: string }> }];
  defer: [tabId: string];
  'save-copy': [tabId: string];
}>();

const showBase = ref(false);
const choices = ref<Record<string, DesktopConflictChoice>>({});
const manualValues = ref<Record<string, string>>({});

const unresolvedCount = computed(() =>
  props.items.filter((item) => {
    const choice = choices.value[item.id];
    if (!choice) return true;
    if (choice === 'manual') return !(manualValues.value[item.id]?.trim());
    return false;
  }).length,
);

const canApply = computed(() => !props.revoked && props.items.length > 0 && unresolvedCount.value === 0);

function selectChoice(id: string, choice: DesktopConflictChoice) {
  choices.value = { ...choices.value, [id]: choice };
}

function submit() {
  if (!canApply.value) return;
  emit('apply', {
    tabId: props.tabId,
    resolutions: props.items.map((item) => {
      const choice = choices.value[item.id]!;
      return choice === 'manual'
        ? { id: item.id, choice, text: manualValues.value[item.id]?.trim() ?? '' }
        : { id: item.id, choice };
    }),
  });
}
</script>

<template>
  <section v-if="revoked" role="alert" aria-label="Разрешение конфликтов">
    <p>Доступ отозван. Обе версии скрыты и очищены.</p>
  </section>
  <section v-else-if="items.length > 0" role="region" aria-label="Разрешение конфликтов">
    <h2>Разрешение конфликтов</h2>
    <p role="status" aria-live="polite">Нерешённых вопросов: {{ unresolvedCount }}</p>
    <p v-if="staleMessage" role="alert">{{ staleMessage }}</p>

    <button type="button" @click="showBase = !showBase">
      {{ showBase ? 'Скрыть исходную' : 'Показать исходную' }}
    </button>

    <article v-for="item in items" :key="item.id">
      <h3>{{ item.label }}</h3>
      <p v-if="showBase"><strong>Исходная (B):</strong> {{ item.baseValue }}</p>
      <p><strong>На устройстве (L):</strong> {{ item.localValue }}</p>
      <p><strong>На сервере (R):</strong> {{ item.remoteValue }}</p>

      <div role="radiogroup" :aria-label="item.label">
        <button
          v-for="choice in item.choices"
          :key="choice"
          type="button"
          :aria-pressed="choices[item.id] === choice"
          @click="selectChoice(item.id, choice)"
        >
          {{ choice === 'local' ? 'Оставить свою' : choice === 'remote' ? 'Взять серверную' : 'Ввести вручную' }}
        </button>
      </div>

      <input
        v-if="choices[item.id] === 'manual'"
        v-model="manualValues[item.id]"
        type="text"
        :aria-label="`Значение вручную: ${item.label}`"
      />
    </article>

    <footer>
      <button type="button" @click="emit('defer', tabId)">Решить позже</button>
      <button v-if="canExport" type="button" @click="emit('save-copy', tabId)">Сохранить копию</button>
      <button type="button" :disabled="!canApply" @click="submit">Применить решение</button>
    </footer>
  </section>
</template>
