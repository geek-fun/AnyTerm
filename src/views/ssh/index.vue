<template>
  <section class="terminal-page">
    <Teleport v-if="isPageActive" to="#app-main-bar-actions" defer>
      <div class="terminal-bar-actions flex items-center justify-end gap-1">
        <DropdownMenu v-if="compactTools && activeSshSession && !activeWorkspaceId">
          <DropdownMenuTrigger as-child>
            <Button
              id="terminal-forwarding"
              type="button"
              variant="ghost"
              size="icon-sm"
              :aria-label="$t('home.sessionTools')"
              ><Ellipsis :size="19"
            /></Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" @close-auto-focus.prevent>
            <DropdownMenuItem
              :disabled="activeSshSession.status !== 'connected' || openingFiles"
              @select="openFiles()"
              >{{ $t('files.open') }}</DropdownMenuItem
            >
            <DropdownMenuItem
              :disabled="!monitorVisible && activeSshSession.status !== 'connected'"
              @select="toggleMonitor"
              >{{ $t('monitoring.monitorHost') }}</DropdownMenuItem
            >
            <DropdownMenuItem
              @select="
                forwarding?.open(
                  activeSshSession.connection,
                  'terminal-forwarding',
                  activeSshSession.id,
                )
              "
              >{{ $t('forwarding.title') }}</DropdownMenuItem
            >
            <DropdownMenuSeparator />
            <DropdownMenuItem @select="copyTerminal">{{
              $t('terminalShortcuts.copy')
            }}</DropdownMenuItem>
            <DropdownMenuItem @select="pasteTerminal(activeId)">{{
              $t('terminalShortcuts.paste')
            }}</DropdownMenuItem>
            <DropdownMenuItem @select="showShortcuts?.()">{{
              $t('terminalExperience.shortcuts')
            }}</DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        <template v-if="!compactTools">
          <Tooltip v-if="activeSshSession && !activeWorkspaceId">
            <TooltipTrigger as-child>
              <Button
                id="terminal-forwarding"
                type="button"
                size="icon-sm"
                variant="ghost"
                class="h-7 w-7 text-muted-foreground hover:text-foreground"
                :aria-label="$t('forwarding.title')"
                @click="
                  forwarding?.open(
                    activeSshSession.connection,
                    'terminal-forwarding',
                    activeSshSession.id,
                  )
                "
              >
                <ArrowLeftRight :size="15" aria-hidden="true" />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="bottom">{{ $t('forwarding.title') }}</TooltipContent>
          </Tooltip>
          <Tooltip v-if="activeSshSession && !activeWorkspaceId">
            <TooltipTrigger as-child>
              <Button
                id="terminal-monitor-toggle"
                type="button"
                size="icon-sm"
                variant="ghost"
                class="terminal-monitor-trigger h-7 w-7 text-muted-foreground hover:text-foreground"
                :aria-label="$t('monitoring.monitorHost')"
                :aria-expanded="monitorVisible"
                :aria-controls="monitorVisible ? 'terminal-monitor' : undefined"
                :disabled="!monitorVisible && activeSshSession.status !== 'connected'"
                @click="toggleMonitor"
              >
                <Activity :size="15" aria-hidden="true" />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="bottom">{{ $t('monitoring.monitorHost') }}</TooltipContent>
          </Tooltip>
          <Tooltip v-if="activeSshSession && !activeWorkspaceId">
            <TooltipTrigger as-child>
              <Button
                type="button"
                size="icon-sm"
                variant="ghost"
                class="h-7 w-7 text-muted-foreground hover:text-foreground"
                :aria-label="$t('files.open')"
                :disabled="activeSession?.status !== 'connected' || openingFiles"
                :pending="openingFiles"
                @click="openFiles()"
              >
                <Spinner v-if="openingFiles" size="sm" />
                <Folder v-else :size="15" aria-hidden="true" />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="bottom">{{ $t('files.open') }}</TooltipContent>
          </Tooltip>
        </template>
        <TransferPopover />
        <Tooltip v-if="activeSession && !activeWorkspaceId">
          <TooltipTrigger as-child>
            <Button
              id="terminal-assistant-toggle"
              type="button"
              size="icon-sm"
              variant="ghost"
              class="h-7 w-7 text-muted-foreground hover:text-foreground"
              :aria-label="$t('assistant.toggleDock')"
              :aria-expanded="dockOpen"
              :aria-pressed="dockOpen"
              @click="toggleDock"
            >
              <PanelRight :size="15" aria-hidden="true" />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom">{{ $t('assistant.toggleDock') }}</TooltipContent>
        </Tooltip>
        <Tooltip v-if="!compactTools">
          <TooltipTrigger as-child>
            <Button
              type="button"
              size="icon-sm"
              variant="ghost"
              class="h-7 w-7 text-muted-foreground hover:text-foreground"
              :aria-label="$t('terminalExperience.shortcuts')"
              @click="showShortcuts?.()"
            >
              <Keyboard :size="15" aria-hidden="true" />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom">{{ $t('terminalExperience.shortcuts') }}</TooltipContent>
        </Tooltip>
      </div>
    </Teleport>

    <Teleport
      v-if="isPageActive && (sessions.length || workspaceTabs.length)"
      to="#app-main-bar-leading"
      defer
    >
      <div class="session-bar">
        <div
          ref="sessionTabsRef"
          class="session-tabs relative isolate"
          :class="{ 'session-tabs--liquid-ready': tabIndicatorVisible }"
          role="group"
          :aria-label="$t('sessions.tabs')"
        >
          <span
            v-show="tabIndicatorVisible"
            aria-hidden="true"
            class="session-tab-liquid-pill pointer-events-none absolute left-0 top-0 z-0 rounded-[5px]"
            :class="{ 'session-tab-liquid-pill--moving': tabIndicatorMoving }"
            :style="tabIndicatorStyle"
          />
          <div
            v-for="tab in tabViews"
            :key="tab.id"
            class="session-tab"
            :data-active="!activeWorkspaceId && activeTab?.id === tab.id"
          >
            <button
              :id="`session-tab-${tab.id}`"
              type="button"
              :aria-pressed="!activeWorkspaceId && activeTab?.id === tab.id"
              class="session-tab-select ui-pressable"
              @click="selectPane(tab.focusedId)"
            >
              {{ tab.name }}
            </button>
            <button
              type="button"
              class="session-tab-close ui-pressable"
              :aria-label="$t('sessions.closeTab', { name: tab.name })"
              :title="
                activeTab?.id === tab.id && !activeWorkspaceId
                  ? shortcutHint('close-tab')
                  : undefined
              "
              @click="closeTab(tab.id)"
            >
              <X :size="13" aria-hidden="true" />
            </button>
          </div>
          <div
            v-for="tab in workspaceTabs"
            :key="tab.id"
            class="session-tab"
            :data-active="activeWorkspaceId === tab.id"
          >
            <button
              :id="`${tab.kind}-tab-${tab.id}`"
              type="button"
              class="session-tab-select files-tab-select ui-pressable"
              :aria-pressed="activeWorkspaceId === tab.id"
              :title="$t(`${tab.kind}.forHost`, { name: tab.name })"
              :aria-label="$t(`${tab.kind}.forHost`, { name: tab.name })"
              @click="selectWorkspace(tab.id)"
            >
              <component
                :is="tab.kind === 'files' ? Folder : Monitor"
                :size="13"
                aria-hidden="true"
              />
              <span>{{ tab.name }}</span>
            </button>
            <button
              type="button"
              class="session-tab-close ui-pressable"
              :aria-label="$t(`${tab.kind}.closeTab`, { name: tab.name })"
              :title="activeWorkspaceId === tab.id ? shortcutHint('close-tab') : undefined"
              @click="closeWorkspace(tab.id)"
            >
              <X :size="13" aria-hidden="true" />
            </button>
          </div>
        </div>
        <DropdownMenu @update:open="open => open && refreshLocalShells()">
          <DropdownMenuTrigger as-child>
            <Button
              type="button"
              size="icon-sm"
              variant="ghost"
              class="h-7 w-7 shrink-0"
              :aria-label="$t('sessions.newTab')"
            >
              <Plus :size="16" aria-hidden="true" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent
            align="end"
            class="max-h-72 w-56 overflow-auto"
            @close-auto-focus="focusAfterMenu"
          >
            <template v-if="!touchTerminal"
              ><DropdownMenuItem @select="openDesktop">
                <Monitor :size="14" aria-hidden="true" /> {{ $t('desktop.open') }}
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <LocalShellItems
                v-if="sessions.length < MAX_TERMINAL_SESSIONS"
                @launch="openLocalFromMenu" />
              <DropdownMenuSeparator
            /></template>
            <DropdownMenuItem
              v-for="host in hostStore.connections"
              :key="host.id"
              :disabled="sessions.length >= MAX_TERMINAL_SESSIONS"
              @select="openTabFromMenu(host)"
            >
              {{ host.name }}
            </DropdownMenuItem>
            <DropdownMenuItem
              v-if="!hostStore.connections.length"
              @select="router.push({ name: 'Home' })"
            >
              {{ $t('sessions.browseHosts') }}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </Teleport>

    <p v-if="filesError" class="page-notice" role="alert">{{ filesError }}</p>

    <div v-if="!sessions.length && !workspaceTabs.length" class="empty-page">
      <Terminal :size="22" aria-hidden="true" />
      <h2>{{ $t('sessions.empty') }}</h2>
      <p>{{ $t(touchTerminal ? 'sessions.mobileEmpty' : 'sessions.emptyDescription') }}</p>
      <div class="flex flex-wrap justify-center gap-2">
        <Button as-child>
          <RouterLink id="terminal-browse-hosts" :to="{ name: 'Home' }">
            {{ $t('sessions.browseHosts') }}
          </RouterLink>
        </Button>
        <Button
          v-if="!touchTerminal"
          variant="outline"
          :title="shortcutHint('new-local-terminal')"
          @click="sessionStore.openLocal(defaultLocalShell)"
        >
          {{ $t('localTerminal.title') }}
        </Button>
        <Button v-if="!touchTerminal" variant="outline" @click="openDesktop">
          <Monitor :size="15" aria-hidden="true" /> {{ $t('desktop.open') }}
        </Button>
      </div>
    </div>

    <div
      v-else
      class="terminal-columns"
      :data-single-column="!!activeWorkspaceId || !activeSession || !compactDock || !dockOpen"
    >
      <section class="terminal-session" :aria-label="$t('sessions.shell')">
        <template v-if="activeSession && !activeWorkspaceId">
          <div class="session-header">
            <strong>
              {{
                activeSession.kind === 'local'
                  ? sessionName(activeSession)
                  : activeSession.username
                    ? `${activeSession.username}@${activeSession.connection.host}`
                    : activeSession.connection.host
              }}
            </strong>
            <div class="session-actions">
              <span
                class="status"
                :data-tone="sessionStatusTone(activeSession.status)"
                role="status"
              >
                {{
                  $t(
                    activeSession.kind === 'local'
                      ? `localTerminal.status.${activeSession.status}`
                      : `sessions.status.${activeSession.status}`,
                  )
                }}
              </span>
              <Button
                v-if="canReconnect"
                type="button"
                size="sm"
                variant="outline"
                @click="reconnect"
              >
                {{ $t(reconnectLabel) }}
              </Button>
              <Button
                v-if="canReconnect && activeSshSession?.tmux"
                variant="outline"
                size="sm"
                @click="openPlain"
                >{{ $t('continuity.plain') }}</Button
              >
            </div>
            <div
              class="terminal-actions"
              role="group"
              :aria-label="$t('terminalExperience.toolbar')"
            >
              <Button
                v-if="!touchTerminal"
                type="button"
                size="icon-sm"
                variant="ghost"
                class="terminal-icon"
                :aria-label="$t('terminalInput.command')"
                :aria-pressed="!!activeTerminal?.commandMode"
                :title="
                  $t(
                    activeTerminal?.commandMode
                      ? 'terminalInput.terminal'
                      : 'terminalInput.command',
                  )
                "
                :disabled="!activeTerminal?.canSwitchMode"
                @click="activeTerminal?.toggleMode()"
              >
                <TextCursorInput :size="16" aria-hidden="true" />
              </Button>
              <Button
                id="terminal-find"
                class="terminal-icon"
                type="button"
                size="icon-sm"
                variant="ghost"
                :aria-label="$t('terminalExperience.find')"
                :title="shortcutHint('find')"
                :aria-expanded="searchOpen"
                aria-controls="terminal-search-bar"
                @click="toggleSearch"
              >
                <Search :size="16" aria-hidden="true" />
              </Button>
              <SessionActivity
                v-if="activeSshSession && activeTerminal"
                :key="activeSshSession.id"
                :session="activeSshSession"
                :pane="activeTerminal"
                @ask-ai="text => askAiFromSelection(activeId, text, t('continuity.analysis'))"
                @plain="openPlain"
              />
              <CommandLibrary
                ref="library"
                :can-insert="activeSession.status === 'connected'"
                :insert-command="insertCommand"
              />
              <Button
                type="button"
                size="icon-sm"
                variant="ghost"
                :aria-label="$t(recordingLabel)"
                :title="$t(recordingLabel)"
                :aria-pressed="!!activeTerminal?.recordingPath"
                :disabled="
                  activeSession.status !== 'connected' || !!activeTerminal?.recordingPending
                "
                :pending="!!activeTerminal?.recordingPending"
                class="terminal-icon"
                @click="activeTerminal?.toggleRecording()"
              >
                <Spinner v-if="activeTerminal?.recordingPending" size="sm" />
                <component
                  :is="activeTerminal?.recordingPath ? Square : Circle"
                  v-else
                  :size="16"
                  aria-hidden="true"
                />
              </Button>
              <span v-if="activeTerminal?.recordingPending" class="sr-only" role="status">
                {{ $t('common.loading') }}
              </span>
              <DropdownMenu v-if="activeSshSession">
                <DropdownMenuTrigger as-child>
                  <Button
                    type="button"
                    size="icon-sm"
                    variant="ghost"
                    class="terminal-icon"
                    :aria-label="$t('files.terminalTransfer')"
                    :title="$t('files.terminalTransfer')"
                    :disabled="
                      activeSession.status !== 'connected' || !!activeTerminal?.transferProtocol
                    "
                    ><ArrowDownUp :size="16" aria-hidden="true"
                  /></Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <p class="p-2 max-w-58 text-xs text-muted-foreground">
                    {{ $t('files.terminalHelp') }}
                  </p>
                  <DropdownMenuItem @select="activeTerminal?.startTransfer?.('xmodem', 'send')">
                    {{ $t('files.sendXmodem') }}
                  </DropdownMenuItem>
                  <DropdownMenuItem @select="activeTerminal?.startTransfer?.('xmodem', 'receive')">
                    {{ $t('files.receiveXmodem') }}
                  </DropdownMenuItem>
                  <DropdownMenuItem @select="activeTerminal?.startTransfer?.('ymodem', 'send')">
                    {{ $t('files.sendYmodem') }}
                  </DropdownMenuItem>
                  <DropdownMenuItem @select="activeTerminal?.startTransfer?.('ymodem', 'receive')">
                    {{ $t('files.receiveYmodem') }}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
              <DropdownMenu>
                <DropdownMenuTrigger as-child>
                  <Button
                    type="button"
                    size="icon-sm"
                    variant="ghost"
                    :aria-label="$t('terminalExperience.splits')"
                    :title="$t('terminalExperience.splits')"
                    :disabled="!canSplit('side') && !canSplit('below')"
                    class="terminal-icon"
                  >
                    <PanelsLeftRight :size="16" aria-hidden="true" />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end" @close-auto-focus="focusAfterMenu">
                  <DropdownMenuItem :disabled="!canSplit('side')" @select="splitFromMenu('side')">
                    <PanelsLeftRight :size="16" aria-hidden="true" />
                    {{ $t('terminalExperience.splitSide') }}
                  </DropdownMenuItem>
                  <DropdownMenuItem :disabled="!canSplit('below')" @select="splitFromMenu('below')">
                    <PanelsTopBottom :size="16" aria-hidden="true" />
                    {{ $t('terminalExperience.splitBelow') }}
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
              <Button
                v-if="hasSplits"
                type="button"
                size="sm"
                :variant="activeTab?.broadcast ? 'outline' : 'ghost'"
                :aria-pressed="!!activeTab?.broadcast"
                :disabled="!canBroadcast"
                class="broadcast-toggle"
                @click="sessionStore.toggleBroadcast()"
              >
                <Radio :size="15" aria-hidden="true" />
                {{
                  $t(
                    activeTab?.broadcast
                      ? 'terminalExperience.broadcastOn'
                      : 'terminalExperience.broadcast',
                  )
                }}
              </Button>
            </div>
          </div>
        </template>

        <div
          v-if="!activeWorkspaceId && activeTerminal?.transferProtocol"
          class="page-notice terminal-transfer-notice"
        >
          <span role="status">{{
            $t('files.terminalBusy', { protocol: activeTerminal.transferProtocol })
          }}</span>
          <Button variant="outline" size="sm" @click="activeTerminal.stopTransfer()">{{
            $t('files.terminalCancel')
          }}</Button>
        </div>
        <p
          v-else-if="!activeWorkspaceId && activeTerminal?.transferNotice"
          class="page-notice"
          role="status"
        >
          {{ activeTerminal.transferNotice }}
        </p>
        <p
          v-if="!activeWorkspaceId && activeTerminal?.recordingPath"
          class="page-notice recording-notice"
          role="status"
        >
          <span class="recording-dot" aria-hidden="true"></span>
          {{ $t('terminalExperience.recordingTo', { path: activeTerminal.recordingPath }) }}
        </p>
        <p
          v-if="!activeWorkspaceId && activeTerminal?.recordingError"
          class="page-notice"
          role="alert"
        >
          {{ $t(activeTerminal.recordingError) }}
        </p>
        <p
          v-if="!activeWorkspaceId && activeSession?.routeSkipped"
          class="page-notice"
          role="status"
        >
          {{ $t('sshRoute.skipped') }}
        </p>
        <p v-if="!activeWorkspaceId && activeSession?.error" class="page-notice" role="alert">
          {{ activeSession.error }}
        </p>

        <div v-show="!activeWorkspaceId" class="terminal-workspace" :data-monitor="monitorVisible">
          <div ref="terminalBody" class="terminal-body">
            <div class="terminal-grid" :style="gridMinimum">
              <section
                v-for="pane in panes"
                v-show="pane.session.tabId === activeTab?.id"
                :key="pane.session.id"
                class="terminal-pane"
                :data-focused="pane.session.id === activeId"
                :data-split="pane.split"
                :aria-label="
                  pane.split ? $t('terminalExperience.pane', { number: pane.number }) : undefined
                "
                :style="pane.style"
              >
                <div v-if="pane.split" class="pane-header">
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    :aria-pressed="pane.session.id === activeId"
                    @click="selectPane(pane.session.id)"
                  >
                    {{ $t('terminalExperience.pane', { number: pane.number }) }}
                  </Button>
                  <span
                    v-if="terminalFor(pane.session.id)?.recordingPath"
                    class="recording-dot"
                    role="img"
                    :title="$t('terminalExperience.recording')"
                    :aria-label="$t('terminalExperience.recording')"
                  ></span>
                  <Button
                    type="button"
                    size="icon-sm"
                    variant="ghost"
                    :aria-label="$t('terminalExperience.closePane', { number: pane.number })"
                    @click="closePane(pane.session.id)"
                  >
                    <X :size="14" aria-hidden="true" />
                  </Button>
                </div>
                <div class="pane-viewport">
                  <p
                    v-if="clipboardError?.id === pane.session.id"
                    class="clipboard-error"
                    role="alert"
                  >
                    {{ $t(clipboardError.message) }}
                  </p>
                  <TerminalPaneView
                    :ref="element => registerTerminal(pane.session.id, element)"
                    :session="pane.session"
                    :target="
                      [
                        sessionName(pane.session),
                        pane.split && $t('terminalExperience.pane', { number: pane.number }),
                      ]
                        .filter(Boolean)
                        .join(' · ')
                    "
                    :active="
                      !activeWorkspaceId &&
                      route.name === 'Terminal' &&
                      pane.session.tabId === activeTab?.id
                    "
                    :focused="
                      !activeWorkspaceId &&
                      route.name === 'Terminal' &&
                      pane.session.id === activeId
                    "
                    @focus="sessionStore.activate(pane.session.id)"
                    @paste="text => pasteTerminal(pane.session.id, text)"
                    @broadcast="data => broadcast(pane.session.id, data)"
                    @ask-ai="text => askAiFromSelection(pane.session.id, text)"
                    @open-file="path => openPath(pane.session.id, path)"
                  />
                  <Transition name="search-slide">
                    <div
                      v-if="searchOpen && pane.session.id === activeId"
                      id="terminal-search-bar"
                      class="terminal-search"
                      role="search"
                      :aria-label="$t('terminalExperience.find')"
                      @keydown.esc.prevent.stop="closeSearch()"
                    >
                      <Input
                        id="terminal-search-query"
                        v-model="searchQuery"
                        :aria-label="$t('terminalExperience.find')"
                        :placeholder="$t('terminalExperience.findPlaceholder')"
                        @keydown.enter.prevent="navigateSearch($event.shiftKey)"
                      />
                      <span class="search-match" role="status">{{ matchLabel }}</span>
                      <Button
                        type="button"
                        size="icon-sm"
                        variant="ghost"
                        :disabled="!searchQuery"
                        :aria-label="$t('terminalExperience.previousMatch')"
                        @click="navigateSearch(true)"
                      >
                        <ChevronUp :size="16" aria-hidden="true" />
                      </Button>
                      <Button
                        type="button"
                        size="icon-sm"
                        variant="ghost"
                        :disabled="!searchQuery"
                        :aria-label="$t('terminalExperience.nextMatch')"
                        @click="navigateSearch(false)"
                      >
                        <ChevronDown :size="16" aria-hidden="true" />
                      </Button>
                      <Button
                        type="button"
                        size="icon-sm"
                        variant="ghost"
                        :aria-label="$t('common.close')"
                        @click="closeSearch()"
                      >
                        <X :size="16" aria-hidden="true" />
                      </Button>
                    </div>
                  </Transition>
                </div>
              </section>
            </div>
          </div>
          <TerminalMonitor
            v-if="monitorRendered && activeSshSession?.connection.id"
            :connection-id="activeSshSession.connection.id"
            :connected="activeSshSession.status === 'connected'"
            :aria-hidden="!monitorVisible || undefined"
            :inert="!monitorVisible"
            @close="closeMonitor"
          />
        </div>
        <template v-for="tab in workspaceTabs" :key="tab.id">
          <FileBrowser
            v-if="tab.kind === 'files'"
            v-show="activeWorkspaceId === tab.id"
            :tab="tab"
            :cwd="
              app.shellSettings[tab.hostId]?.follow === false
                ? undefined
                : terminalFor(tab.sessionId)?.cwd
            "
            :requested-file="tab.requestedFile"
            :active="activeWorkspaceId === tab.id && route.name === 'Terminal'"
          />
          <RemoteDesktop
            v-else
            v-show="activeWorkspaceId === tab.id"
            :initial-session="tab.sessionId"
            :active="activeWorkspaceId === tab.id && route.name === 'Terminal'"
            @title="tab.name = $event"
          />
        </template>
      </section>

      <Teleport to="#app-right-pane" :disabled="!isPageActive || compactDock" defer>
        <aside
          v-show="isPageActive && !compactDock && !activeWorkspaceId && activeSession && dockOpen"
          class="terminal-dock terminal-dock--shell"
          :aria-label="$t('sessions.tools')"
        >
          <div
            class="dock-resize-handle"
            role="separator"
            tabindex="0"
            aria-orientation="vertical"
            :aria-label="$t('assistant.resizeDock')"
            :aria-valuemin="DOCK_MIN_WIDTH"
            :aria-valuemax="DOCK_MAX_WIDTH"
            :aria-valuenow="dockWidth"
            @pointerdown="startDockResize"
            @dblclick="resetDockWidth"
            @keydown="handleDockResizeKeydown"
          />
          <header
            class="terminal-dock-header"
            :class="{ 'terminal-dock-header--controls': rightPane?.showWindowControlsInPane.value }"
            data-tauri-drag-region
          >
            <SegmentedControl
              :model-value="activeTool"
              :options="toolOptions"
              :aria-label="$t('sessions.tools')"
              @update:model-value="tool = $event as 'assistant' | 'activity'"
            />
            <div class="flex items-center gap-1">
              <Tooltip>
                <TooltipTrigger as-child>
                  <Button
                    type="button"
                    size="icon-sm"
                    variant="ghost"
                    class="h-7 w-7 text-muted-foreground hover:text-foreground"
                    :aria-label="$t('assistant.collapseDock')"
                    @click="closeDock"
                  >
                    <X :size="14" aria-hidden="true" />
                  </Button>
                </TooltipTrigger>
                <TooltipContent side="bottom">{{ $t('assistant.collapseDock') }}</TooltipContent>
              </Tooltip>
              <WindowControls v-if="rightPane?.showWindowControlsInPane.value" />
            </div>
          </header>
          <div class="terminal-dock-body">
            <template v-if="assistantProvider">
              <TerminalAssistant
                v-for="session in sessions"
                v-show="activeTool === 'assistant' && session.id === activeId"
                :key="session.id"
                :session="session"
                :visible="
                  activeTool === 'assistant' &&
                  session.id === activeId &&
                  route.name === 'Terminal' &&
                  dockOpen
                "
                :insert-command="insertSuggestion"
              />
            </template>
            <div v-if="activeTool === 'activity'" class="terminal-dock-content">
              <p>{{ $t('agents.sessionActivityEmpty') }}</p>
              <Button as-child variant="outline" size="sm">
                <RouterLink
                  :to="{
                    name: 'Agents',
                    query: { view: 'activity' },
                  }"
                >
                  {{ $t('agents.open') }}
                </RouterLink>
              </Button>
              <Button v-if="!accountStatus?.ultimate" as-child variant="ghost" size="sm">
                <RouterLink :to="{ name: 'Settings', query: { section: 'account' } }">
                  {{ $t('account.manageAccess') }}
                </RouterLink>
              </Button>
              <Button v-else-if="!assistantProvider" as-child variant="ghost" size="sm">
                <RouterLink :to="{ name: 'Settings', query: { section: 'assistant' } }">
                  {{ $t('assistant.configure') }}
                </RouterLink>
              </Button>
            </div>
          </div>
        </aside>
      </Teleport>

      <aside
        v-if="compactDock"
        v-show="!activeWorkspaceId && activeSession && dockOpen"
        class="terminal-dock terminal-dock--compact"
        :aria-label="$t('sessions.tools')"
      >
        <div class="terminal-dock-compact-bar">
          <SegmentedControl
            :model-value="activeTool"
            :options="toolOptions"
            :aria-label="$t('sessions.tools')"
            @update:model-value="tool = $event as 'assistant' | 'activity'"
          />
          <Button
            type="button"
            size="icon-sm"
            variant="ghost"
            class="h-7 w-7 text-muted-foreground hover:text-foreground"
            :aria-label="$t('assistant.collapseDock')"
            @click="closeDock"
          >
            <X :size="14" aria-hidden="true" />
          </Button>
        </div>
        <div class="terminal-dock-body">
          <template v-if="assistantProvider">
            <TerminalAssistant
              v-for="session in sessions"
              v-show="activeTool === 'assistant' && session.id === activeId"
              :key="session.id"
              :session="session"
              :visible="
                activeTool === 'assistant' &&
                session.id === activeId &&
                route.name === 'Terminal' &&
                dockOpen
              "
              :insert-command="insertSuggestion"
            />
          </template>
          <div v-if="activeTool === 'activity'" class="terminal-dock-content">
            <p>{{ $t('agents.sessionActivityEmpty') }}</p>
            <Button as-child variant="outline" size="sm">
              <RouterLink
                :to="{
                  name: 'Agents',
                  query: { view: 'activity' },
                }"
              >
                {{ $t('agents.open') }}
              </RouterLink>
            </Button>
            <Button v-if="!accountStatus?.ultimate" as-child variant="ghost" size="sm">
              <RouterLink :to="{ name: 'Settings', query: { section: 'account' } }">
                {{ $t('account.manageAccess') }}
              </RouterLink>
            </Button>
            <Button v-else-if="!assistantProvider" as-child variant="ghost" size="sm">
              <RouterLink :to="{ name: 'Settings', query: { section: 'assistant' } }">
                {{ $t('assistant.configure') }}
              </RouterLink>
            </Button>
          </div>
        </div>
      </aside>
    </div>
    <ForwardingDialog ref="forwarding" />
    <Dialog
      :open="pasteRequest?.text !== undefined"
      @update:open="visible => !visible && cancelPaste()"
    >
      <DialogContent
        class="paste-dialog"
        :show-close="false"
        @open-auto-focus="focusPasteCancel"
        @close-auto-focus="restorePasteFocus"
      >
        <DialogHeader>
          <DialogTitle>{{ $t('terminalShortcuts.pasteTitle') }}</DialogTitle>
          <DialogDescription>
            {{ $t('terminalShortcuts.pasteDescription', { target: pasteRequest?.target }) }}
          </DialogDescription>
        </DialogHeader>
        <pre class="paste-preview" tabindex="0">{{ pasteRequest?.text }}</pre>
        <DialogFooter>
          <Button id="terminal-paste-cancel" variant="outline" @click="cancelPaste">
            {{ $t('dialogOps.cancel') }}
          </Button>
          <Button @click="confirmPaste">{{ $t('terminalShortcuts.pasteConfirm') }}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </section>
