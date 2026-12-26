import { createApp } from 'vue';
import App from './App.vue';
import router from './router';
import store from './store';
import { lang } from './lang';
import 'virtual:uno.css';
import './assets/styles/index.css';

import { touchTerminal } from '@/composables/usePlatform';
import './assets/styles/mobile.css';

if (touchTerminal) document.documentElement.dataset.mobile = 'true';

const app = createApp(App);

app.use(router);
app.use(store);
app.use(lang);

if (
  typeof window !== 'undefined' &&
  (window.location.pathname.endsWith('/desktop-window') ||
    window.location.hash.startsWith('#/desktop-window'))
) {
  void router.replace('/desktop-window' + window.location.search);
}

app.mount('#app');
