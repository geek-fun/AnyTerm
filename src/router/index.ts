import { createMemoryHistory, createRouter } from 'vue-router';

export default createRouter({
  history: createMemoryHistory(),
  routes: [
    {
      path: '/',
      component: () => import('../layout/index.vue'),
      children: [
        { path: '', name: 'Home', component: () => import('../views/home/index.vue') },
        {
          path: 'terminal',
          alias: '/ssh',
          name: 'Terminal',
          component: () => import('../views/ssh/index.vue'),
        },
        {
          path: 'monitoring',
          name: 'Monitoring',
          component: () => import('../views/monitoring/index.vue'),
        },
        { path: 'agents', name: 'Agents', component: () => import('../views/agents/index.vue') },
        {
          path: 'settings',
          alias: '/setting',
          name: 'Settings',
          component: () => import('../views/setting/index.vue'),
        },
        { path: 'secret', redirect: { name: 'Home' } },
        { path: 'history', redirect: { name: 'Home' } },
      ],
    },
  ],
});
