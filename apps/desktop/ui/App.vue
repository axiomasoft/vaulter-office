<script setup lang="ts">
import { computed, ref } from 'vue';
import AccountsPanel from './accounts.vue';
import ConflictsPanel, { type DesktopConflictChoice, type DesktopConflictItem } from './conflicts.vue';
import RecoveryPanel from './recovery.vue';
import SearchPanel, { type SearchHitItem } from './search.vue';
import { createTabManager, type TabEntry } from './tabs';

const note = ref('Синтетический стенд DT05 (поиск, вкладки, восстановление и доступность)');
const searchResults = ref<SearchHitItem[]>([]);

function handleSearch(_query: string) {
  // Delegated to host IPC in full desktop shell
}

function handleOpenHit(_hit: SearchHitItem) {
  // Delegated to host IPC in full desktop shell
}
const cells = ref<number[]>([10, 20, 30]);
const sum = () => cells.value.reduce((acc, n) => acc + n, 0);

const manager = createTabManager();
const initial = manager.openTab('tab-1', 'local:doc-1', 'Локальная таблица', 1);
manager.markReady('tab-1', true, true);
initial.active = true;

const tabList = ref<TabEntry[]>(Array.from(manager.tabs.values()));
const isolatedTabs = computed(() => tabList.value.filter((t) => t.isolated));
const dirtyTabs = computed(() =>
  tabList.value.filter((t) => t.state === 'dirty' || t.state === 'saving' || t.state === 'conflict'),
);

function selectTab(tabId: string) {
  for (const t of tabList.value) {
    t.active = t.tabId === tabId;
  }
}

function handleSafePreview(tabId: string) {
  const tab = manager.tabs.get(tabId);
  if (tab) {
    tab.state = 'recovering';
    tabList.value = Array.from(manager.tabs.values());
  }
}

function handleExportDraft(tabId: string) {
  const tab = manager.tabs.get(tabId);
  if (tab) {
    tab.lastConfirmedAt = Date.now();
    tabList.value = Array.from(manager.tabs.values());
  }
}

function handleDismiss(tabId: string) {
  manager.tabs.delete(tabId);
  tabList.value = Array.from(manager.tabs.values());
}

const conflictItems = ref<DesktopConflictItem[]>([]);
const conflictRevoked = ref(false);
const conflictStaleMessage = ref<string | null>(null);

function handleConflictApply(_payload: {
  tabId: string;
  resolutions: Array<{ id: string; choice: DesktopConflictChoice; text?: string }>;
}) {
  // Delegated to host IPC commit port in full desktop shell
}

function handleConflictDefer(_tabId: string) {
  // Delegated to host IPC defer port in full desktop shell
}

function handleConflictCopy(_tabId: string) {
  // Delegated to host IPC copy port in full desktop shell
}
</script>

<template>
  <main style="font-family: system-ui, sans-serif; padding: 1.5rem">
    <h1>Vaulter Office · DT04</h1>
    <p>{{ note }}</p>

    <nav role="tablist" aria-label="Открытые вкладки">
      <button
        v-for="tab in tabList"
        :key="tab.tabId"
        type="button"
        role="tab"
        :aria-selected="tab.active"
        :tabindex="tab.active ? 0 : -1"
        @click="selectTab(tab.tabId)"
      >
        {{ tab.title }} ({{ tab.state }})
      </button>
    </nav>

    <section>
      <h2>Локальная таблица (проверка вычисления)</h2>
      <p>Значения: {{ cells.join(', ') }} — Сумма: {{ sum() }}</p>
    </section>

    <SearchPanel
      :results="searchResults"
      @search="handleSearch"
      @open="handleOpenHit"
    />

    <AccountsPanel
      :workspace-id="null"
      :account-label="null"
      :preview="null"
    />

    <RecoveryPanel
      :isolated-tabs="isolatedTabs"
      :dirty-tabs="dirtyTabs"
      @safe-preview="handleSafePreview"
      @export-draft="handleExportDraft"
      @dismiss="handleDismiss"
    />

    <ConflictsPanel
      tab-id="tab-1"
      :items="conflictItems"
      :revoked="conflictRevoked"
      :stale-message="conflictStaleMessage"
      @apply="handleConflictApply"
      @defer="handleConflictDefer"
      @save-copy="handleConflictCopy"
    />
  </main>
</template>
