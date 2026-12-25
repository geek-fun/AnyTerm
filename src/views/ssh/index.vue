<template>
  <section class="terminal-page">
    <Teleport v-if="isPageActive && !desktopActive" to="#app-main-bar-actions" defer>
      <div class="terminal-bar-actions flex items-center justify-end gap-1">
        <DropdownMenu v-if="compactTools && activeSshSession">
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
          <Tooltip v-if="activeSshSession">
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
          <Tooltip v-if="activeSshSession">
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
          <Tooltip v-if="activeSshSession">
            <TooltipTrigger as-child>
              <Button
                type="button"
                size="icon-sm"
                variant="ghost"
                class="h-7 w-7 text-muted-foreground hover:text-foreground"
                :aria-label="$t('files.open')"
                :disabled="activeSshSession.status !== 'connected' || openingFiles"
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
        <Tooltip v-if="activeSession">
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

    <Teleport v-if="isPageActive && sessions.length" to="#app-main-bar-leading" defer>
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
            :data-active="activeTab?.id === tab.id"
          >
            <button
              :id="tab.buttonId"
              type="button"
              :aria-pressed="activeTab?.id === tab.id"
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
              <Folder v-if="tab.icon === 'files'" :size="13" aria-hidden="true" />
              <svg
                v-else-if="tab.icon === 'rdp'"
                width="13"
                height="13"
                viewBox="0 0 13 13"
                fill="currentColor"
                class="text-primary-text"
                aria-hidden="true"
              >
                <path d="M0 0h6v6H0zM7 0h6v6H7zM0 7h6v6H0zM7 7h6v6H7z" />
              </svg>
              <ScreenShare v-else-if="tab.icon === 'vnc'" :size="14" aria-hidden="true" />
              <SquareTerminal v-else-if="tab.icon === 'ssh'" :size="14" aria-hidden="true" />
              <Terminal v-else :size="14" aria-hidden="true" />
              <span class="truncate">{{ tab.name }}</span>
              <Eye
                v-if="
                  tab.desktop?.status === 'connected' &&
                  tab.desktop.viewOnly &&
                  activeTab?.id !== tab.id
                "
                :size="13"
                role="img"
                :aria-label="$t('desktop.viewOnly')"
              />
            </button>
            <div
              v-if="tab.desktop"
              :id="'desktop-mode-tab-' + tab.desktop.id"
              class="desktop-mode"
            />
            <button
              type="button"
              class="session-tab-close ui-pressable"
              :aria-label="tab.closeLabel"
              :title="activeTab?.id === tab.id ? shortcutHint('close-tab') : undefined"
              @click="requestCloseTab(tab.id)"
            >
              <X :size="13" aria-hidden="true" />
            </button>
          </div>
        </div>
        <DropdownMenu
          @update:open="
            open => {
              if (open) {
                newMenuQuery = '';
                void refreshLocalShells();
                void hostStore.fetchConnections();
              }
            }
          "
        >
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
            class="max-h-88 w-72 overflow-auto"
            @close-auto-focus="focusAfterMenu"
          >
            <div class="p-1.5" @keydown.stop>
              <Input
                v-model="newMenuQuery"
                class="h-7 text-xs"
                :aria-label="$t('sessions.searchConnections')"
                :placeholder="$t('sessions.searchConnections')"
              />
            </div>
            <DropdownMenuSeparator />
            <template v-if="!touchTerminal">
              <DropdownMenuItem @select="openQuickDesktop()">
                <Monitor :size="14" aria-hidden="true" /> {{ $t('desktop.open') }}
              </DropdownMenuItem>
              <DropdownMenuItem @select="openQuickSshDialog()">
                <Terminal :size="14" aria-hidden="true" />
                {{ $t('sessions.quickConnect') }} · SSH
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <LocalShellItems
                v-if="sessionStore.terminalSessions.length < MAX_TERMINAL_SESSIONS"
                @launch="openLocalFromMenu"
              />
              <DropdownMenuSeparator />
            </template>
            <template v-if="filteredSavedEntries.length">
              <DropdownMenuItem
                v-for="item in filteredSavedEntries"
                :key="item.conn.id"
                :disabled="
                  (item.conn.protocol === 'ssh' &&
                    sessionStore.terminalSessions.length >= MAX_TERMINAL_SESSIONS) ||
                  sessions.length >= MAX_WORKSPACE_SESSIONS
                "
                @select="openSavedFromMenu(item.host, item.conn)"
              >
                <div class="flex min-w-0 flex-1 items-center justify-between gap-2">
                  <span class="truncate">{{ item.title }}</span>
                  <Badge variant="outline" class="text-[10px] uppercase shrink-0">
                    {{ item.conn.protocol }}
                  </Badge>
                </div>
              </DropdownMenuItem>
            </template>
            <DropdownMenuItem v-else @select="router.push({ name: 'Home' })">
              {{ $t('sessions.browseHosts') }}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </Teleport>

    <p v-if="filesError" class="page-notice" role="alert">{{ filesError }}</p>
    <div v-if="restoreSkippedNotice" class="page-notice restore-notice" role="status">
      <span>{{ restoreSkippedNotice }}</span>
      <Button
        type="button"
        size="sm"
        variant="ghost"
        @click="sessionStore.lastRestoreReport = null"
      >
        {{ $t('common.close') }}
      </Button>
    </div>

    <div v-if="!sessions.length" class="empty-page">
      <div v-if="sessionStore.previousLayout" class="restore-card" role="region">
        <p class="font-medium">
          {{ $t('continuity.previous', { count: sessionStore.previousLayout.panes.length }) }}
        </p>
        <div class="flex flex-wrap justify-center gap-2">
          <Button type="button" size="sm" @click="restorePreviousLayout">
            {{ $t('continuity.restore') }}
          </Button>
          <Button type="button" size="sm" variant="outline" @click="sessionStore.discardLayout()">
            {{ $t('continuity.discard') }}
          </Button>
        </div>
      </div>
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
        <Button v-if="!touchTerminal" variant="outline" @click="openQuickDesktop()">
          <Monitor :size="15" aria-hidden="true" /> {{ $t('desktop.open') }}
        </Button>
        <Button v-if="!touchTerminal" variant="outline" @click="openQuickSshDialog()">
          <Terminal :size="15" aria-hidden="true" /> {{ $t('sessions.quickConnect') }} · SSH
        </Button>
      </div>
    </div>

    <div
      v-else
      class="terminal-columns"
      :data-single-column="!activeSession || desktopActive || !compactDock || !dockOpen"
    >
      <section class="terminal-session" :aria-label="$t('sessions.shell')">
        <template
          v-if="
            activeSession &&
            (isTerminalSession(activeSession) || (hasSplits && activeTabHasTerminal))
          "
        >
          <div class="session-header">
            <div class="session-identity">
              <div
                class="session-target-summary"
                :title="[activeTargetEndpoint, activeTargetRoute].filter(Boolean).join(' · ')"
              >
                <Badge
                  v-if="activeSession.kind === 'local'"
                  variant="secondary"
                  class="text-[11px] shrink-0"
                >
                  {{ $t('sessions.localShellBadge') }}
                </Badge>
                <Badge
                  v-else-if="activeSession.environment"
                  variant="outline"
                  class="text-[11px] shrink-0"
                >
                  {{ activeSession.environment }}
                </Badge>
                <strong class="session-target-endpoint">{{ activeTargetEndpoint }}</strong>
                <span
                  v-if="activeTargetRoute"
                  class="session-target-route text-xs text-muted-foreground"
                >
                  · {{ activeTargetRoute }}
                </span>
                <Badge
                  v-if="activeSession.kind === 'ssh' && activeSession.restoreKind === 'tmux'"
                  variant="outline"
                  class="text-[11px] shrink-0"
                >
                  {{ $t('sessions.tmuxReattachBadge') }}
                </Badge>
                <Badge
                  v-else-if="activeSession.kind === 'ssh' && activeSession.restoreKind === 'fresh'"
                  variant="outline"
                  class="text-[11px] shrink-0"
                >
                  {{ $t('sessions.freshShellBadge') }}
                </Badge>
              </div>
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
            </div>
            <div
              v-if="isTerminalSession(activeSession)"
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
                  <DropdownMenuSeparator v-if="activeSshSession" />
                  <DropdownMenuItem
                    v-if="activeSshSession"
                    :disabled="activeSshSession.status !== 'connected' || !canSplit('side')"
                    @select="openFiles(undefined, activeSshSession.id)"
                  >
                    <Folder :size="15" aria-hidden="true" />
                    {{ $t('sessions.openFilesAlongside') }}
                  </DropdownMenuItem>
                  <DropdownMenuItem
                    v-if="!touchTerminal"
                    :disabled="!canSplit('side')"
                    @select="openDesktopAlongside(activeSession.id)"
                  >
                    <Monitor :size="15" aria-hidden="true" />
                    {{ $t('sessions.openDesktopAlongside') }}
                  </DropdownMenuItem>
                  <template v-if="otherSavedForSplit.length">
                    <DropdownMenuSeparator />
                    <DropdownMenuItem
                      v-for="item in otherSavedForSplit.slice(0, 6)"
                      :key="item.conn.id"
                      :disabled="!canSplit('side')"
                      @select="splitWithSaved(activeSession.id, 'side', item.host, item.conn)"
                    >
                      <span class="truncate">{{ item.title }}</span>
                      <Badge variant="outline" class="ms-auto text-[10px] uppercase">
                        {{ item.conn.protocol }}
                      </Badge>
                    </DropdownMenuItem>
                  </template>
                </DropdownMenuContent>
              </DropdownMenu>
              <Button
                v-if="hasEligibleBroadcast"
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

        <div v-if="activeTerminal?.transferProtocol" class="page-notice terminal-transfer-notice">
          <span role="status">{{
            $t('files.terminalBusy', { protocol: activeTerminal.transferProtocol })
          }}</span>
          <Button variant="outline" size="sm" @click="activeTerminal.stopTransfer()">{{
            $t('files.terminalCancel')
          }}</Button>
        </div>
        <p v-else-if="activeTerminal?.transferNotice" class="page-notice" role="status">
          {{ activeTerminal.transferNotice }}
        </p>
        <p v-if="activeTerminal?.recordingPath" class="page-notice recording-notice" role="status">
          <span class="recording-dot" aria-hidden="true"></span>
          {{ $t('terminalExperience.recordingTo', { path: activeTerminal.recordingPath }) }}
        </p>
        <p v-if="activeTerminal?.recordingError" class="page-notice" role="alert">
          {{ $t(activeTerminal.recordingError) }}
        </p>
        <p
          v-if="activeSession && isTerminalSession(activeSession) && activeSession.error"
          class="page-notice"
          role="alert"
        >
          {{ activeSession.error }}
        </p>

        <div class="terminal-workspace" :data-monitor="monitorVisible">
          <div ref="terminalBody" class="terminal-body">
            <div class="terminal-grid" :style="gridMinimum">
              <section
                v-for="pane in panes"
                v-show="pane.visible"
                :key="pane.session.id"
                class="terminal-pane"
                :data-focused="pane.session.id === activeId"
                :data-split="pane.split"
                :data-kind="pane.session.kind"
                :aria-label="
                  pane.split ? $t('terminalExperience.pane', { number: pane.number }) : undefined
                "
                :style="pane.style"
                @click.capture="
                  !isTerminalSession(pane.session) && sessionStore.activate(pane.session.id)
                "
              >
                <div v-if="pane.split" class="pane-header">
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    class="pane-title-btn"
                    :aria-pressed="pane.session.id === activeId"
                    @click="selectPane(pane.session.id)"
                  >
                    <span class="truncate">{{ panePrimaryLabel(pane.session, pane.number) }}</span>
                  </Button>
                  <span
                    v-if="paneSecondaryLabel(pane.session)"
                    class="pane-endpoint truncate"
                    :title="paneSecondaryLabel(pane.session)"
                  >
                    {{ paneSecondaryLabel(pane.session) }}
                  </span>
                  <Badge
                    v-if="paneEnvironment(pane.session)"
                    variant="outline"
                    class="text-[10px] shrink-0"
                  >
                    {{ paneEnvironment(pane.session) }}
                  </Badge>
                  <span
                    v-if="
                      isTerminalSession(pane.session) && terminalFor(pane.session.id)?.recordingPath
                    "
                    class="recording-dot"
                    role="img"
                    :title="$t('terminalExperience.recording')"
                    :aria-label="$t('terminalExperience.recording')"
                  ></span>
                  <div class="pane-header-actions">
                    <div
                      v-if="isDesktopSession(pane.session)"
                      :id="'desktop-mode-pane-' + pane.session.id"
                      class="desktop-mode"
                    />
                    <DropdownMenu>
                      <DropdownMenuTrigger as-child>
                        <Button
                          type="button"
                          size="icon-sm"
                          variant="ghost"
                          :aria-label="$t('common.actions')"
                          :title="$t('common.actions')"
                        >
                          <Ellipsis :size="14" aria-hidden="true" />
                        </Button>
                      </DropdownMenuTrigger>
                      <DropdownMenuContent align="end">
                        <DropdownMenuItem
                          v-if="paneSiblingId(pane.session.tabId, pane.session.id)"
                          @select="
                            sessionStore.swapPanes(
                              pane.session.tabId,
                              pane.session.id,
                              paneSiblingId(pane.session.tabId, pane.session.id)!,
                            )
                          "
                        >
                          <ArrowLeftRight :size="14" aria-hidden="true" />
                          {{ $t('sessions.swapPane') }}
                        </DropdownMenuItem>
                        <DropdownMenuItem
                          @select="
                            sessionStore.toggleMaximizePane(pane.session.tabId, pane.session.id)
                          "
                        >
                          <Maximize2 :size="14" aria-hidden="true" />
                          {{
                            $t(
                              activeTab?.maximizedId === pane.session.id
                                ? 'sessions.restorePane'
                                : 'sessions.maximizePane',
                            )
                          }}
                        </DropdownMenuItem>
                        <DropdownMenuItem @select="sessionStore.detachPaneToTab(pane.session.id)">
                          <ExternalLink :size="14" aria-hidden="true" />
                          {{ $t('sessions.detachPane') }}
                        </DropdownMenuItem>
                        <template v-if="otherTabsFor(pane.session.tabId).length">
                          <DropdownMenuSeparator />
                          <DropdownMenuItem
                            v-for="targetTab in otherTabsFor(pane.session.tabId)"
                            :key="targetTab.id"
                            @select="sessionStore.movePaneToTab(pane.session.id, targetTab.id)"
                          >
                            {{ $t('sessions.movePaneToTab') }} · {{ targetTab.name }}
                          </DropdownMenuItem>
                        </template>
                      </DropdownMenuContent>
                    </DropdownMenu>
                    <Button
                      type="button"
                      size="icon-sm"
                      variant="ghost"
                      :aria-label="$t('terminalExperience.closePane', { number: pane.number })"
                      @click="requestClosePane(pane.session.id)"
                    >
                      <X :size="14" aria-hidden="true" />
                    </Button>
                  </div>
                </div>
                <div class="pane-viewport">
                  <template v-if="isTerminalSession(pane.session)">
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
                      :active="route.name === 'Terminal' && pane.visible"
                      :focused="route.name === 'Terminal' && pane.session.id === activeId"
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
                  </template>
                  <div
                    v-else-if="isFilesSession(pane.session) && pane.session.status !== 'connected'"
                    class="grid flex-1 place-content-center gap-2 p-4 text-sm"
                    :role="pane.session.error ? 'alert' : 'status'"
                  >
                    {{ pane.session.error || $t('sessions.status.connecting') }}
                    <Button
                      v-if="pane.session.error"
                      variant="outline"
                      size="sm"
                      @click="sessionStore.update(pane.session.id, 'connecting')"
                    >
                      {{ $t('common.retry') }}
                    </Button>
                  </div>
                  <FileBrowser
                    v-else-if="isFilesSession(pane.session)"
                    :tab="{
                      id: pane.session.id,
                      hostId: pane.session.connectionId,
                      name: pane.session.hostName,
                      sessionId: pane.session.parentSshSessionId,
                    }"
                    :effective-endpoint="pane.session.effectiveEndpoint"
                    :route-summary="pane.session.routeSummary"
                    :environment="pane.session.environment"
                    :shell-context="filesShellContext(pane.session)"
                    :cwd="
                      app.shellSettings[pane.session.connectionId]?.follow === false
                        ? undefined
                        : terminalFor(pane.session.parentSshSessionId)?.cwd
                    "
                    :requested-file="pane.session.requestedFile"
                    :active="route.name === 'Terminal' && pane.visible"
                    @configure-host="hint => openEditorForHintHost(hint)"
                  />
                  <RemoteDesktop
                    v-else-if="isDesktopSession(pane.session)"
                    :ref="element => registerDesktop(pane.session.id, element)"
                    :session-record="pane.session"
                    :initial-session="pane.session.parentSshSessionId ?? ''"
                    :active="route.name === 'Terminal' && pane.visible"
                    :has-ssh-on-host="hostHasSsh(pane.session.hostId)"
                    :focused-pane="pane.session.id === activeId"
                    :address="desktopAddress(pane.session)"
                    :mode-target="
                      isPageActive && pane.visible
                        ? (pane.split ? '#desktop-mode-pane-' : '#desktop-mode-tab-') +
                          pane.session.id
                        : undefined
                    "
                    @protocol="kind => sessionStore.setQuickDesktopProtocol(pane.session.id, kind)"
                    @title="
                      (name, address) =>
                        sessionStore.setQuickDesktopTitle(pane.session.id, name, address)
                    "
                    @open-same-host="
                      kind => handleDesktopSameHost(pane.session as DesktopSession, kind)
                    "
                  />
                </div>
              </section>
              <div
                v-for="sep in activeSeparators"
                :key="sep.key"
                class="split-separator"
                :class="`split-separator--${sep.direction}`"
                role="separator"
                tabindex="0"
                :aria-orientation="sep.direction === 'side' ? 'vertical' : 'horizontal'"
                :aria-label="$t('sessions.resizeSplit')"
                :aria-valuemin="20"
                :aria-valuemax="80"
                :aria-valuenow="Math.round(sep.ratio * 100)"
                :style="separatorStyle(sep)"
                @pointerdown="startSplitResize($event, sep)"
                @keydown="handleSplitKeydown($event, sep)"
              />
            </div>
          </div>
          <TerminalMonitor
            v-if="monitorRendered && monitorConnectionId"
            :connection-id="monitorConnectionId"
            :connected="monitorConnected"
            :endpoint-label="monitorEndpointLabel"
            :aria-hidden="!monitorVisible || undefined"
            :inert="!monitorVisible"
            @close="closeMonitor"
          />
        </div>
      </section>

      <Teleport to="#app-right-pane" :disabled="!isPageActive || compactDock" defer>
        <aside
          v-show="isPageActive && !compactDock && activeSession && !desktopActive && dockOpen"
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
          <div v-if="activeTerminalSession" class="dock-scope-strip">
            <div class="min-w-0 flex-1">
              <p class="font-medium truncate">
                {{ $t('sessions.assistantScopeActive', { target: activeTargetEndpoint }) }}
              </p>
              <p class="text-[11px] text-muted-foreground">
                {{ $t('sessions.assistantScopeOutside') }}
              </p>
            </div>
            <Button
              v-if="activeSessionMcpShared"
              type="button"
              size="sm"
              variant="outline"
              :disabled="revokingShare"
              :pending="revokingShare"
              @click="revokeActiveSessionShare"
            >
              {{ $t('sessions.revokeGrant') }}
            </Button>
          </div>
          <div class="terminal-dock-body">
            <div
              v-if="activeTool === 'assistant' && !activeTerminalSession"
              class="terminal-dock-content"
              role="status"
            >
              <p class="font-medium">{{ $t('sessions.assistantUnavailable') }}</p>
              <p class="text-xs">{{ $t('sessions.assistantScopeOutside') }}</p>
            </div>
            <template v-if="assistantProvider">
              <TerminalAssistant
                v-for="session in sessionStore.terminalSessions"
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
                <RouterLink :to="{ name: 'Agents', query: { view: 'activity' } }">
                  {{ $t('agents.open') }}
                </RouterLink>
              </Button>
              <Button v-if="!assistantProvider" as-child variant="ghost" size="sm">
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
        v-show="activeSession && !desktopActive && dockOpen"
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
        <div v-if="activeTerminalSession" class="dock-scope-strip">
          <div class="min-w-0 flex-1">
            <p class="font-medium truncate">
              {{ $t('sessions.assistantScopeActive', { target: activeTargetEndpoint }) }}
            </p>
          </div>
          <Button
            v-if="activeSessionMcpShared"
            type="button"
            size="sm"
            variant="outline"
            :disabled="revokingShare"
            :pending="revokingShare"
            @click="revokeActiveSessionShare"
          >
            {{ $t('sessions.revokeGrant') }}
          </Button>
        </div>
        <div class="terminal-dock-body">
          <div
            v-if="activeTool === 'assistant' && !activeTerminalSession"
            class="terminal-dock-content"
            role="status"
          >
            <p class="font-medium">{{ $t('sessions.assistantUnavailable') }}</p>
            <p class="text-xs">{{ $t('sessions.assistantScopeOutside') }}</p>
          </div>
          <template v-if="assistantProvider">
            <TerminalAssistant
              v-for="session in sessionStore.terminalSessions"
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
              <RouterLink :to="{ name: 'Agents', query: { view: 'activity' } }">
                {{ $t('agents.open') }}
              </RouterLink>
            </Button>
            <Button v-if="!assistantProvider" as-child variant="ghost" size="sm">
              <RouterLink :to="{ name: 'Settings', query: { section: 'assistant' } }">
                {{ $t('assistant.configure') }}
              </RouterLink>
            </Button>
          </div>
        </div>
      </aside>
    </div>

    <ForwardingDialog ref="forwarding" />
    <HostEditorDialog ref="hostEditor" @saved="hostStore.fetchConnections()" />

    <Dialog :open="!!disconnectConfirm" @update:open="open => !open && (disconnectConfirm = null)">
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{{ $t('sessions.disconnectDependentsTitle') }}</DialogTitle>
          <DialogDescription>
            {{
              $t('sessions.disconnectDependentsBody', { target: disconnectConfirm?.targetLabel })
            }}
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
          <Button type="button" variant="destructive" @click="confirmDisconnect">
            {{ $t('sessions.disconnect') }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <Dialog :open="!!sshPicker" @update:open="open => !open && (sshPicker = null)">
      <DialogContent mobile="sheet">
        <DialogHeader>
          <DialogTitle>
            {{
              $t('home.chooseConnection', {
                protocol: 'SSH',
                name: sshPicker?.host.name ?? '',
              })
            }}
          </DialogTitle>
        </DialogHeader>
        <div v-if="sshPicker" class="grid gap-2">
          <button
            v-for="conn in sshPicker.connections"
            :key="conn.id"
            type="button"
            class="picker-option ui-pressable"
            @click="chooseSshForDesktopAction(conn)"
          >
            <div class="font-medium">{{ conn.label || conn.username || 'SSH' }}</div>
            <div class="text-xs text-muted-foreground">
              {{
                buildTargetSummary(sshPicker.host, conn, hostStore.hostRecords, secretStore.secrets)
                  .effectiveEndpoint
              }}
              ·
              {{ describeRoute(conn, hostStore.hostRecords, secretStore.secrets) }}
            </div>
          </button>
        </div>
        <DialogFooter>
          <Button type="button" variant="outline" @click="sshPicker = null">
            {{ $t('dialogOps.cancel') }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <Dialog :open="quickSshOpen" @update:open="open => !open && (quickSshOpen = false)">
      <DialogContent mobile="sheet">
        <DialogHeader>
          <DialogTitle>{{ $t('sessions.quickConnect') }} · SSH</DialogTitle>
          <DialogDescription>{{ $t('sessions.quickConnectNote') }}</DialogDescription>
        </DialogHeader>
        <form class="grid gap-3" @submit.prevent="submitQuickSsh">
          <div class="grid grid-cols-[minmax(0,1fr)_96px] gap-2">
            <label class="grid gap-1 text-sm">
              <span>{{ $t('ssh.host') }}</span>
              <Input v-model="quickSsh.host" required placeholder="server.example.com" />
            </label>
            <label class="grid gap-1 text-sm">
              <span>{{ $t('ssh.port') }}</span>
              <Input v-model.number="quickSsh.port" type="number" min="1" max="65535" required />
            </label>
          </div>
          <label class="grid gap-1 text-sm">
            <span>{{ $t('ssh.username') }}</span>
            <Input v-model="quickSsh.username" required placeholder="ops" />
          </label>
          <label class="flex items-center gap-2 text-sm">
            <input v-model="quickSsh.saveToHosts" type="checkbox" />
            <span>{{ $t('sessions.saveToHosts') }}</span>
          </label>
          <DialogFooter>
            <Button type="button" variant="outline" @click="quickSshOpen = false">
              {{ $t('dialogOps.cancel') }}
            </Button>
            <Button type="submit">{{ $t('desktop.connect') }}</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>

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
  Ellipsis,
  Eye,
  ScreenShare,
  SquareTerminal,
  ExternalLink,
  Folder,
  Keyboard,
  Maximize2,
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
import { Badge } from '@/components/ui/badge';
import { SegmentedControl } from '@/components/ui/segmented-control';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { useLiquidIndicator, useRouteActive, useShellRightPane } from '@/composables';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { ulid } from 'ulidx';
import { sftpError } from '@/common/sftp';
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
  MAX_WORKSPACE_SESSIONS,
  isDesktopSession,
  isFilesSession,
  isTerminalSession,
  sessionStatusTone,
  splitSeparators,
  terminalPanes,
  useAppStore,
  useConnectionStore,
  useSecretStore,
  useSessionStore,
  type DesktopSession,
  type FilesSession,
  type SplitDirection,
  type SplitSeparator,
  type TerminalSession,
  type WorkspaceSession,
} from '@/store';
import {
  buildTargetSummary,
  connectionToSshConnection,
  defaultDesktopPreferences,
  describeRoute,
  evaluateShellTargetContext,
  formatEndpoint,
  type ConnectionRecord,
  type HostRecord,
  type TargetContextMatch,
} from '@/common/hosts';
import { launchSavedConnection } from '@/common/sessionLauncher';
import { blank as blankDesktopProfile } from './components/desktop/profiles';
import LocalShellItems from '@/components/terminal/local-shell-items.vue';
import {
  defaultLocalShell,
  localShellName,
  localShells,
  refreshLocalShells,
  type LocalShell,
} from '@/common/localShells';
import { useMonitoringStore } from '@/store/monitoringStore';
import TerminalMonitor from '@/views/monitoring/terminal-monitor.vue';
import { toast } from 'vue-sonner';
import SessionActivity from './components/session-activity.vue';
import CommandLibrary from './components/command-library.vue';
import ForwardingDialog from './components/forwarding-dialog.vue';
import HostEditorDialog from './components/host-editor-dialog.vue';
import RemoteDesktop from './components/desktop/desktop.vue';
import FileBrowser from './components/file-browser.vue';
import TransferPopover from './components/transfer-popover.vue';
import { touchTerminal } from '@/composables/usePlatform';
import TerminalPaneView from './components/terminal-pane.vue';
import TerminalAssistant from './components/terminal-assistant.vue';
import {
  assistantProvider,
  loadAssistantProvider,
  stageTerminalSelection,
} from '@/common/assistant';
import { mcpState, refreshMcp, setTerminalSharing } from '@/common/mcp';

defineOptions({ name: 'TerminalView' });

const sessionStore = useSessionStore();
const hostStore = useConnectionStore();
const secretStore = useSecretStore();
const { sessions, tabs, activeId, activeSession, activeTerminalSession, activeTab } =
  storeToRefs(sessionStore);
const activeSshSession = computed(() =>
  activeSession.value?.kind === 'ssh' ? activeSession.value : undefined,
);
const isPageActive = useRouteActive();
const desktopActive = computed(() => isDesktopSession(activeSession.value));
const compactTools = touchTerminal;
const compactDock = useMediaQuery('(max-width: 820px)');
const rightPane = useShellRightPane();
const hostEditor = useTemplateRef<InstanceType<typeof HostEditorDialog>>('hostEditor');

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
  () => !compactDock.value && !desktopActive.value && Boolean(activeSession.value),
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
  { immediate: true, flush: 'sync' },
);
onDeactivated(() => rightPane?.resetConfig('terminal'));
onBeforeUnmount(() => rightPane?.resetConfig('terminal'));

