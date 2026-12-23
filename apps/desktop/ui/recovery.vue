<script setup lang="ts">
import type { TabEntry } from './tabs';

defineProps<{
  isolatedTabs: TabEntry[];
  dirtyTabs: TabEntry[];
}>();

const emit = defineEmits<{
  (e: 'safe-preview', tabId: string): void;
  (e: 'export-draft', tabId: string): void;
  (e: 'dismiss', tabId: string): void;
}>();
</script>

<template>
  <section aria-label="Восстановление вкладок" role="region">
    <div v-if="isolatedTabs.length > 0" aria-live="polite">
      <h2>Изолированные вкладки (после 2 сбоев)</h2>
      <ul>
        <li v-for="tab in isolatedTabs" :key="tab.tabId">
          <span>{{ tab.title }} — исключена из автовосстановления</span>
          <button type="button" @click="emit('safe-preview', tab.tabId)">
            Безопасный просмотр
          </button>
          <button type="button" @click="emit('dismiss', tab.tabId)">
            Закрыть
          </button>
        </li>
      </ul>
    </div>

    <div v-if="dirtyTabs.length > 0" aria-live="polite">
      <h2>Несохранённые черновики</h2>
      <ul>
        <li v-for="tab in dirtyTabs" :key="tab.tabId">
          <span>{{ tab.title }} — состояние: {{ tab.state }}</span>
          <button type="button" @click="emit('export-draft', tab.tabId)">
            Экспорт черновика
          </button>
        </li>
      </ul>
    </div>
  </section>
</template>