</template>

<script setup lang="ts">
import {
  Activity,
  ArrowDownUp,
  ArrowLeftRight,
  ChevronDown,
  ChevronUp,
  Circle,
  Folder,
  Keyboard,
  Monitor,
  PanelRight,
  PanelsLeftRight,
  PanelsTopBottom,
  Plus,
  Radio,
  Search,
  Square,
  Terminal,
  TextCursorInput,
  X,
} from 'lucide-vue-next';
import { storeToRefs } from 'pinia';
import { useElementSize, useMediaQuery, usePreferredReducedMotion } from '@vueuse/core';
import { WindowControls } from '@/components/layout';
import { SegmentedControl } from '@/components/ui/segmented-control';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useLiquidIndicator, useRouteActive, useShellRightPane } from '@/composables';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { ulid } from 'ulidx';
import { sftpError, type FileTab } from '@/common/sftp';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Spinner } from '@/components/ui/spinner';
import { useLang } from '@/lang';
import { loadTerminalSchemes } from '@/common/terminalPreferences';
import {
  shortcutActionKey,
  shortcutLabel,
  type TerminalShortcut,
} from '@/common/terminalShortcuts';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {
  beforeTerminalPaletteOpen,
  openTerminalShortcuts,
  terminalPaletteActions,
  type PaletteAction,
} from '@/components/terminal/paletteActions';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {
  MAX_TERMINAL_SESSIONS,
  sessionStatusTone,
  terminalPanes,
  useAppStore,
  type Connection,
  type SplitDirection,
  type TerminalSession,
  useConnectionStore,
  useSessionStore,
} from '@/store';
import LocalShellItems from '@/components/terminal/local-shell-items.vue';
import {
  defaultLocalShell,
  localShellName,
  refreshLocalShells,
  type LocalShell,
} from '@/common/localShells';
import { useMonitoringStore } from '@/store/monitoringStore';
import TerminalMonitor from '@/views/monitoring/terminal-monitor.vue';
import { toast } from 'vue-sonner';
import SessionActivity from './components/session-activity.vue';
import CommandLibrary from './components/command-library.vue';
import ForwardingDialog from './components/forwarding-dialog.vue';
import RemoteDesktop from './components/desktop/desktop.vue';
import FileBrowser from './components/file-browser.vue';
import TransferPopover from './components/transfer-popover.vue';
import { Ellipsis } from 'lucide-vue-next';
import { touchTerminal } from '@/composables/usePlatform';
import TerminalPaneView from './components/terminal-pane.vue';
import TerminalAssistant from './components/terminal-assistant.vue';
import {
  assistantProvider,
  loadAssistantProvider,
  stageTerminalSelection,
} from '@/common/assistant';
import { accountStatus, refreshAccount } from '@/common/account';