const route = useRoute();
const router = useRouter();
const { t, te } = useLang();
const app = useAppStore();
const monitoring = useMonitoringStore();
const monitorOpen = ref(false);
const monitorOverride = ref<{ connectionId: string; sessionId?: string; label: string } | null>(
  null,
);
const monitorConnectionId = computed(
  () => monitorOverride.value?.connectionId || activeSshSession.value?.connection.id || '',
);
const monitorEndpointLabel = computed(() => {
  if (monitorOverride.value) return monitorOverride.value.label;
  return activeSshSession.value ? activeTargetEndpoint.value : '';
});
const monitorConnected = computed(() => {
  if (monitorOverride.value) {
    const live = sessionStore.sshSessions.find(
      s => s.connection.id === monitorOverride.value?.connectionId && s.status === 'connected',
    );
    return Boolean(live);
  }
  return activeSshSession.value?.status === 'connected';
});
const monitorVisible = computed(() => monitorOpen.value && Boolean(monitorConnectionId.value));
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
  const connId = monitorConnectionId.value;
  if (!monitorVisible.value || route.name !== 'Terminal' || !monitoring.windowVisible || !connId)
    return [];
  const live = monitorOverride.value?.sessionId
    ? sessionStore.sshSessions.find(
        s => s.id === monitorOverride.value?.sessionId && s.status === 'connected',
      )
    : activeSshSession.value?.status === 'connected'
      ? activeSshSession.value
      : sessionStore.sshSessions.find(s => s.connection.id === connId && s.status === 'connected');
  if (!live) return [];
  return [{ connectionId: connId, sessionId: live.id, interval: monitoring.terminalInterval }];
});
watch(monitorTargets, targets => monitoring.setTargets('terminal', targets), {
  immediate: true,
  flush: 'sync',
});
onScopeDispose(() => monitoring.setTargets('terminal', []));
const closeMonitor = async () => {
  monitorOpen.value = false;
  monitorOverride.value = null;
  await nextTick();
  document.getElementById('terminal-monitor-toggle')?.focus();
};
const toggleMonitor = () => {
  if (monitorOpen.value) return closeMonitor();
  monitorOverride.value = null;
  monitorOpen.value = true;
};

