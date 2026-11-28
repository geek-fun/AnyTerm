<template>
  <div class="h-full w-full flex flex-col">
    <div class="flex items-center gap-1 border-b border-border bg-card px-2">
      <div
        v-for="panel in panelsRef"
        :key="panel.id"
        class="group flex items-center gap-1.5 rounded-t-md border border-b-0 px-3 py-1.5 text-sm cursor-pointer select-none"
        :class="
          panel.name === currentPanelName
            ? 'border-border bg-background text-primary-text font-medium'
            : 'border-transparent text-muted-foreground hover:text-foreground'
        "
        @click="currentPanelName = panel.name"
      >
        <span class="max-w-40 truncate">{{ panel.name }}</span>
        <X
          v-if="panelsRef.length > 1 && panel.name !== 'home'"
          class="size-3.5 opacity-50 hover:opacity-100"
          @click.stop="handleClose(panel.name)"
        />
      </div>
      <button
        v-if="panelsRef.length < 10"
        class="flex-center size-6 rounded-sm text-muted-foreground hover:bg-accent hover:text-foreground"
        @click="handleAdd"
      >
        <Plus class="size-4" />
      </button>
    </div>
    <div class="flex-1 min-h-0">
      <div
        v-for="panel in panelsRef"
        v-show="panel.name === currentPanelName"
        :key="panel.id"
        class="h-full w-full"
      >
        <ssh-terminal v-if="panel.terminal" :connect-ref="panel.terminal" />
        <ssh-list
          v-else
          class="ssh-list"
          @edit-connect="editSshHandler"
          @establish-connect="event => establishSshHandler(event, panel)"
        />
      </div>
    </div>
  </div>
  <ssh-float-menu @add-ssh="addSsh" />
  <ssh-modal ref="sshModalRef" />
</template>

<script setup lang="ts">
import { Plus, X } from 'lucide-vue-next';
import sshModal from './components/ssh-dialog.vue';
import sshList from './components/ssh-list.vue';
import sshTerminal from './components/ssh-terminal.vue';
import SshFloatMenu from './components/ssh-float-menu.vue';
import { Connection } from '../../store';
type Panel = {
  id: number;
  name: string;
  terminal?: Connection;
};
// DOM
const sshModalRef = ref();

const panelsRef = ref<Array<Panel>>([{ id: 0, name: 'home' }]);

const addSsh = () => sshModalRef.value.showMedal();
const editSshHandler = (row: Connection) => {
  sshModalRef.value.showMedal(row);
};
const establishSshHandler = (row: Connection, panel: Panel) => {
  const exists = panelsRef.value.filter(p => p.terminal?.id === row.id);
  const panelIndex = panelsRef.value.findIndex(({ id }) => id === panel.id);
  const panelName = !exists.length ? row.name : `${row.name}-${exists.length}`;

  if (panel.id === 0) {
    panelsRef.value.push({ id: panelsRef.value.length + 1, name: panelName, terminal: row });
  } else {
    panelsRef.value[panelIndex] = { id: panel.id, name: panelName, terminal: row };
  }

  currentPanelName.value = panelName;
};

const currentPanelName = ref('home');

const handleAdd = () => {
  const exists = panelsRef.value.filter(panel => panel.name.startsWith('SSH List'));
  const name = !exists.length ? 'SSH List' : `SSH List-${exists.length}`;

  panelsRef.value.push({ id: panelsRef.value.length, name });
  currentPanelName.value = name;
};

const handleClose = (name: string) => {
  const { value: panels } = panelsRef;
  const nameIndex = panels.findIndex(({ name: panelName }) => panelName === name);
  if (!~nameIndex) return;
  panels.splice(nameIndex, 1);
  if (name === currentPanelName.value) {
    currentPanelName.value = panels[Math.min(nameIndex, panels.length - 1)].name;
  }
};
</script>