defineOptions({ name: 'TerminalView' });

const sessionStore = useSessionStore();
const hostStore = useConnectionStore();
const { sessions, tabs, activeId, activeSession, activeTab, activeWorkspaceId } =
  storeToRefs(sessionStore);
const activeSshSession = computed(() =>
  activeSession.value?.kind === 'ssh' ? activeSession.value : undefined,
);
const isPageActive = useRouteActive();
const compactTools = touchTerminal;
const compactDock = useMediaQuery('(max-width: 820px)');
const rightPane = useShellRightPane();

const DOCK_OPEN_KEY = 'anyterm.terminalDock.open';
const DOCK_WIDTH_KEY = 'anyterm.terminalDock.width';
const DOCK_MIN_WIDTH = 280;
const DOCK_MAX_WIDTH = 560;
const DOCK_DEFAULT_WIDTH = 360;

const readSavedDockOpen = () => {
  try {
    const raw = localStorage.getItem(DOCK_OPEN_KEY);
    return raw === null ? !touchTerminal : raw !== 'false';
  } catch {
    return !touchTerminal;
  }
};
const readSavedDockWidth = () => {
  try {
    const raw = Number(localStorage.getItem(DOCK_WIDTH_KEY));
    if (Number.isFinite(raw) && raw >= DOCK_MIN_WIDTH && raw <= DOCK_MAX_WIDTH) {
      return Math.round(raw);
    }
  } catch {
    // Ignore storage errors.
  }
  return DOCK_DEFAULT_WIDTH;
};