const openingFiles = ref(false);
const filesError = ref('');

const openPath = (id: string, path: string) => {
  if (activeId.value === id) void openFiles(path);
};

const openFilesForSsh = async (
  sshSession: WorkspaceSession & { kind: 'ssh' },
  options?: { path?: string; splitAnchorId?: string },
) => {
  if (sshSession.status !== 'connected' || !sshSession.connection.id || openingFiles.value) return;
  if (!options?.splitAnchorId) {
    const existing = sessionStore.filesSessions.find(s => s.parentSshSessionId === sshSession.id);
    if (existing) {
      if (options?.path) existing.requestedFile = { path: options.path };
      await selectPane(existing.id);
      return;
    }
  }
  openingFiles.value = true;
  filesError.value = '';
  const id = ulid();
  try {
    await invoke('sftp_attach', { tab: id, sessionId: sshSession.id });
    const endpoint =
      sshSession.effectiveEndpoint ||
      (sshSession.username || sshSession.connection.username
        ? `${sshSession.username || sshSession.connection.username}@${sshSession.connection.host}:${sshSession.connection.port}`
        : `${sshSession.connection.host}:${sshSession.connection.port}`);
    const target: Omit<FilesSession, 'id' | 'tabId' | 'status'> = {
      kind: 'files',
      hostId: sshSession.hostId,
      hostName: sshSession.hostName || sshSession.connection.name,
      environment: sshSession.environment ?? sshSession.connection.environment ?? null,
      connectionId: sshSession.connection.id,
      connectionLabel: sshSession.connectionLabel,
      account: sshSession.username || sshSession.connection.username,
      effectiveEndpoint: endpoint,
      routeSummary: sshSession.routeSummary || 'Direct',
      parentSshSessionId: sshSession.id,
      requestedFile: options?.path ? { path: options.path } : undefined,
    };
    const openedId = options?.splitAnchorId
      ? sessionStore.splitWithTarget(options.splitAnchorId, 'side', target, id)
      : sessionStore.openTabWithMeta(target, id);
    if (!openedId) {
      await invoke('sftp_detach', { tab: id }).catch(() => {});
      toast.error(t('sessions.limit'));
      return;
    }
    sessionStore.update(id, 'connected');
    await nextTick();
    const tabBtn = document.getElementById(`files-tab-${id}`);
    tabBtn?.focus();
    tabBtn?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  } catch (error) {
    filesError.value = sftpError(error, key => (te(key) ? t(key) : key));
  } finally {
    openingFiles.value = false;
  }
};

