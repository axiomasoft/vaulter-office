<script setup lang="ts">
import { ref } from 'vue';

export interface SearchHitItem {
  workspace: string;
  resource: string;
  title: string;
  nameOnly: boolean;
  snippet?: string;
  coordinate?: { kind: string; locator: string };
}

defineProps<{
  results: SearchHitItem[];
}>();

const emit = defineEmits<{
  (e: 'search', query: string): void;
  (e: 'open', hit: SearchHitItem): void;
}>();

const query = ref('');

function onSubmit() {
  emit('search', query.value);
}
</script>

<template>
  <section aria-label="Локальный поиск по документам">
    <h2>Поиск</h2>
    <form @submit.prevent="onSubmit">
      <input
        v-model="query"
        type="search"
        placeholder="Название, номер акта или текст"
        aria-label="Запрос поиска"
      />
      <button type="submit">Найти</button>
    </form>

    <ul v-if="results.length">
      <li v-for="hit in results" :key="`${hit.workspace}:${hit.resource}`">
        <button type="button" @click="emit('open', hit)">
          {{ hit.title }}
          <span v-if="hit.nameOnly">(только имя)</span>
        </button>
        <p v-if="hit.snippet">
          {{ hit.snippet }}
          <span v-if="hit.coordinate">
            [{{ hit.coordinate.kind }}: {{ hit.coordinate.locator }}]
          </span>
        </p>
      </li>
    </ul>
  </section>
</template>
