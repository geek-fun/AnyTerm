import { createApp } from 'vue';
import App from './App.vue';
import router from './router';
import store from './store';
import { lang } from './lang';
import 'virtual:uno.css';
import './assets/styles/index.css';

const app = createApp(App);

app.use(router);
app.use(store);
app.use(lang);

app.mount('#app');