const openFiles = async (path?: string, splitAnchorId?: string) => {
  const session = activeSshSession.value;
  if (!session) return;
  await openFilesForSsh(session, { path, splitAnchorId });
};

const openQuickDesktop = (splitAnchorId?: string) => {
  const ssh = activeSshSession.value;
  const profile = blankDesktopProfile();
  const target = {
    kind: 'vnc' as const,
    hostName: t('desktop.open'),
    account: '',
    effectiveEndpoint: '',
    routeSummary: ssh?.status === 'connected' ? `SSH · ${ssh.connection.name}` : 'Direct',
    profile,
    parentSshSessionId: ssh?.status === 'connected' ? ssh.id : undefined,
    viewOnly: false,
    windowMode: 'embedded' as const,
    detachedWindowLabel: null,
    displayWindows: [],
    autoConnect: false,
    quickConnect: true,
  };
  const openedId = splitAnchorId
    ? sessionStore.splitWithTarget(splitAnchorId, 'side', target)
    : sessionStore.openTabWithMeta(target);
  if (!openedId) {
    toast.error(t('sessions.limit'));
    return;
  }
  void nextTick(() => {
    const btn = document.getElementById(`desktop-tab-${openedId}`);
    btn?.focus();
  });
};

const openDesktopAlongside = (anchorId: string) => {
  const anchor = byId.value.get(anchorId);
  if (anchor?.kind === 'ssh' && anchor.hostId) {
    const host = hostStore.hostRecords.find(h => h.id === anchor.hostId);
    const desktopConn = host?.connections.find(
      c => (c.protocol === 'rdp' || c.protocol === 'vnc') && !c.repairIssue,
    );
    if (host && desktopConn) {
      splitWithSaved(anchorId, 'side', host, desktopConn);
      return;
    }
  }
  openQuickDesktop(anchorId);
};

