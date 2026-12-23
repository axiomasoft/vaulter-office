<script setup lang="ts">
export interface CloudWorkspacePreview {
  mode: 'empty' | 'upload' | 'attach';
  direction: 'none' | 'local_to_cloud' | 'cloud_to_local_ref';
  fileCount: number;
  totalBytes: number;
  conflicts: string[];
}

defineProps<{
  workspaceId: string | null;
  accountLabel: string | null;
  preview: CloudWorkspacePreview | null;
}>();

const emit = defineEmits<{
  (e: 'select-mode', mode: 'empty' | 'upload' | 'attach'): void;
  (e: 'disconnect'): void;
}>();
</script>

<template>
  <section aria-label="Облачное пространство">
    <h2>Облачное пространство</h2>
    <p v-if="accountLabel">
      Аккаунт: {{ accountLabel }} (пространство: {{ workspaceId ?? 'не подключено' }})
    </p>
    <p v-else>Локальный профиль работает автономно.</p>

    <div role="group" aria-label="Выбор режима подключения">
      <button type="button" @click="emit('select-mode', 'empty')">Пустой диск</button>
      <button type="button" @click="emit('select-mode', 'upload')">Загрузить папку</button>
      <button type="button" @click="emit('select-mode', 'attach')">Подключить существующий</button>
      <button v-if="workspaceId" type="button" @click="emit('disconnect')">Отключить устройство</button>
    </div>

    <div v-if="preview">
      <p>
        Направление: {{ preview.direction }} · Файлов: {{ preview.fileCount }} · Объём:
        {{ preview.totalBytes }} байт
      </p>
      <p v-if="preview.conflicts.length > 0">
        Конфликты имён: {{ preview.conflicts.join(', ') }}
      </p>
    </div>
  </section>
</template>