const dockOpen = ref(readSavedDockOpen());
const dockWidth = ref(readSavedDockWidth());
const resizingDock = ref(false);

const persistDockState = () => {
  try {
    localStorage.setItem(DOCK_OPEN_KEY, String(dockOpen.value));
    localStorage.setItem(DOCK_WIDTH_KEY, String(dockWidth.value));
  } catch {
    // Ignore storage quota restrictions.
  }
};

const setDockWidth = (next: number) => {
  dockWidth.value = Math.max(DOCK_MIN_WIDTH, Math.min(DOCK_MAX_WIDTH, Math.round(next)));
  persistDockState();
};

const toggleDock = () => {
  dockOpen.value = !dockOpen.value;
  persistDockState();
};

const closeDock = async () => {
  dockOpen.value = false;
  persistDockState();
  await nextTick();
  document.getElementById('terminal-assistant-toggle')?.focus();
};

const resetDockWidth = () => setDockWidth(DOCK_DEFAULT_WIDTH);

const startDockResize = (event: PointerEvent) => {
  if (event.button !== 0) return;
  event.preventDefault();
  const startX = event.clientX;
  const startWidth = dockWidth.value;
  resizingDock.value = true;
  const onMove = (moveEvent: PointerEvent) => {
    setDockWidth(startWidth + (startX - moveEvent.clientX));
  };
  const onUp = () => {
    resizingDock.value = false;
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
    window.removeEventListener('pointercancel', onUp);
  };
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
  window.addEventListener('pointercancel', onUp);
};