// Quick SSH one-off dialog (never auto-saved unless checkbox ticked)
const quickSshOpen = ref(false);
const quickSsh = reactive({ host: '', port: 22, username: '', saveToHosts: false });
const openQuickSshDialog = () => {
  quickSsh.host = '';
  quickSsh.port = 22;
  quickSsh.username = '';
  quickSsh.saveToHosts = false;
  quickSshOpen.value = true;
};
const submitQuickSsh = async () => {
  const host = quickSsh.host.trim();
  const username = quickSsh.username.trim();
  if (!host || !username) return;
  quickSshOpen.value = false;
  if (quickSsh.saveToHosts) {
    const id = ulid();
    const connId = ulid();
    const record: HostRecord = {
      id,
      name: host,
      address: host,
      environment: null,
      group: null,
      tags: [],
      color: null,
      icon: null,
      favorite: false,
      managedDeviceId: null,
      revision: 1,
      updatedAt: Date.now(),
      connections: [
        {
          id: connId,
          hostId: id,
          label: '',
          protocol: 'ssh',
          hostOverride: null,
          effectiveHost: host,
          port: quickSsh.port || 22,
          username,
          secretId: null,
          authMethod: 'password',
          identityFile: null,
          agentSocket: null,
          agentIdentity: null,
          routeHops: [],
          useSystemProxy: false,
          keepaliveSeconds: null,
          sshOptions: [],
          aiPrompt: null,
          aiPermissions: null,
          desktopTls: false,
          desktopResolution: '1920x1080',
          desktopSshConnectionId: null,
          desktopPreferences: defaultDesktopPreferences(),
          repairIssue: null,
          revision: 1,
          updatedAt: Date.now(),
        },
      ],
    };
    try {
      const saved = await hostStore.saveHostRecord(record);
      launchSavedConnection(saved, saved.connections[0], {
        allHosts: hostStore.hostRecords,
        secrets: secretStore.secrets,
      });
      return;
    } catch {
      toast.error(t('home.saveFailed'));
    }
  }
  const opened = sessionStore.openTabWithMeta({
    kind: 'ssh',
    connection: {
      name: host,
      host,
      port: quickSsh.port || 22,
      username,
      secretId: null,
      authMethod: 'password',
      routeHops: [],
      useSystemProxy: false,
      tags: [],
      sshOptions: [],
    },
    hostName: host,
    effectiveEndpoint: `${username}@${host}:${quickSsh.port || 22}`,
    routeSummary: 'Direct',
  });
  if (!opened) toast.error(t('sessions.limit'));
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
  sessionTools.filter(item => item.id === 'activity' || assistantProvider.value),
);
const toolOptions = computed(() =>
  tools.value.map(item => ({ id: item.id, label: t(item.label) })),
);
const activeTool = computed(() => (assistantProvider.value ? tool.value : 'activity'));
const forwarding = useTemplateRef<InstanceType<typeof ForwardingDialog>>('forwarding');
type TerminalPane = InstanceType<typeof TerminalPaneView>;
type DesktopPane = InstanceType<typeof RemoteDesktop>;
const terminals = shallowReactive(new Map<string, TerminalPane>());
const desktops = shallowReactive(new Map<string, DesktopPane>());
const registerTerminal = (id: string, element: unknown) => {
  if (element) terminals.set(id, element as TerminalPane);
  else terminals.delete(id);
};
const registerDesktop = (id: string, element: unknown) => {
  if (element) desktops.set(id, element as DesktopPane);
  else desktops.delete(id);
};
const terminalFor = (id: string) => terminals.get(id);
const activeTerminal = computed(() => terminalFor(activeId.value));
const shortcutHint = (id: TerminalShortcut) =>
  [t(shortcutActionKey(id)), shortcutLabel(app.shortcutBindings[id])].filter(Boolean).join(' · ');

const eligibleBroadcast = computed(() =>
  activeTab.value ? sessionStore.eligibleBroadcastPanes(activeTab.value.id) : [],
);
const hasEligibleBroadcast = computed(() => eligibleBroadcast.value.length >= 2);
const canBroadcast = computed(
  () =>
    hasEligibleBroadcast.value &&
    eligibleBroadcast.value.every(session => session.status === 'connected'),
);
const hasSplits = computed(() => typeof activeTab.value?.tree === 'object');
const activeTabHasTerminal = computed(() =>
  Boolean(
    activeTab.value &&
    terminalPanes(activeTab.value.tree).some(p => isTerminalSession(byId.value.get(p.id))),
  ),
);

const recordingLabel = computed(() =>
  activeTerminal.value?.recordingPath
    ? 'terminalExperience.stopRecording'
    : 'terminalExperience.startRecording',
);
const byId = computed(() => new Map(sessions.value.map(session => [session.id, session])));

const sessionName = (session?: WorkspaceSession) => {
  if (!session) return '';
  if (session.kind === 'local') return localShellName(session.shell, t);
  if (session.kind === 'ssh') {
    const base = session.connection.name;
    return session.tmux ? base + ' · tmux ' + session.tmux.name : base;
  }
  if (session.kind === 'files') return session.hostName;
  return session.hostName || session.effectiveEndpoint || t('desktop.open');
};

const activeTargetEndpoint = computed(() => {
  const s = activeSession.value;
  if (!s) return '';
  if (s.kind === 'local') return sessionName(s);
  if (s.kind === 'ssh') {
    if (s.effectiveEndpoint) return s.effectiveEndpoint;
    const user = s.username || s.connection.username;
    return user ? `${user}@${s.connection.host}` : s.connection.host;
  }
  return s.effectiveEndpoint || s.hostName;
});

const activeTargetRoute = computed(() => {
  const s = activeSession.value;
  if (!s || s.kind === 'local') return '';
  return s.routeSummary || '';
});

const activeSessionMcpShared = computed(() =>
  Boolean(activeSshSession.value && mcpState.value.shared.includes(activeSshSession.value.id)),
);

const revokingSessions = reactive(new Set<string>());
const revokingShare = computed(() => revokingSessions.has(activeSshSession.value?.id ?? ''));
const revokeActiveSessionShare = async () => {
  const session = activeSshSession.value;
  if (!session?.connection.id || revokingSessions.has(session.id)) return;
  revokingSessions.add(session.id);
  try {
    await setTerminalSharing(session.connection.id, session.id, false);
  } catch {
    toast.error(t('mcp.saveFailed'));
  } finally {
    revokingSessions.delete(session.id);
  }
};

const desktopAddress = (session: DesktopSession) => {
  if (session.quickConnect) return session.effectiveEndpoint;
  const address = formatEndpoint(session.profile.host, session.profile.port);
  return session.profile.sshHostId ? address + ' · SSH' : address;
};

const tabViews = computed(() =>
  tabs.value.map(tab => {
    const paneList = terminalPanes(tab.tree)
      .map(p => byId.value.get(p.id))
      .filter((s): s is WorkspaceSession => Boolean(s));
    const single = paneList.length === 1 ? paneList[0] : undefined;
    if (single?.kind === 'files') {
      const name = single.hostName;
      return {
        id: tab.id,
        focusedId: tab.focusedId,
        name,
        icon: 'files' as const,
        buttonId: `files-tab-${single.id}`,
        ariaLabel: t('files.forHost', { name }),
        closeLabel: t('files.closeTab', { name }),
      };
    }
    if (single && isDesktopSession(single)) {
      const name = single.hostName || t('desktop.open');
      return {
        id: tab.id,
        focusedId: tab.focusedId,
        name,
        icon: single.kind,
        desktop: single,
        address: desktopAddress(single),
        buttonId: `desktop-tab-${single.id}`,
        ariaLabel: t('desktop.forHost', { name }),
        closeLabel: t('desktop.closeTab', { name }),
      };
    }
    const focused = byId.value.get(tab.focusedId) ?? paneList[0];
    const distinctParts = Array.from(
      new Set(
        paneList
          .map(s =>
            s.kind === 'files'
              ? 'Files'
              : isDesktopSession(s)
                ? s.kind.toUpperCase()
                : sessionName(s),
          )
          .filter(Boolean),
      ),
    );
    const name =
      distinctParts.length > 1
        ? distinctParts.slice(0, 3).join(' + ')
        : (distinctParts[0] ?? sessionName(focused));
    return {
      id: tab.id,
      focusedId: tab.focusedId,
      name,
      icon: focused.kind,
      buttonId: `session-tab-${tab.id}`,
      ariaLabel: undefined,
      closeLabel: t('sessions.closeTab', { name }),
    };
  }),
);

