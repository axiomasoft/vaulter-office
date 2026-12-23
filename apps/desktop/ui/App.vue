<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { VaulterDocumentNode } from '@vaulter/vue';
import SearchPanel, { type SearchHitItem } from './search.vue';
import RecoveryPanel from './recovery.vue';
import { createTabManager } from './tabs';
import { note } from './local';

const manager = createTabManager();
const tabs = ref([...manager.tabs.values()]);
const active = ref(note.id);
const text = ref('');
const cells = ref([10, 20, 30]);
const sum = computed(() => cells.value.reduce((acc, n) => acc + Number(n), 0));
const query = ref('');
const saved = ref(false);
const warning = ref('');
const dirty = computed(() => tabs.value.filter(tab => tab.state === 'dirty'));

function open(id: string, title: string) {
  manager.openTab(id, id, title);
  manager.markReady(id, true, true);
  tabs.value = [...manager.tabs.values()];
}
open(note.id, note.name);
open('sheet', 'Таблица');

onMounted(async () => {
  if (!isTauri()) return;
  try {
    const targets = await invoke<string[]>('sessionDescribe');
    targets.forEach((title, i) => open('launch-' + i, title));
    if (targets.length) active.value = 'launch-0';
  } catch {
    warning.value = 'Не удалось получить список файлов запуска.';
  }
});

function content(id: string) {
  if (id === note.id) return text.value;
  if (id === 'sheet') return [...cells.value, sum.value].join('\t');
  return '';
}

function editNote(event: Event, setContent: (body: string[]) => void) {
  text.value = (event.target as HTMLTextAreaElement).value;
  update(note.id);
  setContent([text.value]);
}

function update(id: string) {
  manager.saveDraft(id, content(id));
  tabs.value = [...manager.tabs.values()];
  if (id === note.id) saved.value = false;
}

function exportDraft(id: string) {
  const tab = manager.tabs.get(id);
  if (!tab || !manager.drafts.has(id)) return;
  const url = URL.createObjectURL(new Blob([content(id)], { type: 'text/plain;charset=utf-8' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = tab.title + (id === 'sheet' ? '.tsv' : '.txt');
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function normalize(value: string) {
  return value.toLocaleLowerCase('ru').replaceAll('ё', 'е');
}

const results = computed<SearchHitItem[]>(() => {
  const needle = normalize(query.value.trim());
  if (!needle) return [];
  return tabs.value.flatMap(tab => {
    const body = content(tab.tabId);
    const offset = normalize(body).indexOf(needle);
    if (offset < 0 && !normalize(tab.title).includes(needle)) return [];
    return [{ workspace: 'local', resource: tab.tabId, title: tab.title, nameOnly: offset < 0,
      snippet: offset < 0 ? undefined : body.slice(Math.max(0, offset - 30), offset + 60) }];
  });
});
</script>

<template>
  <main>
    <h1>Vaulter Office</h1>
    <p>Локальная сессия. До закрытия окна экспортируйте нужные черновики.</p>
    <p v-if="warning" role="alert">{{ warning }}</p>
    <nav aria-label="Открытые вкладки">
      <button v-for="tab in tabs" :key="tab.tabId" type="button"
        :aria-pressed="tab.tabId === active" @click="active = tab.tabId">{{ tab.title }}</button>
    </nav>
    <section v-show="active === note.id">
      <VaulterDocumentNode :node="note" :collaboration="false" @saved="saved = true">
        <template #default="{ readonly, setContent }">
          <textarea :value="text" aria-label="Текст заметки" :readonly="readonly"
            @input="editNote($event, setContent)" />
        </template>
      </VaulterDocumentNode>
      <p v-if="saved" role="status">Изменения применены в памяти.</p>
    </section>
    <section v-if="active === 'sheet'">
      <label v-for="(_, index) in cells" :key="index">A{{ index + 1 }}
        <input type="number" v-model.number="cells[index]" @change="update('sheet')" />
      </label>
      <p>Сумма <output>{{ sum }}</output></p>
    </section>
    <p v-if="active.startsWith('launch-')">Файл выбран. Доступ к содержимому внешних файлов в этом профиле отключён.</p>
    <SearchPanel :results="results" @search="query = $event" @open="active = $event.resource" />
    <RecoveryPanel :isolated-tabs="[]" :dirty-tabs="dirty" @export-draft="exportDraft" />
  </main>
</template>

<style scoped>
main { max-width: 52rem; margin: 2rem auto; padding: 1rem; font: 1rem system-ui, sans-serif; }
button, input, textarea { font: inherit; padding: .6rem; }
button[aria-pressed=true] { background: #152a45; color: white; }
nav { display: flex; gap: .5rem; flex-wrap: wrap; margin: 1rem 0; }
textarea { width: 100%; min-height: 14rem; box-sizing: border-box; }
label { display: block; margin-bottom: .5rem; }
</style>
