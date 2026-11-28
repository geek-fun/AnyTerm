<template>
  <div class="w-[60px] box-border h-full flex flex-col border-r border-border">
    <nav class="flex-1 h-0">
      <the-aside-icon
        v-for="item in mainNavList"
        :key="item.id"
        :popover-content="$t(`aside.${item.name}`)"
      >
        <div class="icon-item" :class="{ active: isActive(item) }" @click="navClick(item)">
          <GithubIcon v-if="item.id === 'github'" class="size-5" />
          <component :is="item.icon" v-else class="size-5" />
        </div>
      </the-aside-icon>
    </nav>
    <div>
      <the-aside-icon
        v-for="item in smallNavList"
        :key="item.id"
        :popover-content="$t(`aside.${item.name}`)"
      >
        <div class="icon-item" :class="{ active: isActive(item) }" @click="navClick(item)">
          <component :is="item.icon" class="size-5" />
        </div>
      </the-aside-icon>
    </div>
  </div>
</template>

<script setup lang="ts">
import { Terminal, Folder, KeyRound, History, CircleUser, Settings } from 'lucide-vue-next';
import { openUrl } from '@tauri-apps/plugin-opener';
import { useAppStore } from '../../store';
import theAsideIcon from './the-aside-icon.vue';
import GithubIcon from '../../components/icons/GithubIcon.vue';

const router = useRouter();
const route = useRoute();
const appStore = useAppStore();

const mainNavList = ref([
  {
    id: 'ssh',
    path: '/ssh',
    name: 'ssh',
    icon: Terminal,
    isLink: false,
  },
  {
    id: 'file',
    path: '/',
    name: 'file',
    icon: Folder,
    isLink: false,
  },
  {
    id: 'secret',
    path: '/secret',
    name: 'secret',
    icon: KeyRound,
    isLink: false,
  },
  {
    id: 'history',
    path: '/history',
    name: 'history',
    icon: History,
    isLink: false,
  },
  {
    id: 'github',
    path: '',
    name: 'github',
    icon: null,
    isLink: true,
  },
]);

const smallNavList = ref([
  {
    path: '/',
    id: 'user',
    icon: CircleUser,
    name: 'user',
    isLink: false,
  },
  {
    path: '/setting',
    id: 'setting',
    icon: Settings,
    name: 'setting',
    isLink: false,
  },
]);

interface RouteItem {
  path: string;
  id: string;
  icon: unknown;
  name: string;
  isLink: boolean;
}
const isActive = (item: RouteItem) => {
  return item.path === route.path;
};
// nav click handler method
const navClick = (item: RouteItem) => {
  if (item.isLink && item.id === 'github') {
    openUrl('https://github.com/geek-fun/AnyTerm');
  } else {
    if (route.path === item.path) {
      appStore.setConnectPannel();
    } else {
      router.push({
        path: item.path,
      });
    }
  }
};
</script>

<style scoped>
.icon-item {
  height: 40px;
  margin: 10px 0;
  display: flex;
  box-sizing: border-box;
  justify-content: center;
  align-items: center;
  color: hsl(var(--foreground));
  cursor: pointer;
  opacity: 0.4;
  transition: 0.3s;
  position: relative;
}
.icon-item.active {
  opacity: 1;
}
.icon-item.active::before {
  content: '';
  position: absolute;
  top: 0;
  bottom: 0;
  left: 0;
  width: 4px;
  background-color: hsl(var(--primary));
}
.icon-item:hover {
  opacity: 0.9;
}
</style>