const sessionTabsRef = ref<HTMLElement | null>(null);
watch(
  [
    () => activeTab.value?.id,
    () => activeSession.value?.status,
    () => activeSession.value?.id,
    isPageActive,
  ],
  async () => {
    if (!isPageActive.value || !desktopActive.value) return;
    await nextTick();
    sessionTabsRef.value?.querySelector('.session-tab[data-active="true"]')?.scrollIntoView({
      inline: 'nearest',
      block: 'nearest',
    });
  },
  { flush: 'post' },
);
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
    () => tabViews.value.map(v => v.id + v.name + v.icon + (v.address ?? '')).join(),
  ],
  copyBorderRadius: true,
});

const panes = computed(() =>
  tabs.value.flatMap(tab => {
    const isMax = Boolean(tab.maximizedId);
    const items = terminalPanes(tab.tree);
    return items.flatMap(({ id, bounds }, index) => {
      const session = byId.value.get(id);
      if (!session) return [];
      const visible = tab.id === activeTab.value?.id && (!isMax || tab.maximizedId === id);
      const effectiveBounds =
        isMax && tab.maximizedId === id ? { left: 0, top: 0, width: 100, height: 100 } : bounds;
      return [
        {
          session,
          number: index + 1,
          split: typeof tab.tree !== 'string',
          visible,
          bounds: effectiveBounds,
          style: {
            left: `${effectiveBounds.left}%`,
            top: `${effectiveBounds.top}%`,
            width: `${effectiveBounds.width}%`,
            height: `${effectiveBounds.height}%`,
          },
        },
      ];
    });
  }),
);

const activeSeparators = computed(() => {
  const tab = activeTab.value;
  if (!tab || tab.maximizedId || typeof tab.tree === 'string') return [];
  return splitSeparators(tab.tree);
});

const separatorStyle = (sep: SplitSeparator) => {
  if (sep.direction === 'side') {
    const left = sep.bounds.left + sep.bounds.width * sep.ratio;
    return {
      left: `calc(${left}% - 3px)`,
      top: `${sep.bounds.top}%`,
      width: '6px',
      height: `${sep.bounds.height}%`,
    };
  }
  const top = sep.bounds.top + sep.bounds.height * sep.ratio;
  return {
    left: `${sep.bounds.left}%`,
    top: `calc(${top}% - 3px)`,
    width: `${sep.bounds.width}%`,
    height: '6px',
  };
};

const terminalBody = useTemplateRef<HTMLElement>('terminalBody');
const { width: terminalWidth, height: terminalHeight } = useElementSize(terminalBody);

const startSplitResize = (event: PointerEvent, sep: SplitSeparator) => {
  const tab = activeTab.value;
  const body = terminalBody.value;
  if (!tab || !body || event.button !== 0) return;
  event.preventDefault();
  const rect = body.getBoundingClientRect();
  const onMove = (moveEvent: PointerEvent) => {
    if (sep.direction === 'side') {
      const nodeLeftPx = rect.left + (rect.width * sep.bounds.left) / 100;
      const nodeWidthPx = (rect.width * sep.bounds.width) / 100;
      if (nodeWidthPx > 0) {
        sessionStore.resizeSplit(tab.id, sep.path, (moveEvent.clientX - nodeLeftPx) / nodeWidthPx);
      }
    } else {
      const nodeTopPx = rect.top + (rect.height * sep.bounds.top) / 100;
      const nodeHeightPx = (rect.height * sep.bounds.height) / 100;
      if (nodeHeightPx > 0) {
        sessionStore.resizeSplit(tab.id, sep.path, (moveEvent.clientY - nodeTopPx) / nodeHeightPx);
      }
    }
  };
  const onUp = () => {
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
    window.removeEventListener('pointercancel', onUp);
  };
  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
  window.addEventListener('pointercancel', onUp);
};

const handleSplitKeydown = (event: KeyboardEvent, sep: SplitSeparator) => {
  const tab = activeTab.value;
  if (!tab) return;
  const step = event.shiftKey ? 0.1 : 0.05;
  if (
    (sep.direction === 'side' && event.key === 'ArrowLeft') ||
    (sep.direction === 'below' && event.key === 'ArrowUp')
  ) {
    event.preventDefault();
    sessionStore.resizeSplit(tab.id, sep.path, sep.ratio - step);
  } else if (
    (sep.direction === 'side' && event.key === 'ArrowRight') ||
    (sep.direction === 'below' && event.key === 'ArrowDown')
  ) {
    event.preventDefault();
    sessionStore.resizeSplit(tab.id, sep.path, sep.ratio + step);
  }
};

const panePrimaryLabel = (session: WorkspaceSession, number: number) => {
  if (session.kind === 'files') return `Files · ${session.hostName}`;
  if (isDesktopSession(session)) return `${session.kind.toUpperCase()} · ${session.hostName}`;
  return t('terminalExperience.pane', { number });
};

const paneSecondaryLabel = (session: WorkspaceSession) => {
  if (session.kind === 'files') return session.effectiveEndpoint;
  if (isDesktopSession(session))
    return session.status === 'connected' ? '' : desktopAddress(session);
  if (session.kind === 'ssh') return session.effectiveEndpoint || session.connection.host;
  return '';
};

const paneEnvironment = (session: WorkspaceSession) =>
  session.kind === 'local' ? null : (session.environment ?? null);

const paneSiblingId = (tabId: string, paneId: string) => {
  const tab = tabs.value.find(item => item.id === tabId);
  if (!tab) return undefined;
  return terminalPanes(tab.tree).find(p => p.id !== paneId)?.id;
};

const otherTabsFor = (tabId: string) => tabViews.value.filter(tab => tab.id !== tabId);

// Restoring the layout creates new pane IDs. Bind each restored browser to
// its authenticated parent before mounting FileBrowser (which lists on mount).
const attachingFiles = new Set<string>();
const attachRestoredFiles = async (files: FilesSession) => {
  if (attachingFiles.has(files.id)) return;
  const parent = byId.value.get(files.parentSshSessionId);
  if (parent?.status === 'connecting') return;
  attachingFiles.add(files.id);
  try {
    if (
      parent?.kind !== 'ssh' ||
      parent.status !== 'connected' ||
      parent.connection.id !== files.connectionId
    )
      throw new Error('SFTP_SESSION_CLOSED');
    await invoke('sftp_attach', { tab: files.id, sessionId: parent.id });
    if (!byId.value.has(files.id)) {
      await invoke('sftp_detach', { tab: files.id });
      return;
    }
    files.effectiveEndpoint = parent.effectiveEndpoint || files.effectiveEndpoint;
    files.routeSummary = parent.routeSummary || files.routeSummary;
    sessionStore.update(files.id, 'connected');
  } catch (error) {
    sessionStore.update(files.id, 'error', {
      error: sftpError(error, key => (te(key) ? t(key) : key)),
    });
  } finally {
    attachingFiles.delete(files.id);
  }
};
watchEffect(() => {
  for (const files of sessionStore.filesSessions) {
    if (files.restoreKind && files.status === 'connecting') void attachRestoredFiles(files);
  }
});

const filesShellContext = (files: FilesSession): TargetContextMatch => {
  const parent = sessionStore.sshSessions.find(s => s.id === files.parentSshSessionId);
  if (!parent) return { state: 'unknown' };
  const hintHost = parent.shellHintHost;
  const hintUser = parent.shellHintUser;
  if (!hintHost && !hintUser) return { state: 'matched' };
  if (hintHost === 'unverified') return { state: 'unknown' };
  return evaluateShellTargetContext(
    parent.connection.host,
    parent.username || parent.connection.username,
    hintHost,
    hintUser,
  );
};

// Saved connections list for New Session (+) menu and Split With menu
const newMenuQuery = ref('');
const allSavedEntries = computed(() =>
  hostStore.hostRecords.flatMap(host =>
    host.connections.map(conn => {
      const summary = buildTargetSummary(host, conn, hostStore.hostRecords, secretStore.secrets);
      const suffix = conn.label.trim() || summary.account;
      return {
        host,
        conn,
        title: suffix ? `${host.name} · ${suffix}` : host.name,
        searchText: [
          host.name,
          host.address,
          host.environment ?? '',
          conn.label,
          conn.protocol,
          summary.account,
          summary.effectiveEndpoint,
          summary.routeSummary,
        ]
          .join(' ')
          .toLowerCase(),
      };
    }),
  ),
);
const filteredSavedEntries = computed(() => {
  const q = newMenuQuery.value.trim().toLowerCase();
  return q ? allSavedEntries.value.filter(e => e.searchText.includes(q)) : allSavedEntries.value;
});
const otherSavedForSplit = computed(() => {
  const active = activeSession.value;
  const activeConnId =
    active?.kind === 'ssh'
      ? active.connection.id
      : active && isDesktopSession(active)
        ? active.connectionId
        : undefined;
  return allSavedEntries.value.filter(e => e.conn.id !== activeConnId && !e.conn.repairIssue);
});