const handleDockResizeKeydown = (event: KeyboardEvent) => {
  const step = event.shiftKey ? 40 : 16;
  if (event.key === 'ArrowLeft') {
    event.preventDefault();
    setDockWidth(dockWidth.value + step);
  } else if (event.key === 'ArrowRight') {
    event.preventDefault();
    setDockWidth(dockWidth.value - step);
  } else if (event.key === 'Home') {
    event.preventDefault();
    setDockWidth(DOCK_MIN_WIDTH);
  } else if (event.key === 'End') {
    event.preventDefault();
    setDockWidth(DOCK_MAX_WIDTH);
  }
};

const askAiFromSelection = (sessionId: string, selectedText: string, prompt?: string) => {
  const clean = selectedText.trim();
  if (!clean) return;
  dockOpen.value = true;
  tool.value = 'assistant';
  persistDockState();
  stageTerminalSelection(sessionId, clean, prompt);
};

const showDockInRightPane = computed(
  () => !compactDock.value && !activeWorkspaceId.value && Boolean(activeSession.value),
);
const syncTerminalRightPane = () => {
  if (!rightPane || !isPageActive.value) return;
  if (!showDockInRightPane.value) {
    rightPane.resetConfig('terminal');
    return;
  }
  rightPane.setConfig({
    owner: 'terminal',
    open: dockOpen.value,
    widthCss: `min(${dockWidth.value}px, max(224px, calc(100vw - 676px)))`,
    gapPx: 4,
    trackClass: resizingDock.value
      ? 'terminal-dock-columns app-main-track--instant'
      : 'terminal-dock-columns',
  });
};
watch(
  [isPageActive, showDockInRightPane, dockOpen, dockWidth, resizingDock],
  syncTerminalRightPane,
  {
    immediate: true,
    flush: 'sync',
  },
);
onDeactivated(() => rightPane?.resetConfig('terminal'));
onBeforeUnmount(() => rightPane?.resetConfig('terminal'));
const route = useRoute();
const router = useRouter();
const { t, te } = useLang();
const app = useAppStore();
const monitoring = useMonitoringStore();
const monitorOpen = ref(false);
const monitorVisible = computed(
  () => monitorOpen.value && !!activeSshSession.value?.connection.id && !activeWorkspaceId.value,
);
const reducedMotion = usePreferredReducedMotion();
const monitorRendered = ref(false);
let closeMonitorTimer: ReturnType<typeof setTimeout> | undefined;
watch(
  monitorVisible,
  visible => {
    if (closeMonitorTimer !== undefined) {
      clearTimeout(closeMonitorTimer);
      closeMonitorTimer = undefined;
    }
    if (visible) {
      monitorRendered.value = true;
      return;
    }
    if (reducedMotion.value === 'reduce') {
      monitorRendered.value = false;
      return;
    }
    closeMonitorTimer = setTimeout(() => {
      closeMonitorTimer = undefined;
      if (!monitorVisible.value) monitorRendered.value = false;
    }, 180);
  },
  { immediate: true, flush: 'sync' },
);
onScopeDispose(() => {
  if (closeMonitorTimer !== undefined) clearTimeout(closeMonitorTimer);
});
const monitorTargets = computed(() => {
  const session = activeSshSession.value;
  return monitorVisible.value &&
    route.name === 'Terminal' &&
    monitoring.windowVisible &&
    session?.status === 'connected' &&
    session.connection.id
    ? [
        {
          connectionId: session.connection.id,
          sessionId: session.id,
          interval: monitoring.terminalInterval,
        },
      ]
    : [];
});
watch(monitorTargets, targets => monitoring.setTargets('terminal', targets), {
  immediate: true,
  flush: 'sync',
});
onScopeDispose(() => monitoring.setTargets('terminal', []));
const closeMonitor = async () => {
  monitorOpen.value = false;
  await nextTick();
  document.getElementById('terminal-monitor-toggle')?.focus();
};
const toggleMonitor = () => {
  if (monitorOpen.value) return closeMonitor();
  monitorOpen.value = true;
};

type WorkspaceTab =
  | (FileTab & { kind: 'files'; requestedFile?: { path: string } })
  | { kind: 'desktop'; id: string; name: string; sessionId: string };
const workspaceTabs = ref<WorkspaceTab[]>([]);
const workspaceButton = (id: string) => {
  const tab = workspaceTabs.value.find(entry => entry.id === id);
  return document.getElementById(`${tab?.kind}-tab-${id}`);
};
const openDesktop = async () => {
  const id = ulid();
  const session = activeSshSession.value;
  workspaceTabs.value.push({
    id,
    name: t('desktop.open'),
    kind: 'desktop',
    sessionId: session?.status === 'connected' ? session.id : '',
  });
  await selectWorkspace(id);
};
const openingFiles = ref(false);
const filesError = ref('');
const selectWorkspace = async (id: string) => {
  closeSearch(false);
  library.value?.close(true, false);
  activeWorkspaceId.value = id;
  await nextTick();
  const button = workspaceButton(id);
  button?.focus();
  button?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
};
const openPath = (id: string, path: string) => {
  if (activeId.value === id && !activeWorkspaceId.value) void openFiles(path);
};
const openFiles = async (path?: string) => {
  const session = activeSshSession.value;
  if (session?.status !== 'connected' || !session.connection.id || openingFiles.value) return;
  const existing = workspaceTabs.value.find(
    tab => tab.kind === 'files' && tab.sessionId === session.id,
  );
  if (existing && existing.kind === 'files') {
    if (path) existing.requestedFile = { path };
    await selectWorkspace(existing.id);
    return;
  }
  openingFiles.value = true;
  filesError.value = '';
  const tab = {
    id: ulid(),
    hostId: session.connection.id,
    name: session.connection.name,
    sessionId: session.id,
  };
  try {
    await invoke('sftp_attach', { tab: tab.id, sessionId: session.id });
    const active =
      activeId.value === session.id && route.name === 'Terminal' && !activeWorkspaceId.value;
    workspaceTabs.value.push({
      ...tab,
      kind: 'files',
      requestedFile: active && path ? { path } : undefined,
    });
    if (active) await selectWorkspace(tab.id);
  } catch (error) {
    filesError.value = sftpError(error, key => (te(key) ? t(key) : key));
  } finally {
    openingFiles.value = false;
  }
};
const closeWorkspace = async (id: string) => {
  const index = workspaceTabs.value.findIndex(tab => tab.id === id);
  if (index < 0) return;
  const [tab] = workspaceTabs.value.splice(index, 1);
  if (activeWorkspaceId.value === id) {
    const next = workspaceTabs.value[Math.min(index, workspaceTabs.value.length - 1)];
    if (next) await selectWorkspace(next.id);
    else {
      activeWorkspaceId.value = '';
      await restoreAfterClose(true);
    }
  }
  if (tab.kind === 'desktop') return;
  await invoke('sftp_detach', { tab: id }).catch(error => {
    filesError.value = sftpError(error, key => (te(key) ? t(key) : key));
  });
};
const showShortcuts = inject(openTerminalShortcuts);
const paletteActions = inject(terminalPaletteActions);
const beforePaletteOpen = inject(beforeTerminalPaletteOpen);
const library = useTemplateRef<InstanceType<typeof CommandLibrary>>('library');
const tool = ref<'assistant' | 'activity'>('assistant');
const sessionTools = [
  { id: 'assistant', label: 'agents.assistant' },
  { id: 'activity', label: 'agents.activity' },
] as const;
const tools = computed(() =>
  sessionTools.filter(item => item.id === 'activity' || assistantAvailable.value),
);
const toolOptions = computed(() =>
  tools.value.map(item => ({ id: item.id, label: t(item.label) })),
);
const assistantAvailable = computed(() => assistantProvider.value && accountStatus.value?.ultimate);
const activeTool = computed(() => (assistantAvailable.value ? tool.value : 'activity'));
const forwarding = useTemplateRef<InstanceType<typeof ForwardingDialog>>('forwarding');
type TerminalPane = InstanceType<typeof TerminalPaneView>;
const terminals = shallowReactive(new Map<string, TerminalPane>());
const registerTerminal = (id: string, element: unknown) => {
  if (element) terminals.set(id, element as TerminalPane);
  else terminals.delete(id);
};
const terminalFor = (id: string) => terminals.get(id);
const activeTerminal = computed(() => terminalFor(activeId.value));
const shortcutHint = (id: TerminalShortcut) =>
  [t(shortcutActionKey(id)), shortcutLabel(app.shortcutBindings[id])].filter(Boolean).join(' · ');
