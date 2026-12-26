import { useSessionStore } from '@/store/sessionStore';
import { createMemoryHistory, createRouter } from 'vue-router';

export default createRouter({
  history: createMemoryHistory(),
  routes: [
    {
      path: '/desktop-window',
      name: 'DesktopWindow',
      meta: { titleKey: 'desktop.open' },
      component: () => import('../views/desktop-window/index.vue'),
    },
    {
      path: '/',
      component: () => import('../layout/index.vue'),
      children: [
        {
          path: '',
          name: 'Home',
          meta: { titleKey: 'navigation.home' },
          component: () => import('../views/home/index.vue'),
        },
        {
          path: 'terminal',
          alias: '/ssh',
          name: 'Terminal',
          beforeEnter: () => useSessionStore().tabs.length > 0 || { name: 'Home' },
          component: () => import('../views/ssh/index.vue'),
        },
        {
          path: 'monitoring',
          name: 'Monitoring',
          meta: { titleKey: 'navigation.monitoring' },
          component: () => import('../views/monitoring/index.vue'),
        },
        {
          path: 'agents',
          name: 'Agents',
          meta: { titleKey: 'navigation.agents' },
          component: () => import('../views/agents/index.vue'),
        },
        {
          path: 'settings',
          alias: '/setting',
          name: 'Settings',
          meta: { titleKey: 'navigation.settings' },
          component: () => import('../views/setting/index.vue'),
        },
        { path: 'secret', redirect: { name: 'Home' } },
        { path: 'history', redirect: { name: 'Home' } },
      ],
    },
  ],
});