const minPaneWidth = 160;
const minPaneHeight = 96;
const gridMinimum = computed(() => {
  const bounds = panes.value
    .filter(pane => pane.split && pane.visible && pane.session.tabId === activeTab.value?.id)
    .map(pane => pane.bounds);
  if (!bounds.length) return undefined;
  return {
    minWidth: `${Math.ceil(Math.max(...bounds.map(pane => (minPaneWidth * 100) / pane.width)))}px`,
    minHeight: `${Math.ceil(Math.max(...bounds.map(pane => (minPaneHeight * 100) / pane.height)))}px`,
  };
});
const canSplit = (direction: SplitDirection) => {
  if (sessions.value.length >= MAX_WORKSPACE_SESSIONS) return false;
  const pane = panes.value.find(entry => entry.session.id === activeId.value);
  if (!pane) return false;
  return direction === 'side'
    ? (terminalWidth.value * pane.bounds.width) / 200 >= minPaneWidth
    : (terminalHeight.value * pane.bounds.height) / 200 >= minPaneHeight;
};
const insertCommand = (command: string) => activeTerminal.value?.insertCommand(command) ?? false;

// Broadcast is strictly terminal-only: desktops, Files, and assistant inputs never receive it.
const broadcast = (id: string, data: string) => {
  if (id !== activeId.value || !activeTab.value?.broadcast || !canBroadcast.value) return;
  eligibleBroadcast.value
    .filter(session => session.id !== id)
    .forEach(session => terminalFor(session.id)?.receiveBroadcast(data));
};

const selectPane = async (id: string) => {
  sessionStore.activate(id);
  await nextTick();
  const s = byId.value.get(id);
  if (isTerminalSession(s)) terminalFor(id)?.focus();
  else if (isDesktopSession(s)) desktops.get(id)?.focus();
};

const split = async (direction: SplitDirection) => {
  if (!canSplit(direction)) return;
  sessionStore.split(direction);
  await nextTick();
  activeTerminal.value?.focus();
};

const splitWithSaved = (
  anchorId: string,
  direction: SplitDirection,
  host: HostRecord,
  conn: ConnectionRecord,
) => {
  const result = launchSavedConnection(host, conn, {
    splitFrom: { paneId: anchorId, direction },
    allHosts: hostStore.hostRecords,
    secrets: secretStore.secrets,
  });
  if (result.kind === 'limit_reached') toast.error(t('sessions.limit'));
  else if (result.kind === 'repair_required')
    toast.error(t('home.repairHelp', { issue: result.issue }));
  else if (result.kind === 'ssh_tunnel_required') {
    toast.error(t('desktop.errors.VNC_SSH'));
  }
};

let openedWithMenu = false;
const openSavedFromMenu = (host: HostRecord, conn: ConnectionRecord) => {
  const result = launchSavedConnection(host, conn, {
    newSession: true,
    allHosts: hostStore.hostRecords,
    secrets: secretStore.secrets,
  });
  openedWithMenu = result.kind === 'opened' || result.kind === 'focused';
  if (result.kind === 'limit_reached') toast.error(t('sessions.limit'));
  else if (result.kind === 'repair_required')
    toast.error(t('home.repairHelp', { issue: result.issue }));
  else if (result.kind === 'ssh_tunnel_required') {
    toast.error(t('desktop.errors.VNC_SSH'));
  }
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

// Same-host shortcuts from desktop toolbar (SSH, Add SSH, Files, Monitoring) without disturbing desktop
const hostHasSsh = (hostId?: string) => {
  if (!hostId) return false;
  const host = hostStore.hostRecords.find(h => h.id === hostId);
  return Boolean(host?.connections.some(c => c.protocol === 'ssh' && !c.repairIssue));
};

type SshPickerState = {
  host: HostRecord;
  connections: ConnectionRecord[];
  desktopSession: DesktopSession;
  action: 'ssh' | 'files' | 'monitoring';
};
const sshPicker = ref<SshPickerState | null>(null);

const runDesktopHostSshAction = async (
  desktop: DesktopSession,
  host: HostRecord,
  conn: ConnectionRecord,
  action: 'ssh' | 'files' | 'monitoring',
) => {
  if (action === 'ssh') {
    splitWithSaved(desktop.id, 'side', host, conn);
    return;
  }
  if (action === 'monitoring') {
    const summary = buildTargetSummary(host, conn, hostStore.hostRecords, secretStore.secrets);
    const liveSsh = sessionStore.sshSessions.find(
      s => s.connection.id === conn.id && s.status === 'connected',
    );
    monitorOverride.value = {
      connectionId: conn.id,
      sessionId: liveSsh?.id,
      label: summary.effectiveEndpoint,
    };
    monitorOpen.value = true;
    return;
  }
  // Files over SSH
  const liveSsh = sessionStore.sshSessions.find(
    s => s.connection.id === conn.id && s.status === 'connected',
  );
  if (liveSsh) {
    await openFilesForSsh(liveSsh, { splitAnchorId: desktop.id });
  } else {
    // Open the SSH session alongside first so Files has an active transport.
    splitWithSaved(desktop.id, 'side', host, conn);
    toast.info(t('files.errors.SFTP_SESSION_CLOSED'));
  }
};

const handleDesktopSameHost = (
  desktop: DesktopSession,
  kind: 'ssh' | 'add-ssh' | 'files' | 'monitoring',
) => {
  const host = hostStore.hostRecords.find(h => h.id === desktop.hostId);
  if (!host) return;
  if (kind === 'add-ssh') {
    hostEditor.value?.open(host, { addProtocol: 'ssh' });
    return;
  }
  const sshConns = host.connections.filter(c => c.protocol === 'ssh' && !c.repairIssue);
  if (!sshConns.length) {
    hostEditor.value?.open(host, { addProtocol: 'ssh' });
    return;
  }
  if (sshConns.length === 1) {
    void runDesktopHostSshAction(desktop, host, sshConns[0], kind);
    return;
  }
  sshPicker.value = { host, connections: sshConns, desktopSession: desktop, action: kind };
};

const chooseSshForDesktopAction = (conn: ConnectionRecord) => {
  const state = sshPicker.value;
  sshPicker.value = null;
  if (!state) return;
  void runDesktopHostSshAction(state.desktopSession, state.host, conn, state.action);
};

const openEditorForHintHost = (hintHost: string) => {
  hostEditor.value?.open(undefined, { prefillAddress: hintHost, addProtocol: 'ssh' });
};

// Dependency-aware close / disconnect for shared SSH transports
type DisconnectConfirmState = {
  kind: 'pane' | 'tab';
  id: string;
  targetLabel: string;
  desktops: number;
  forwards: number;
  files: number;
  mcpShared: boolean;
};
const disconnectConfirm = ref<DisconnectConfirmState | null>(null);

const inspectSshDependents = async (sshSessionsToClose: WorkspaceSession[]) => {
  let desktops = 0;
  let forwards = 0;
  let files = 0;
  let mcpShared = false;
  const closingIds = new Set(sshSessionsToClose.map(s => s.id));
  for (const s of sshSessionsToClose) {
    if (s.kind !== 'ssh' || s.status !== 'connected') continue;
    files += sessionStore.filesSessions.filter(
      f => f.parentSshSessionId === s.id && !closingIds.has(f.id),
    ).length;
    const visibleDesktops = sessionStore.desktopSessions.filter(
      d => d.parentSshSessionId === s.id && d.status === 'connected' && !closingIds.has(d.id),
    ).length;
    if (mcpState.value.shared.includes(s.id)) mcpShared = true;
    const nativeDeps = isTauri()
      ? await invoke<{
          tunneledDesktops: string[];
          runningForwards: number;
          sharedMcp: boolean;
        }>('ssh_session_dependents', { sessionId: s.id }).catch(() => null)
      : null;
    desktops += Math.max(visibleDesktops, nativeDeps?.tunneledDesktops.length ?? 0);
    forwards += nativeDeps?.runningForwards ?? 0;
    if (nativeDeps?.sharedMcp) mcpShared = true;
  }
  return { desktops, forwards, files, mcpShared };
};

const executeClosePane = async (id: string) => {
  const wasActive = activeId.value === id;
  const session = byId.value.get(id);
  sessionStore.close(id);
  if (session?.kind === 'files') {
    await invoke('sftp_detach', { tab: id }).catch(error => {
      filesError.value = sftpError(error, key => (te(key) ? t(key) : key));
    });
  }
  void restoreAfterClose(wasActive);
};

const executeCloseTab = async (id: string) => {
  const wasActive = activeTab.value?.id === id;
  const tabSessions = sessions.value.filter(s => s.tabId === id);
  sessionStore.closeTab(id);
  for (const s of tabSessions) {
    if (s.kind === 'files') {
      await invoke('sftp_detach', { tab: s.id }).catch(error => {
        filesError.value = sftpError(error, key => (te(key) ? t(key) : key));
      });
    }
  }
  void restoreAfterClose(wasActive);
};

const requestClosePane = async (id: string) => {
  const session = byId.value.get(id);
  if (session?.kind === 'ssh' && session.status === 'connected') {
    const deps = await inspectSshDependents([session]);
    if (deps.desktops || deps.forwards || deps.files || deps.mcpShared) {
      disconnectConfirm.value = {
        kind: 'pane',
        id,
        targetLabel: session.effectiveEndpoint || session.connection.name,
        ...deps,
      };
      return;
    }
  }
  await executeClosePane(id);
};

const requestCloseTab = async (id: string) => {
  const tabSessions = sessions.value.filter(s => s.tabId === id);
  const sshList = tabSessions.filter(s => s.kind === 'ssh' && s.status === 'connected');
  if (sshList.length) {
    const deps = await inspectSshDependents(sshList);
    if (deps.desktops || deps.forwards || deps.files || deps.mcpShared) {
      disconnectConfirm.value = {
        kind: 'tab',
        id,
        targetLabel: sshList.map(s => sessionName(s)).join(', '),
        ...deps,
      };
      return;
    }
  }
  await executeCloseTab(id);
};

const confirmDisconnect = async () => {
  const req = disconnectConfirm.value;
  disconnectConfirm.value = null;
  if (!req) return;
  if (req.kind === 'pane') await executeClosePane(req.id);
  else await executeCloseTab(req.id);
};

// Layout restore on empty Sessions page
const restorePreviousLayout = async () => {
  await Promise.all([
    hostStore.fetchConnections().catch(() => {}),
    secretStore.loadSecrets().catch(() => {}),
    refreshLocalShells().catch(() => {}),
  ]);
  sessionStore.restoreLayout(hostStore.hostRecords, localShells.value);
};

const restoreSkippedNotice = computed(() => {
  const report = sessionStore.lastRestoreReport;
  if (!report || !report.skipped) return '';
  return t('continuity.skipped', report.skipped);
});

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
  void refreshMcp().catch(() => {});
  void hostStore.fetchConnections().catch(() => {});
});
const canReconnect = computed(
  () =>
    isTerminalSession(activeSession.value) &&
    (activeSession.value.status === 'disconnected' || activeSession.value.status === 'error'),
);
const reconnectLabel = computed(() =>
  activeSession.value?.kind === 'local' ? 'localTerminal.restart' : 'sessions.reconnect',
);
const restoreAfterClose = async (wasActive: boolean) => {
  await nextTick();
  if (!activeId.value) document.getElementById('terminal-browse-hosts')?.focus();
  else if (wasActive) {
    const s = byId.value.get(activeId.value);
    if (isTerminalSession(s)) activeTerminal.value?.focus();
    else if (isDesktopSession(s)) desktops.get(activeId.value)?.focus();
    else {
      const activeView = tabViews.value.find(v => v.id === activeTab.value?.id);
      if (activeView) document.getElementById(activeView.buttonId)?.focus();
    }
  } else {
    const activeView = tabViews.value.find(v => v.id === activeTab.value?.id);
    if (activeView) document.getElementById(activeView.buttonId)?.focus();
  }
};