const hasSplits = computed(() => typeof activeTab.value?.tree === 'object');
const canBroadcast = computed(
  () =>
    hasSplits.value &&
    sessions.value
      .filter(session => session.tabId === activeTab.value?.id)
      .every(session => session.status === 'connected'),
);
const recordingLabel = computed(() =>
  activeTerminal.value?.recordingPath
    ? 'terminalExperience.stopRecording'
    : 'terminalExperience.startRecording',
);
const byId = computed(() => new Map(sessions.value.map(session => [session.id, session])));
const sessionName = (session?: TerminalSession) =>
  session?.kind === 'local'
    ? localShellName(session.shell, t)
    : session?.tmux
      ? session.connection.name + ' · tmux ' + session.tmux.name
      : session?.connection.name;
const tabViews = computed(() =>
  tabs.value.map(tab => ({
    id: tab.id,
    focusedId: tab.focusedId,
    name: sessionName(byId.value.get(tab.focusedId)),
  })),
);
const sessionTabsRef = ref<HTMLElement | null>(null);
const {
  visible: tabIndicatorVisible,
  isMoving: tabIndicatorMoving,
  indicatorStyle: tabIndicatorStyle,
} = useLiquidIndicator({
  containerRef: sessionTabsRef,
  scrollRef: sessionTabsRef,
  getActiveElement: () =>
    sessionTabsRef.value?.querySelector<HTMLElement>('.session-tab[data-active="true"]') ?? null,
  watchSources: [
    () => activeTab.value?.id,
    () => activeWorkspaceId.value,
    () => tabViews.value.length,
    () => workspaceTabs.value.map(tab => tab.name).join(),
  ],
  copyBorderRadius: true,
});
const panes = computed(() =>
  tabs.value.flatMap(tab =>
    terminalPanes(tab.tree).flatMap(({ id, bounds }, index) => {
      const session = byId.value.get(id);
      if (!session) return [];
      return [
        {
          session,
          number: index + 1,
          split: typeof tab.tree !== 'string',
          bounds,
          style: {
            left: `${bounds.left}%`,
            top: `${bounds.top}%`,
            width: `${bounds.width}%`,
            height: `${bounds.height}%`,
          },
        },
      ];
    }),
  ),
);
// Preserve the pane controls and a usable viewport even when the window shrinks.
const minPaneWidth = 160;
const minPaneHeight = 96;
const terminalBody = useTemplateRef<HTMLElement>('terminalBody');
const { width: terminalWidth, height: terminalHeight } = useElementSize(terminalBody);
const gridMinimum = computed(() => {
  const bounds = panes.value
    .filter(pane => pane.split && pane.session.tabId === activeTab.value?.id)
    .map(pane => pane.bounds);
  if (!bounds.length) return undefined;
  return {
    minWidth: `${Math.ceil(Math.max(...bounds.map(pane => (minPaneWidth * 100) / pane.width)))}px`,
    minHeight: `${Math.ceil(Math.max(...bounds.map(pane => (minPaneHeight * 100) / pane.height)))}px`,
  };
});
const canSplit = (direction: SplitDirection) => {
  if (sessions.value.length >= MAX_TERMINAL_SESSIONS) return false;
  const pane = panes.value.find(entry => entry.session.id === activeId.value);
  if (!pane) return false;
  return direction === 'side'
    ? (terminalWidth.value * pane.bounds.width) / 200 >= minPaneWidth
    : (terminalHeight.value * pane.bounds.height) / 200 >= minPaneHeight;
};
const insertCommand = (command: string) => activeTerminal.value?.insertCommand(command) ?? false;
const broadcast = (id: string, data: string) => {
  if (id !== activeId.value || !activeTab.value?.broadcast || !canBroadcast.value) return;
  sessions.value
    .filter(session => session.tabId === activeTab.value?.id && session.id !== id)
    .forEach(session => terminalFor(session.id)?.receiveBroadcast(data));
};
const selectPane = async (id: string) => {
  sessionStore.activate(id);
  await nextTick();
  terminalFor(id)?.focus();
};
const split = async (direction: SplitDirection) => {
  if (!canSplit(direction)) return;
  sessionStore.split(direction);
  await nextTick();
  activeTerminal.value?.focus();
};
let openedWithMenu = false;
const openTabFromMenu = (host: Connection) => {
  openedWithMenu = sessionStore.open(host, true);
};
const openLocalFromMenu = (shell: LocalShell) => {
  openedWithMenu = sessionStore.openLocal(shell);
};
const splitFromMenu = (direction: SplitDirection) => {
  openedWithMenu = true;
  void split(direction);
};
const focusAfterMenu = (event: Event) => {
  if (!openedWithMenu) return;
  openedWithMenu = false;
  event.preventDefault();
  void nextTick(() => activeTerminal.value?.focus());
};
const searchId = ref('');
const searchQuery = ref('');
let searchOpener: HTMLElement | null = null;
const searchOpen = computed(() => !!searchId.value && searchId.value === activeId.value);
const matchLabel = computed(() => {
  if (!searchQuery.value) return '';
  const results = activeTerminal.value?.searchResults;
  if (!results?.resultCount) return t('terminalExperience.noMatches');
  return results.resultIndex < 0
    ? t('terminalExperience.manyMatches', { count: results.resultCount })
    : t('terminalExperience.matches', {
        current: results.resultIndex + 1,
        count: results.resultCount,
      });
});
const closeSearch = (restore = true) => {
  terminalFor(searchId.value)?.search('', false, false);
  searchQuery.value = '';
  searchId.value = '';
  if (restore) searchOpener?.focus();
};
const toggleSearch = async () => {
  if (!activeTerminal.value) return;
  if (searchOpen.value) {
    closeSearch();
    return;
  }
  library.value?.closeForFocusChange();
  searchOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  searchId.value = activeId.value;
  await nextTick();
  document.getElementById('terminal-search-query')?.focus();
};
const navigateSearch = (previous: boolean) =>
  activeTerminal.value?.search(searchQuery.value, previous, false);
watch(searchQuery, query => {
  if (searchOpen.value) activeTerminal.value?.search(query, false, true);
});
watch(activeId, () => {
  closeSearch(false);
  library.value?.close(true, false);
});

const insertSuggestion = async (sessionId: string, command: string) => {
  const terminal = terminalFor(sessionId);
  if (!terminal) throw new Error('SSH_SESSION_NOT_FOUND');
  await terminal.insertSuggestion(command);
};
onActivated(() => {
  if (beforePaletteOpen) beforePaletteOpen.value = () => library.value?.closeForFocusChange();
  void loadTerminalSchemes().catch(() => {});
  void loadAssistantProvider().catch(() => {});
  void refreshAccount().catch(() => {});
});
const canReconnect = computed(
  () => activeSession.value?.status === 'disconnected' || activeSession.value?.status === 'error',
);
const reconnectLabel = computed(() =>
  activeSession.value?.kind === 'local' ? 'localTerminal.restart' : 'sessions.reconnect',
);
const restoreAfterClose = async (wasActive: boolean) => {
  await nextTick();
  if (activeWorkspaceId.value) workspaceButton(activeWorkspaceId.value)?.focus();
  else if (!activeId.value && workspaceTabs.value.length)
    await selectWorkspace(workspaceTabs.value[0].id);
  else if (!activeId.value) document.getElementById('terminal-browse-hosts')?.focus();
  else if (wasActive) activeTerminal.value?.focus();
  else document.getElementById(`session-tab-${activeTab.value?.id}`)?.focus();
};
const closeTab = (id: string) => {
  const wasActive = activeTab.value?.id === id;
  sessionStore.closeTab(id);
  void restoreAfterClose(wasActive);
};
const closePane = (id: string) => {
  const wasActive = activeId.value === id;
  sessionStore.close(id);
  void restoreAfterClose(wasActive);
};

