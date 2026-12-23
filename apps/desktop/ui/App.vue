<script setup lang="ts">
import { ref } from 'vue';

const note = ref('Синтетический стенд DT01 (только локальные ресурсы, запись отключена)');
const cells = ref<number[]>([10, 20, 30]);
const sum = () => cells.value.reduce((acc, n) => acc + n, 0);
</script>

<template>
  <main style="font-family: system-ui, sans-serif; padding: 1.5rem">
    <h1>Vaulter Office · DT01</h1>
    <p>{{ note }}</p>
    <section>
      <h2>Локальная таблица (проверка вычисления)</h2>
      <p>Значения: {{ cells.join(', ') }} — Сумма: {{ sum() }}</p>
    </section>
  </main>
</template>
