import { defineStore } from 'pinia';
import { useStorage } from '@vueuse/core';

export const useHostLibrary = defineStore('hostLibrary', () => {
  const favorites = useStorage<string[]>('host-favorites', []);
  const recent = useStorage<string[]>('host-recent', []);
  const toggle = (id: string) => {
    favorites.value = favorites.value.includes(id)
      ? favorites.value.filter(item => item !== id)
      : [id, ...favorites.value];
  };
  const connected = (id: string) => {
    recent.value = [id, ...recent.value.filter(item => item !== id)].slice(0, 20);
  };
  return { favorites, recent, toggle, connected };
});