type PasteRequest = { id: string; target: string; text?: string; commandMode: boolean };
const pasteRequest = shallowRef<PasteRequest>();
const clipboardError = ref<{ id: string; message: string }>();
const pasteTargetId = computed(() =>
  route.name === 'Terminal' &&
  !activeWorkspaceId.value &&
  activeSession.value?.status === 'connected'
    ? activeId.value
    : '',
);
let pasteDialogTarget = '';
const cancelPaste = () => {
  pasteRequest.value = undefined;
};
watch(
  pasteTargetId,
  () => {
    cancelPaste();
    pasteDialogTarget = '';
  },
  { flush: 'sync' },
);
const focusPasteCancel = (event: Event) => {
  event.preventDefault();
  document.getElementById('terminal-paste-cancel')?.focus();
};
const restorePasteFocus = (event: Event) => {
  event.preventDefault();
  if (pasteDialogTarget && pasteDialogTarget === pasteTargetId.value)
    terminalFor(pasteDialogTarget)?.focus();
  pasteDialogTarget = '';
};
const confirmPaste = () => {
  const request = pasteRequest.value;
  cancelPaste();
  if (request?.text && request.id === pasteTargetId.value)
    terminalFor(request.id)?.pasteClipboard(request.text);
};
const copyTerminal = async () => {
  const id = activeId.value;
  const text = terminalFor(id)?.selection();
  clipboardError.value = undefined;
  if (!text) return;
  try {
    if (isTauri()) await invoke('write_terminal_clipboard', { text });
    else await navigator.clipboard.writeText(text);
  } catch {
    clipboardError.value = { id, message: 'terminalShortcuts.copyFailed' };
  }
};
const pasteTerminal = async (id: string, suppliedText?: string) => {
  if (pasteRequest.value || id !== pasteTargetId.value || !terminalFor(id)?.canPaste()) return;
  clipboardError.value = undefined;
  const pane = panes.value.find(pane => pane.session.id === id);
  const name = sessionName(activeSession.value) ?? '';
  const target = pane?.split
    ? `${name} · ${t('terminalExperience.pane', { number: pane.number })}`
    : name;
  const request = { id, target, commandMode: !!terminalFor(id)?.commandMode };
  pasteRequest.value = request;
  try {
    const text =
      suppliedText ??
      (await (isTauri()
        ? invoke<string>('read_terminal_clipboard')
        : navigator.clipboard.readText()));
    if (pasteRequest.value !== request) return;
    if (request.commandMode !== terminalFor(id)?.commandMode) return cancelPaste();
    if (!request.commandMode && text && /[\r\n]/.test(text)) {
      pasteDialogTarget = id;
      pasteRequest.value = { ...request, text };
    } else {
      cancelPaste();
      if (text) terminalFor(id)?.pasteClipboard(text);
    }
  } catch {
    if (pasteRequest.value !== request) return;
    cancelPaste();
    clipboardError.value = { id, message: 'terminalShortcuts.pasteFailed' };
  }
};
const cycleTabs = async (direction: 1 | -1) => {
  const tabsInOrder = [
    ...tabViews.value.map(tab => ({ id: tab.id, pane: tab.focusedId })),
    ...workspaceTabs.value.map(tab => ({ id: tab.id, pane: '' })),
  ];
  if (tabsInOrder.length < 2) return;
  const id = activeWorkspaceId.value || activeTab.value?.id;
  const index = tabsInOrder.findIndex(tab => tab.id === id);
  if (index === -1) return;
  const target = tabsInOrder[(index + direction + tabsInOrder.length) % tabsInOrder.length];
  if (target.pane) await selectPane(target.pane);
  else await selectWorkspace(target.id);
  const button = target.pane
    ? document.getElementById(`session-tab-${target.id}`)
    : workspaceButton(target.id);
  button?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
};
const closeActiveTab = () => {
  if (activeWorkspaceId.value) return closeWorkspace(activeWorkspaceId.value);
  if (activeTab.value) return closeTab(activeTab.value.id);
};

watchEffect(() => {
  if (!paletteActions) return;
  if (route.name !== 'Terminal') {
    paletteActions.value = [];
    return;
  }
  const action = (id: string, key: string, run: PaletteAction['run']) => ({
    id,
    label: t(key),
    run,
  });
  const shortcut = (id: TerminalShortcut, run: PaletteAction['run']) =>
    action(id, shortcutActionKey(id), run);
  const tabActions = [
    ...(touchTerminal ? [] : [action('desktop', 'desktop.open', openDesktop)]),
    shortcut('close-tab', closeActiveTab),
    shortcut('next-tab', () => cycleTabs(1)),
    shortcut('previous-tab', () => cycleTabs(-1)),
  ];
  const session = activeSession.value;
  if (!session || activeWorkspaceId.value) {
    paletteActions.value = tabActions;
    return;
  }
  paletteActions.value = [
    ...tabActions,
    shortcut('find', toggleSearch),
    shortcut('snippets', () => library.value?.toggle('snippets')),
    shortcut('history', () => library.value?.toggle('history')),
    shortcut('copy-terminal', copyTerminal),
    shortcut('paste-terminal', () => pasteTerminal(activeId.value)),
    action(
      'toggle-assistant',
      dockOpen.value ? 'assistant.collapseDock' : 'assistant.toggleDock',
      toggleDock,
    ),
    ...(activeTerminal.value?.selection().trim()
      ? [
          action('ask-ai-selection', 'assistant.askAboutSelection', () => {
            const selected = activeTerminal.value?.selection() ?? '';
            if (selected.trim()) askAiFromSelection(session.id, selected);
          }),
        ]
      : []),
    ...(session.kind === 'ssh' && session.status === 'connected'
      ? [
          action(
            'monitor',
            monitorOpen.value ? 'monitoring.hideMonitor' : 'monitoring.monitorHost',
            toggleMonitor,
          ),
          action('files', 'files.open', () => openFiles()),
        ]
      : []),
    ...(session.status === 'connected' && !activeTerminal.value?.recordingPending
      ? [action('record', recordingLabel.value, () => activeTerminal.value?.toggleRecording())]
      : []),
    ...(canReconnect.value ? [action('reconnect', reconnectLabel.value, reconnect)] : []),
    ...(canSplit('side')
      ? [action('split-side', 'terminalExperience.splitSide', () => split('side'))]
      : []),
    ...(canSplit('below')
      ? [action('split-below', 'terminalExperience.splitBelow', () => split('below'))]
      : []),
    ...(canBroadcast.value
      ? [
          action(
            'broadcast',
            activeTab.value?.broadcast
              ? 'terminalExperience.stopBroadcast'
              : 'terminalExperience.startBroadcast',
            () => sessionStore.toggleBroadcast(),
          ),
        ]
      : []),
    ...(hasSplits.value
      ? [action('close-pane', 'terminalExperience.closeActivePane', () => closePane(session.id))]
      : []),
    ...(session.kind === 'ssh'
      ? [
          action('forwarding', 'forwarding.title', () =>
            forwarding.value?.open(session.connection, 'terminal-forwarding', session.id),
          ),
        ]
      : []),
  ];
});
onDeactivated(() => {
  if (beforePaletteOpen) beforePaletteOpen.value = undefined;
  closeSearch(false);
  library.value?.close(true, false);
});

const openPlain = () => {
  const session = activeSshSession.value;
  if (!session) return;
  const host =
    hostStore.connections.find(c => c.id === session.connection.id) ?? session.connection;
  if (session.status === 'connected') {
    if (!sessionStore.open(host, true)) toast.error(t('sessions.limit'));
  } else sessionStore.reconnect(session.id, host, 'plain');
};
function reconnect() {
  const session = activeSession.value;
  if (!session) return;
  const saved =
    session.kind === 'ssh'
      ? hostStore.connections.find(connection => connection.id === session.connection.id)
      : undefined;
  sessionStore.reconnect(session.id, saved);
}
</script>

