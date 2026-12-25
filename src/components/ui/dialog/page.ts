import { computed, ref, type ComputedRef, type InjectionKey } from 'vue';

export const pageBarKey: InjectionKey<ComputedRef<string | undefined>> = Symbol('page-bar');

// Radix reserves portal positions before the corresponding pages open. Keep the
// most recently opened page above its parents and below sheets and alerts (50).
const pages = ref<string[]>([]);
export const usePageLayer = (id: string) => ({
  enter: () => pages.value.push(id),
  exit: () => {
    pages.value = pages.value.filter(page => page !== id);
  },
  zIndex: computed(() => 50 - pages.value.length + pages.value.indexOf(id)),
});
