<script setup lang="ts">
import { Eye, Layers, X } from 'lucide-vue-next';
import { useElementSize } from '@vueuse/core';
import { Input } from '@/components/ui/input';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import {
  Dialog,
  DialogContent,
  DialogTitle,
  DialogHeader,
  DialogDescription,
  DialogFooter,
} from '@/components/ui/dialog';
import { useAppStore, useSessionStore } from '@/store';
import { useLang } from '@/lang';
import { useLiquidIndicator } from '@/composables';
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { shortcutActionKey, shortcutLabel } from '@/common/terminalShortcuts';
import { useWorkspaceTabs } from './workspaceTabs';
import NewSessionMenu from './new-session-menu.vue';
import SessionIcon from './session-icon.vue';

const sessionStore = useSessionStore();
const app = useAppStore();
const { t } = useLang();
const route = useRoute();
const phone = usePhoneLayout();
const { tabViews, selectPane, requestCloseTab, closing, disconnectConfirm, confirmDisconnect } =
  useWorkspaceTabs();
const selectedId = computed(() =>
  route.name === 'Terminal' ? sessionStore.activeTab?.id : undefined,
);
const current = computed(() => tabViews.value.find(tab => tab.id === selectedId.value));
const closeHint = computed(() =>
  [t(shortcutActionKey('close-tab')), shortcutLabel(app.shortcutBindings['close-tab'])]
    .filter(Boolean)
    .join(' · '),
);
const picker = ref(false);
const search = ref('');
const searchable = computed(() => tabViews.value.length > 4);
watch(picker, open => {
  if (!open) search.value = '';
});
const matchingTabs = computed(() => {
  const term = search.value.trim().toLocaleLowerCase();
  if (!term || !searchable.value) return tabViews.value;
  return tabViews.value.filter(tab =>
    [tab.name, tab.icon === 'files' ? 'SFTP' : tab.icon, tab.number, tab.address]
      .join(' ')
      .toLocaleLowerCase()
      .includes(term),
  );
});
let closeOpener: HTMLElement | undefined;
const closeFromBar = async (id: string, opener: EventTarget | null) => {
  const button =
    opener instanceof HTMLElement ? opener : document.getElementById('workspace-switcher');
  await requestCloseTab(id);
  if (disconnectConfirm.value?.id === id) closeOpener = button ?? undefined;
};
const acceptClose = () => {
  closeOpener = undefined;
  void confirmDisconnect();
};
const afterConfirmation = (event: Event) => {
  const opener = closeOpener;
  closeOpener = undefined;
  if (!opener?.isConnected) return;
  event.preventDefault();
  opener.focus();
};
let action: (() => void) | undefined;
const choose = (next: () => void) => {
  action = next;
  picker.value = false;
};
const afterPicker = (event: Event) => {
  if (!action) return;
  event.preventDefault();
  const next = action;
  action = undefined;
  next();
};
const sessionTabsRef = ref<HTMLElement | null>(null);
const { width } = useElementSize(sessionTabsRef);
const overflow = ref(false);
const tabLabels = computed(() =>
  tabViews.value.map(v => v.id + v.name + v.icon + (v.address ?? '')).join(),
);
watch(
  [
    width,
    tabLabels,
    selectedId,
    () => sessionStore.activeSession?.status,
    () => sessionStore.activeSession?.kind,
  ],
  async () => {
    await nextTick();
    const strip = sessionTabsRef.value;
    overflow.value = !!strip && strip.scrollWidth > strip.clientWidth + 1;
    strip
      ?.querySelector('.session-tab[data-active="true"]')
      ?.scrollIntoView({ inline: 'nearest', block: 'nearest' });
  },
  { flush: 'post', immediate: true },
);
const { visible: tabIndicatorVisible, indicatorStyle: tabIndicatorStyle } = useLiquidIndicator({
  containerRef: sessionTabsRef,
  scrollRef: sessionTabsRef,
  getActiveElement: () =>
    sessionTabsRef.value?.querySelector<HTMLElement>('.session-tab[data-active="true"]') ?? null,
  watchSources: [selectedId, width, tabLabels],
  copyBorderRadius: true,
});
</script>
<template>
  <div class="session-bar" :class="{ 'phone-bar': phone }">
    <div
      v-if="!phone && selectedId && tabViews.length"
      ref="sessionTabsRef"
      class="session-tabs relative isolate"
      :class="{ 'session-tabs--liquid-ready': tabIndicatorVisible }"
      role="group"
      :aria-label="$t('sessions.tabs')"
    >
      <span
        v-show="tabIndicatorVisible"
        aria-hidden="true"
        class="session-tab-liquid-pill pointer-events-none absolute left-0 top-0 z-0"
        :style="{ ...tabIndicatorStyle, transformOrigin: 'center bottom' }"
      />
      <div
        v-for="tab in tabViews"
        :key="tab.id"
        class="session-tab"
        :data-active="selectedId === tab.id"
      >
        <button
          :id="tab.buttonId"
          type="button"
          :aria-pressed="selectedId === tab.id"
          :aria-label="tab.ariaLabel"
          :title="
            tab.desktop
              ? [tab.icon.toUpperCase(), tab.name, tab.address].filter(Boolean).join(' · ')
              : (tab.ariaLabel ?? tab.name)
          "
          class="session-tab-select ui-pressable"
          :data-session-kind="tab.icon"
          @click="selectPane(tab.focusedId)"
        >
          <SessionIcon :kind="tab.icon" />
          <span class="truncate">{{ tab.name }}</span>
          <small v-if="tab.number" class="tab-number">{{ tab.number }}</small>
          <Eye
            v-if="
              tab.desktop?.status === 'connected' && tab.desktop.viewOnly && selectedId !== tab.id
            "
            :size="13"
            role="img"
            :aria-label="$t('desktop.viewOnly')"
          />
        </button>
        <div v-if="tab.desktop" :id="'desktop-mode-tab-' + tab.desktop.id" class="desktop-mode" />
        <button
          type="button"
          class="session-tab-close ui-pressable"
          :disabled="closing.has(tab.id)"
          :aria-busy="closing.has(tab.id)"
          :aria-label="tab.closeLabel"
          :title="selectedId === tab.id ? closeHint : undefined"
          @click="closeFromBar(tab.id, $event.currentTarget)"
        >
          <X :size="13" aria-hidden="true" />
        </button>
      </div>
    </div>

    <Popover v-if="tabViews.length && (phone || !selectedId || overflow)" v-model:open="picker">
      <PopoverTrigger as-child>
        <Button
          id="workspace-switcher"
          type="button"
          variant="ghost"
          size="sm"
          class="workspace-switcher"
          :class="{ 'phone-current': phone && current }"
          :aria-label="$t('sessions.switchTabs', { count: tabViews.length })"
          :title="$t('sessions.tabs')"
        >
          <span v-if="phone && current" class="truncate">{{ current.name }}</span>
          <small v-if="phone && current?.number" class="tab-number">{{ current.number }}</small>
          <Layers :size="15" aria-hidden="true" /><span class="text-xs tabular-nums">{{
            tabViews.length
          }}</span>
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="start"
        class="tab-picker max-h-96 overflow-y-auto p-1.5"
        :aria-label="$t('sessions.tabs')"
        @close-auto-focus="afterPicker"
      >
        <h2 class="px-2 py-1.5 text-xs font-medium text-muted-foreground">
          {{ $t('sessions.tabs') }}
        </h2>
        <Input
          v-if="searchable"
          v-model="search"
          type="search"
          :aria-label="$t('sessions.searchTabs')"
          :placeholder="$t('sessions.searchTabs')"
        />
        <p v-if="!matchingTabs.length" class="p-2 text-xs text-muted-foreground" role="status">
          {{ $t('sessions.noTabsFound') }}
        </p>
        <div
          v-for="tab in matchingTabs"
          :key="tab.id"
          class="picker-row"
          :data-current="tab.id === selectedId"
        >
          <button
            type="button"
            class="picker-select ui-pressable"
            :aria-pressed="tab.id === selectedId"
            @click="choose(() => selectPane(tab.focusedId))"
          >
            <SessionIcon :kind="tab.icon" />
            <span class="truncate">{{ tab.name }}</span>
            <small v-if="tab.number" class="tab-number">{{ tab.number }}</small>
            <span class="text-xs text-muted-foreground">{{
              tab.icon === 'files'
                ? 'SFTP'
                : tab.icon === 'local'
                  ? $t('localTerminal.title')
                  : tab.icon.toUpperCase()
            }}</span>
            <Eye v-if="tab.desktop?.viewOnly" :size="14" :aria-label="$t('desktop.viewOnly')" />
          </button>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            :aria-label="tab.closeLabel"
            :disabled="closing.has(tab.id)"
            @click="choose(() => closeFromBar(tab.id, null))"
            ><X :size="14" aria-hidden="true"
          /></Button>
        </div>
      </PopoverContent>
    </Popover>
    <Button
      v-if="phone && current"
      variant="ghost"
      type="button"
      size="icon-sm"
      class="shrink-0"
      :disabled="closing.has(current.id)"
      :aria-label="current.closeLabel"
      @click="closeFromBar(current.id, $event.currentTarget)"
      ><X :size="15" aria-hidden="true"
    /></Button>
    <NewSessionMenu />
  </div>
  <Dialog :open="!!disconnectConfirm" @update:open="open => !open && (disconnectConfirm = null)">
    <DialogContent @close-auto-focus="afterConfirmation">
      <DialogHeader>
        <DialogTitle>{{ $t('sessions.disconnectDependentsTitle') }}</DialogTitle>
        <DialogDescription>
          {{ $t('sessions.disconnectDependentsBody', { target: disconnectConfirm?.targetLabel }) }}
        </DialogDescription>
      </DialogHeader>
      <ul v-if="disconnectConfirm" class="grid gap-1 text-sm list-disc ps-5">
        <li v-if="disconnectConfirm.desktops">
          {{ $t('sessions.dependentDesktopsCount', { count: disconnectConfirm.desktops }) }}
        </li>
        <li v-if="disconnectConfirm.forwards">
          {{ $t('sessions.dependentForwardsCount', { count: disconnectConfirm.forwards }) }}
        </li>
        <li v-if="disconnectConfirm.files">
          {{ $t('sessions.dependentFilesCount', { count: disconnectConfirm.files }) }}
        </li>
        <li v-if="disconnectConfirm.mcpShared">
          {{ $t('sessions.dependentMcpShared') }}
        </li>
      </ul>
      <DialogFooter>
        <Button type="button" variant="outline" @click="disconnectConfirm = null">
          {{ $t('dialogOps.cancel') }}
        </Button>
        <Button type="button" variant="destructive" @click="acceptClose">
          {{ $t('sessions.disconnect') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
<style scoped>
.desktop-mode {
  flex: none;
}
.session-tab-select {
  display: flex;
  align-items: center;
  gap: 5px;
}
.session-tab-select > svg {
  flex: none;
}

.session-bar {
  display: flex;
  min-width: 0;
  height: 100%;
  align-items: center;
  gap: 4px;
}

.session-tabs {
  display: flex;
  min-width: 0;
  align-self: stretch;
  align-items: center;
  gap: 3px;
  overflow-x: auto;
  scrollbar-width: none;
  overscroll-behavior-x: contain;
}

.session-tab {
  flex: 0 1 auto;
  /* A percentage minimum is ignored when sizing the strip around short labels. */
  min-width: 116px;
  max-width: 100%;
  position: relative;
  z-index: 1;
  display: flex;
  align-items: center;
  border: var(--workspace-divider-width) solid transparent;
  border-bottom: 0;
  border-radius: 5px;
  color: hsl(var(--muted-foreground));
  font-weight: 500;
}

.tab-number {
  color: hsl(var(--muted-foreground));
  font-size: 10px;
  font-weight: 600;
  flex: none;
}
.session-tab:hover:not([data-active='true']) {
  background: var(--list-hover-bg);
  color: hsl(var(--foreground));
}

/* The selected tab covers the bar divider and opens onto the workspace below. */
.session-tab-liquid-pill,
.session-tab[data-active='true'] {
  border: var(--workspace-divider-width) solid var(--workspace-divider);
  border-bottom: 0;
  border-radius: var(--radius) var(--radius) 0 0;
  background: hsl(var(--background));
}

.session-tab[data-active='true'] {
  align-self: stretch;
  margin-top: 4px;
  padding-bottom: 4px;
  color: hsl(var(--foreground));
}

.session-tabs--liquid-ready .session-tab[data-active='true'] {
  background: transparent;
  border-color: transparent;
}

@media (prefers-reduced-motion: no-preference) {
  .session-tab,
  .session-tab-close {
    transition:
      background-color var(--motion-fast, 150ms) var(--motion-ease-out, ease-out),
      color var(--motion-fast, 150ms) var(--motion-ease-out, ease-out);
  }
}

.session-tab-select {
  min-width: 0;
  max-width: 190px;
  overflow: hidden;
  padding: 4px 7px;
  font-size: 13px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.session-tab-close {
  display: grid;
  flex: none;
  inline-size: 22px;
  block-size: 22px;
  place-items: center;
  margin-inline-end: 2px;
  border-radius: 4px;
}

.session-tab-close:hover {
  background: hsl(var(--border));
}

.workspace-switcher {
  flex: none;
  gap: 4px;
  height: 28px;
  padding-inline: 6px;
  color: hsl(var(--muted-foreground));
}
.workspace-switcher.phone-current {
  flex: 1 1 auto;
  min-width: 0;
  justify-content: start;
  color: hsl(var(--foreground));
  background: var(--tabs-pill-bg);
}
.phone-current .truncate {
  flex: 1;
  text-align: start;
}
.picker-row,
.picker-select {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 6px;
  border-radius: 6px;
}
.picker-row[data-current='true'] {
  background: var(--list-active-bg);
}
.picker-select {
  flex: 1;
  padding: 7px 8px;
  text-align: start;
  font-size: 13px;
}
.picker-select :deep(svg) {
  flex: none;
}
.picker-select .truncate {
  flex: 1;
}
.picker-select:hover {
  background: var(--list-hover-bg);
}
.tab-picker[data-mobile-surface] button {
  min-height: 44px;
  min-width: 44px;
}

@container main-bar (max-width: 495px) {
  .session-tab {
    min-width: min(116px, 100%);
  }
}
@container main-bar (max-width: 346px) {
  .phone-current .truncate {
    display: none;
  }
  .workspace-switcher.phone-current {
    justify-content: center;
  }
}
</style>