type PasteRequest = { id: string; target: string; text?: string; commandMode: boolean };
const pasteRequest = shallowRef<PasteRequest>();
const clipboardError = ref<{ id: string; message: string }>();
const pasteTargetId = computed(() =>
  route.name === 'Terminal' &&
  isTerminalSession(activeSession.value) &&
  activeSession.value.status === 'connected'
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
    if (!text) {
      cancelPaste();
      return;
    }
    if (!request.commandMode) {
      await terminalFor(id)?.flushPendingOutput();
      if (pasteRequest.value !== request) return;
    }
    if (request.commandMode !== terminalFor(id)?.commandMode) return cancelPaste();
    if (!request.commandMode && /[\r\n]/.test(text)) {
      pasteDialogTarget = id;
      pasteRequest.value = { ...request, text };
    } else {
      cancelPaste();
      terminalFor(id)?.pasteClipboard(text);
    }
  } catch {
    if (pasteRequest.value !== request) return;
    cancelPaste();
    clipboardError.value = { id, message: 'terminalShortcuts.pasteFailed' };
  }
};

const cycleTabs = async (direction: 1 | -1) => {
  const tabsInOrder = tabViews.value;
  if (tabsInOrder.length < 2) return;
  const id = activeTab.value?.id;
  const index = tabsInOrder.findIndex(tab => tab.id === id);
  if (index === -1) return;
  const target = tabsInOrder[(index + direction + tabsInOrder.length) % tabsInOrder.length];
  await selectPane(target.focusedId);
  const button = document.getElementById(target.buttonId);
  const targetSession = byId.value.get(target.focusedId);
  if (!isTerminalSession(targetSession)) button?.focus();
  button?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
};
const closeActiveTab = () => {
  if (activeTab.value) void requestCloseTab(activeTab.value.id);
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
    ...(touchTerminal ? [] : [action('desktop', 'desktop.open', () => openQuickDesktop())]),
    shortcut('close-tab', closeActiveTab),
    shortcut('next-tab', () => cycleTabs(1)),
    shortcut('previous-tab', () => cycleTabs(-1)),
  ];
  const session = activeSession.value;
  if (!session || !isTerminalSession(session)) {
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
      ? [
          action('close-pane', 'terminalExperience.closeActivePane', () =>
            requestClosePane(session.id),
          ),
        ]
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

const latestSavedSsh = (session: TerminalSession) => {
  if (session.kind !== 'ssh' || !session.connection.id) return undefined;
  for (const host of hostStore.hostRecords) {
    const conn = host.connections.find(c => c.id === session.connection.id);
    if (conn) {
      if (conn.repairIssue) {
        toast.error(t('home.repairHelp', { issue: conn.repairIssue }));
        return null;
      }
      return connectionToSshConnection(host, conn);
    }
  }
  return hostStore.connections.find(c => c.id === session.connection.id);
};

const openPlain = () => {
  const session = activeSshSession.value;
  if (!session) return;
  const host = latestSavedSsh(session);
  if (host === null) return;
  const resolved = host ?? session.connection;
  if (session.status === 'connected') {
    if (!sessionStore.open(resolved, true)) toast.error(t('sessions.limit'));
  } else sessionStore.reconnect(session.id, resolved, 'plain');
};
function reconnect() {
  const session = activeSession.value;
  if (!session || !isTerminalSession(session)) return;
  const saved = latestSavedSsh(session);
  if (saved === null) return;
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

.restore-card {
  display: grid;
  gap: 8px;
  padding: 12px 16px;
  margin-bottom: 12px;
  border: 1px solid hsl(var(--border));
  border-radius: 8px;
  background: hsl(var(--surface));
}

.restore-notice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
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
  max-width: 190px;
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

.session-identity {
  display: flex;
  flex: 1 1 250px;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.session-target-summary {
  display: flex;
  flex: 0 1 auto;
  flex-wrap: nowrap;
  align-items: center;
  gap: 6px;
  min-width: 0;
  overflow: hidden;
}

.session-target-endpoint {
  min-width: 0;
  flex: 0 1 auto;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.session-target-route {
  min-width: 0;
  flex: 0 2 auto;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.session-header strong {
  font-weight: 600;
}

.session-actions {
  display: flex;
  flex-shrink: 0;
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
  background: hsl(var(--background));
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
  background: hsl(var(--background));
}
.terminal-pane[data-kind='ssh'],
.terminal-pane[data-kind='local'] {
  background: hsl(var(--terminal-background));
}
.terminal-pane[data-split='true'] {
  border: 1px solid hsl(var(--border));
}
.pane-header {
  display: flex;
  min-width: 0;
  min-height: 30px;
  align-items: center;
  gap: 4px;
  border-block-end: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  padding-inline: 4px;
}
.terminal-pane:is([data-kind='rdp'], [data-kind='vnc']) .pane-title-btn {
  flex-shrink: 1;
}
.pane-title-btn {
  min-width: 0;
  max-width: 100%;
  justify-content: flex-start;
  flex-shrink: 0;
}
.pane-endpoint {
  min-width: 0;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
}
.pane-header-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  margin-inline-start: auto;
  flex-shrink: 0;
}
.terminal-pane[data-focused='true'] .pane-header {
  border-block-end-color: hsl(var(--ring));
  background: hsl(var(--accent));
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
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
}

.split-separator {
  position: absolute;
  z-index: 6;
  background: transparent;
}
.split-separator--side {
  cursor: col-resize;
}
.split-separator--below {
  cursor: row-resize;
}
.split-separator:hover,
.split-separator:focus-visible {
  background: hsl(var(--ring) / 0.45);
  outline: none;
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

.dock-scope-strip {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 10px;
  border-bottom: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  font-size: 12px;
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

.picker-option {
  display: grid;
  gap: 2px;
  padding: 8px 10px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--card));
  text-align: start;
}

.picker-option:hover {
  background: var(--list-hover-bg);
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