<style scoped>
.paste-dialog {
  width: min(510px, calc(100vw - 24px));
}

.paste-preview {
  min-height: 40px;
  max-height: min(36dvh, 250px);
  overflow: auto;
  padding: 10px 12px;
  border: 1px solid hsl(var(--border));
  border-radius: 5px;
  background: hsl(var(--surface));
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.clipboard-error {
  position: absolute;
  inset: auto 12px 12px;
  z-index: 1;
  padding: 6px 10px;
  border: 1px solid hsl(var(--border));
  border-radius: 5px;
  background: hsl(var(--background));
  color: hsl(var(--destructive-text));
  pointer-events: none;
}

.terminal-page {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
}

.terminal-columns {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(215px, 28%);
  min-height: 0;
  flex: 1;
}

.terminal-columns[data-single-column='true'] {
  grid-template-columns: minmax(0, 1fr);
  grid-template-rows: minmax(0, 1fr);
}

.files-tab-select {
  display: flex;
  align-items: center;
  gap: 5px;
}
.files-tab-select > svg {
  flex: none;
}
.files-tab-select > span {
  overflow: hidden;
  text-overflow: ellipsis;
}

.terminal-session {
  display: flex;
  min-width: 0;
  min-height: 0;
  flex-direction: column;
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
  align-items: center;
  gap: 3px;
  overflow-x: auto;
}

.session-tab {
  position: relative;
  z-index: 1;
  display: flex;
  align-items: center;
  border-radius: 5px;
  color: hsl(var(--muted-foreground));
  font-weight: 500;
}

.terminal-monitor-trigger[aria-expanded='true'] {
  background: var(--list-active-bg);
  color: hsl(var(--foreground));
}

.session-tab-liquid-pill {
  background: var(--tabs-pill-bg);
  box-shadow: var(--tabs-pill-shadow);
}

.session-tab-liquid-pill--moving {
  box-shadow: var(--tabs-pill-shadow), var(--liquid-sheen);
}

.session-tab:hover:not([data-active='true']) {
  background: var(--list-hover-bg);
  color: hsl(var(--foreground));
}

.session-tab[data-active='true'] {
  background: var(--tabs-pill-bg);
  color: hsl(var(--foreground));
  box-shadow: var(--tabs-pill-shadow);
}

.session-tabs--liquid-ready .session-tab[data-active='true'] {
  background: transparent;
  box-shadow: none;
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
  max-width: 150px;
  overflow: hidden;
  padding: 4px 7px;
  font-size: 13px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.session-tab-close {
  display: grid;
  inline-size: 22px;
  block-size: 22px;
  place-items: center;
  margin-inline-end: 2px;
  border-radius: 4px;
}

.session-tab-close:hover {
  background: hsl(var(--border));
}

.session-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 10px;
  min-height: 36px;
  padding: 4px 12px;
  border-block-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  background: hsl(var(--background));
  overflow-wrap: anywhere;
}

.session-header strong {
  font-weight: 600;
}

.session-actions {
  display: flex;
  align-items: center;
  gap: 10px;
}

.terminal-workspace {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 0px);
  grid-template-rows: minmax(0, 1fr);
  min-width: 0;
  min-height: 0;
  flex: 1;
}

.terminal-workspace[data-monitor='true'] {
  grid-template-columns: minmax(0, 1fr) minmax(0, clamp(154px, 35%, 245px));
}

@media (max-width: 960px) {
  .terminal-workspace,
  .terminal-workspace[data-monitor='true'] {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) minmax(0, 0px);
  }

  .terminal-workspace[data-monitor='true'] {
    grid-template-rows: minmax(0, 1fr) minmax(0, min(42%, 180px));
  }
}

@media (prefers-reduced-motion: no-preference) {
  .terminal-workspace {
    transition:
      grid-template-columns var(--motion-panel, 220ms)
        var(--motion-ease-panel, cubic-bezier(0.16, 1, 0.3, 1)),
      grid-template-rows var(--motion-panel, 220ms)
        var(--motion-ease-panel, cubic-bezier(0.16, 1, 0.3, 1));
  }

  .pane-header {
    transition:
      background-color var(--motion-fast, 150ms)
        var(--motion-ease-out, cubic-bezier(0.16, 1, 0.3, 1)),
      border-color var(--motion-fast, 150ms) var(--motion-ease-out, cubic-bezier(0.16, 1, 0.3, 1));
  }
}

.terminal-body {
  min-height: 0;
  min-width: 0;
  flex: 1;
  overflow: auto;
  background: hsl(var(--terminal-background));
}
.terminal-grid {
  position: relative;
  width: 100%;
  height: 100%;
}

.terminal-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
  margin-inline-start: auto;
}
.terminal-icon,
.terminal-search button {
  width: 28px;
  height: 28px;
  flex: 0 0 28px;
}
.broadcast-toggle {
  min-width: 110px;
  min-height: 28px;
  gap: 4px;
}
.terminal-actions button[aria-pressed='true'] {
  background: var(--list-active-bg);
}

.search-slide-enter-active {
  transition:
    opacity 150ms var(--motion-ease-out, cubic-bezier(0.16, 1, 0.3, 1)),
    transform 150ms var(--motion-ease-out, cubic-bezier(0.16, 1, 0.3, 1));
}

.search-slide-leave-active {
  transition:
    opacity 100ms var(--motion-ease-in, cubic-bezier(0.4, 0, 1, 1)),
    transform 100ms var(--motion-ease-in, cubic-bezier(0.4, 0, 1, 1));
}

.search-slide-enter-from,
.search-slide-leave-to {
  opacity: 0;
  transform: translateY(-4px);
}

@media (prefers-reduced-motion: reduce) {
  .search-slide-enter-active,
  .search-slide-leave-active {
    transition: none;
  }
}
.terminal-pane {
  position: absolute;
  display: flex;
  min-width: 0;
  flex-direction: column;
  overflow: hidden;
}
.terminal-pane[data-split='true'] {
  border: 1px solid hsl(var(--border));
}
.pane-header {
  display: flex;
  min-width: 0;
  min-height: 30px;
  align-items: center;
  gap: 2px;
  border-block-end: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  padding-inline: 3px;
}
.terminal-pane[data-focused='true'] .pane-header {
  border-block-end-color: hsl(var(--ring));
  background: hsl(var(--accent));
}
.pane-header button:last-child {
  margin-inline-start: auto;
}
.recording-dot {
  display: inline-block;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: hsl(var(--destructive-text));
}
.pane-viewport {
  position: relative;
  flex: 1;
  min-height: 0;
}
.terminal-transfer-notice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.recording-notice {
  overflow-wrap: anywhere;
}
.terminal-search {
  position: absolute;
  z-index: 2;
  inset-block-start: 6px;
  inset-inline-end: 8px;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 3px;
  width: min(340px, calc(100% - 16px));
  padding: 4px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--background));
}
.terminal-search input {
  min-width: 0;
  flex: 1 1 65px;
}
.search-match {
  flex: 0 1 auto;
  color: hsl(var(--muted-foreground));
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.terminal-dock {
  min-width: 0;
  overflow: auto;
  border-inline-start: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  background: hsl(var(--background));
}

.terminal-dock--shell {
  position: relative;
  display: flex;
  height: 100%;
  flex-direction: column;
  overflow: hidden;
  border-inline-start: 0;
}

.terminal-dock--compact {
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.dock-resize-handle {
  position: absolute;
  inset-block: 0;
  inset-inline-start: 0;
  z-index: 10;
  width: 5px;
  cursor: col-resize;
  background: transparent;
}

.dock-resize-handle:hover,
.dock-resize-handle:focus-visible {
  background: hsl(var(--ring) / 0.45);
  outline: none;
}

.terminal-dock-header {
  position: relative;
  display: flex;
  height: 40px;
  flex: 0 0 auto;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding-inline: 10px 8px;
}

.terminal-dock-header::after {
  content: '';
  position: absolute;
  inset-inline: 0;
  bottom: 0;
  border-block-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  pointer-events: none;
}

.terminal-dock-header--controls {
  padding-inline-end: 0;
}

.terminal-dock-body {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.terminal-dock-compact-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border-block-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  padding: 6px 10px;
}

.terminal-dock-content {
  display: grid;
  justify-items: start;
  gap: 8px;
  padding: 16px;
}

.terminal-dock-content p {
  color: hsl(var(--muted-foreground));
}

@media (max-width: 820px) {
  .terminal-columns {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(210px, 1fr) auto;
  }

  .terminal-dock {
    max-height: 35vh;
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
  }
}
</style>
