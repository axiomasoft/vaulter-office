import { createApp } from 'vue';
import { VaulterPlugin } from '@vaulter/vue';
import { local, localTransport } from './local';
import App from './App.vue';

createApp(App).use(VaulterPlugin, { host: local.host, fetch: localTransport }).mount('#app');
