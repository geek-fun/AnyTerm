<template>
  <section class="home-page">
    <Teleport v-if="isPageActive" to="#app-main-bar-actions" defer>
      <div class="home-actions">
        <div class="search">
          <Search :size="14" aria-hidden="true" />
          <Input
            v-model="query"
            type="search"
            class="h-7 text-xs"
            :placeholder="$t('home.search')"
            :aria-label="$t('home.search')"
            aria-controls="home-hosts"
          />
        </div>
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button
              id="home-add-item"
              type="button"
              size="icon-sm"
              class="add-menu-trigger h-7 w-7"
              :aria-label="$t('home.addItem')"
              :title="$t('hostLibrary.hostActions')"
            >
              <Plus :size="16" aria-hidden="true" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" class="min-w-36">
            <DropdownMenuItem class="gap-2" @select="openHostDialog('home-add-item')">
              <Server :size="15" aria-hidden="true" />{{ $t('home.addHost') }}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem class="gap-2" @select="openImportDialog('home-add-item')">
              <FileUp :size="15" aria-hidden="true" />{{ $t('hostLibrary.importHosts') }}
            </DropdownMenuItem>
            <DropdownMenuItem
              class="gap-2"
              :disabled="exporting || loading || !hostRecords.length"
              @select="exportConnections"
            >
              <FileDown :size="15" aria-hidden="true" />{{ $t('hostLibrary.exportHosts') }}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button
              variant="ghost"
              size="icon-sm"
              class="h-7 w-7"
              :aria-label="[$t('home.filter'), $t('home.' + filter)].join(', ')"
              :title="$t('home.' + filter)"
            >
              <component
                :is="filter === 'favorites' ? Star : filter === 'recent' ? History : ListFilter"
                :size="16"
              />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuItem
              v-for="choice in ['all', 'favorites', 'recent'] as const"
              :key="choice"
              :aria-current="filter === choice ? 'true' : undefined"
              @select="filter = choice"
            >
              {{ $t('home.' + choice) }}
              <Check v-if="filter === choice" class="ml-auto" aria-hidden="true" />
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        <KeychainControls
          v-if="app.keychainsCollapsed || dockOpen"
          ref="collapsedKeychainControls"
          :expanded="false"
          :show-count-badge="!loading && !loadError"
          :count="secrets.length"
          @toggle="toggleKeychains"
        />
      </div>
    </Teleport>

    <!-- Workspace restoration notice -->
    <div
      v-if="sessionStore.previousLayout && !loadError"
      class="page-notice flex flex-wrap items-center gap-2"
    >
      <span>{{
        $t('continuity.previous', { count: sessionStore.previousLayout.panes.length })
      }}</span>
      <Button
        size="sm"
        :disabled="loading || restoring"
        :pending="restoring"
        :pending-label="$t('common.loading')"
        @click="restoreLayout"
        >{{ $t('continuity.restore') }}</Button
      >
      <Button
        size="sm"
        variant="ghost"
        :disabled="restoring"
        @click="sessionStore.discardLayout()"
        >{{ $t('continuity.discard') }}</Button
      >
    </div>

    <div v-if="loadError" class="page-notice" role="alert">
      {{ $t('home.loadFailed') }}
      <Button
        variant="link"
        :disabled="loading"
        :pending="loading"
        :pending-label="$t('common.loading')"
        @click="load"
      >
        {{ $t('common.retry') }}
      </Button>
    </div>

    <div v-if="transferStatus || transferError || exporting" class="page-notice transfer-notice">
      <p v-if="transferError" class="text-destructive-text" role="alert">{{ transferError }}</p>
      <p v-else role="status" :class="{ 'transfer-complete': !exporting }">
        {{ exporting ? $t('hostLibrary.exporting') : transferStatus }}
      </p>
    </div>

    <div
      :class="compactHome ? 'home-columns' : 'home-body'"
      :data-keychains-collapsed="app.keychainsCollapsed || undefined"
    >
      <section
        id="home-hosts"
        class="home-section"
        :aria-label="$t('home.hosts')"
        :aria-busy="loading"
      >
        <p v-if="loading && !hostRecords.length" class="empty-row subtle" role="status">
          {{ $t('common.loading') }}
        </p>

        <div v-else-if="!loadError && !hostRecords.length" class="home-empty">
          <div class="home-empty-icon" aria-hidden="true">
            <Server :size="20" />
          </div>
          <h2>{{ $t('home.emptyTitle') }}</h2>
          <p class="subtle">
            {{ $t('home.noHosts') }}
          </p>
          <div class="home-empty-actions">
            <Button
              id="home-empty-add-host"
              type="button"
              class="gap-1.5"
              @click="openHostDialog('home-empty-add-host')"
            >
              <Plus :size="15" aria-hidden="true" />
              {{ $t('home.addHost') }}
            </Button>
            <Button
              id="home-empty-import-hosts"
              type="button"
              variant="outline"
              class="gap-1.5"
              @click="openImportDialog('home-empty-import-hosts')"
            >
              <FileUp :size="15" aria-hidden="true" />
              {{ $t('hostLibrary.importHosts') }}
            </Button>
          </div>
        </div>

        <div
          v-else-if="filteredHosts.length"
          ref="hostViewport"
          class="host-viewport"
          :class="{ 'is-virtual': virtualized }"
          :tabindex="virtualized ? 0 : undefined"
          :aria-label="virtualized ? $t('home.hosts') : undefined"
          @scroll.passive="onHostScroll"
        >
          <p
            v-if="query.trim() && !loading && !loadError"
            class="subtle host-match-count"
            aria-live="polite"
          >
            {{
              $t('hostLibrary.matchCount', {
                count: filteredHosts.length,
                total: hostRecords.length,
              })
            }}
          </p>

          <div
            v-if="windowRows.before"
            aria-hidden="true"
            :style="{ height: windowRows.before + 'px' }"
          />
          <template v-for="row in visibleRows" :key="row.key">
            <h3
              v-if="row.kind === 'group'"
              class="host-group"
              :style="{ height: row.height + 'px' }"
            >
              <Folder :size="15" aria-hidden="true" />
              <strong class="truncate" :title="row.label">{{ row.label }}</strong>
              <span class="subtle">{{ row.count }}</span>
            </h3>
            <div
              v-else
              class="host-grid"
              :class="{ touch: touchTerminal }"
              :style="{
                height: row.height + 'px',
                gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
              }"
            >
              <HostCard
                v-for="{ host, groups, status, connected } in row.cards"
                :key="host.id"
                :host="host"
                :favorite="isFavorite(host)"
                :status="status"
                :connected="connected"
                :environment="host.environment ? environmentLabel(host.environment) : ''"
                @edit="
                  (opener, showOrganization) => openHostDialog(opener, host, { showOrganization })
                "
              >
                <template #menu>
                  <div class="card-actions">
                    <DropdownMenu>
                      <DropdownMenuTrigger as-child>
                        <Button
                          :id="`host-actions-${host.id}`"
                          type="button"
                          variant="ghost"
                          size="icon-sm"
                          :aria-label="$t('home.hostActions', { name: host.name })"
                        >
                          <Ellipsis :size="17" aria-hidden="true" />
                        </Button>
                      </DropdownMenuTrigger>
                      <DropdownMenuContent align="end">
                        <DropdownMenuItem @select="toggleFavorite(host)">
                          {{ $t(isFavorite(host) ? 'home.unfavorite' : 'home.favorite') }}
                        </DropdownMenuItem>
                        <DropdownMenuItem @select="openHostDialog(`host-actions-${host.id}`, host)">
                          {{ $t('ssh.operations.edit') }}
                        </DropdownMenuItem>
                        <DropdownMenuItem
                          v-if="hostRecords.length > 1 && host.connections.length"
                          @select="
                            dialogOpeners.move = 'host-actions-' + host.id;
                            moveDialog?.open(host);
                          "
                        >
                          {{ $t('home.moveConnection') }}
                        </DropdownMenuItem>
                        <DropdownMenuItem
                          v-if="firstSshConnection(host)"
                          @select="
                            forwarding?.openForHost(
                              connectionToSshConnection(host, firstSshConnection(host)!),
                              `host-actions-${host.id}`,
                            )
                          "
                        >
                          {{ $t('forwarding.title') }}
                        </DropdownMenuItem>
                        <DropdownMenuItem
                          v-if="firstSshConnection(host)"
                          :disabled="
                            !sshConnections(host).some(connection => !connection.repairIssue)
                          "
                          @select="monitorHost(host)"
                        >
                          {{ $t('monitoring.monitorHost') }}
                        </DropdownMenuItem>
                        <DropdownMenuItem
                          v-if="sshConnections(host).length === 1"
                          :disabled="
                            !!firstSshConnection(host)?.repairIssue &&
                            !monitoring.watched.includes(firstSshConnection(host)!.id)
                          "
                          @select="monitoring.toggleWatch(firstSshConnection(host)!.id)"
                        >
                          {{
                            $t(
                              monitoring.watched.includes(firstSshConnection(host)!.id)
                                ? 'monitoring.unwatchHost'
                                : 'monitoring.watchHost',
                            )
                          }}
                        </DropdownMenuItem>
                        <DropdownMenuSeparator />
                        <DropdownMenuItem
                          class="text-destructive-text"
                          @select="requestRemoval(`host-actions-${host.id}`, { host })"
                        >
                          {{ $t('common.remove') }}
                        </DropdownMenuItem>
                      </DropdownMenuContent>
                    </DropdownMenu>
                  </div>
                </template>
                <div
                  class="protocol-actions"
                  role="group"
                  :aria-label="`${host.name} ${$t('home.connections')}`"
                >
                  <template v-for="group in groups" :key="group.protocol">
                    <!-- One configuration and at most one open tab can launch directly. -->
                    <Button
                      v-if="group.connections.length === 1 && group.sessions.length <= 1"
                      :id="`host-launch-${host.id}-${group.protocol}`"
                      type="button"
                      size="sm"
                      variant="outline"
                      class="protocol-btn"
                      :aria-description="
                        group.status ? $t(`sessions.status.${group.status}`) : undefined
                      "
                      :data-protocol="group.protocol"
                      :data-session-status="group.status || 'idle'"
                      :title="group.status ? $t(`sessions.status.${group.status}`) : group.label"
                      :aria-label="singleProtocolAria(host, group)"
                      @click="
                        handleProtocolClick(
                          host,
                          group.connections[0],
                          `host-launch-${host.id}-${group.protocol}`,
                        )
                      "
                    >
                      <span class="protocol-symbol">
                        <SessionIcon :kind="group.protocol" />
                        <span
                          v-if="group.status && group.status !== 'connected'"
                          class="proto-dot"
                          :data-tone="sessionStatusTone(group.status)"
                          aria-hidden="true"
                        />
                      </span>
                      <span>{{ group.label }}</span>
                    </Button>

                    <!-- Use a picker for multiple configurations or open tabs. -->
                    <Popover v-else>
                      <PopoverTrigger as-child>
                        <Button
                          :id="`host-picker-${host.id}-${group.protocol}`"
                          type="button"
                          size="sm"
                          variant="outline"
                          class="protocol-btn"
                          :aria-description="
                            group.status ? $t(`sessions.status.${group.status}`) : undefined
                          "
                          :data-protocol="group.protocol"
                          :data-session-status="group.status || 'idle'"
                          :title="
                            group.status ? $t(`sessions.status.${group.status}`) : group.label
                          "
                          :aria-label="
                            $t('home.chooseConnection', {
                              protocol: group.label,
                              name: host.name,
                            })
                          "
                        >
                          <span class="protocol-symbol">
                            <SessionIcon :kind="group.protocol" />
                            <span
                              v-if="group.status && group.status !== 'connected'"
                              class="proto-dot"
                              :data-tone="sessionStatusTone(group.status)"
                              aria-hidden="true"
                            />
                          </span>
                          <span>
                            {{
                              group.connections.length > 1
                                ? `${group.label} (${group.connections.length})`
                                : group.label
                            }}
                          </span>
                          <ChevronDown :size="13" aria-hidden="true" />
                        </Button>
                      </PopoverTrigger>
                      <PopoverContent
                        align="end"
                        class="conn-picker w-80 max-w-[calc(100vw-24px)] p-2"
                      >
                        <div
                          class="mb-1.5 flex items-center justify-between px-1.5 text-xs text-muted-foreground"
                        >
                          <span>{{
                            $t('home.savedConfigs', { count: group.connections.length })
                          }}</span>
                          <span>{{ $t('home.activeSessions', { count: group.connected }) }}</span>
                        </div>
                        <ul class="grid gap-1">
                          <li
                            v-for="conn in group.connections"
                            :key="conn.id"
                            class="conn-picker-item rounded-md border border-border bg-surface/60 p-2"
                          >
                            <div class="flex items-start justify-between gap-2">
                              <div class="min-w-0 flex-1">
                                <div class="flex flex-wrap items-center gap-1.5">
                                  <strong class="truncate text-xs font-semibold">
                                    {{ pickerTitle(conn) }}
                                  </strong>
                                  <Badge
                                    v-if="conn.repairIssue"
                                    variant="destructive"
                                    class="text-[10px]"
                                  >
                                    {{ $t('home.needsRepair') }}
                                  </Badge>
                                </div>
                                <p class="truncate font-mono text-[11px] text-muted-foreground">
                                  {{ pickerEndpoint(host, conn) }}
                                </p>
                                <p class="truncate text-[11px] text-muted-foreground">
                                  {{ describeRoute(conn, hostRecords, secrets) }}
                                </p>
                              </div>
                              <div class="flex shrink-0 items-center gap-1">
                                <Button
                                  type="button"
                                  size="sm"
                                  variant="outline"
                                  class="h-6 px-2 text-xs"
                                  @click="
                                    handleProtocolClick(
                                      host,
                                      conn,
                                      `host-picker-${host.id}-${group.protocol}`,
                                      true,
                                    )
                                  "
                                >
                                  {{ $t('home.newSession') }}
                                </Button>
                              </div>
                            </div>
                            <!-- Keep failed and disconnected tabs reachable for diagnostics and retry. -->
                            <div
                              v-if="sessionsForConnection(conn.id).length"
                              class="mt-1.5 flex flex-wrap gap-1 border-t border-border pt-1.5"
                            >
                              <Button
                                v-for="(live, idx) in sessionsForConnection(conn.id)"
                                :key="live.id"
                                type="button"
                                size="sm"
                                variant="ghost"
                                class="h-6 gap-1 px-2 text-[11px]"
                                @click="focusRunningSession(live.id)"
                              >
                                <span
                                  class="proto-dot"
                                  :data-tone="sessionStatusTone(live.status)"
                                  aria-hidden="true"
                                />
                                {{ $t('common.open') }} #{{ idx + 1 }} ({{
                                  $t(`sessions.status.${live.status}`)
                                }})
                              </Button>
                            </div>
                          </li>
                        </ul>
                      </PopoverContent>
                    </Popover>
                  </template>
                  <Button
                    v-if="!groups.length && !host.connections.length"
                    type="button"
                    size="sm"
                    variant="ghost"
                    class="text-xs text-muted-foreground"
                    @click="openHostDialog(`host-detail-${host.id}`, host)"
                  >
                    {{ $t('home.noConnections') }}
                  </Button>
                  <span v-else-if="!groups.length" class="truncate text-muted-foreground">{{
                    $t('hostLibrary.desktopOnly')
                  }}</span>
                </div>
              </HostCard>
            </div>
          </template>
          <div
            v-if="windowRows.after"
            aria-hidden="true"
            :style="{ height: windowRows.after + 'px' }"
          />
        </div>

        <p v-else-if="hostRecords.length && !filteredHosts.length" class="empty-row subtle">
          {{ $t('home.noMatches') }}
        </p>
      </section>

      <!-- Desktop Keychains right rail -->
      <Teleport v-if="isPageActive && !compactHome" to="#app-right-pane" defer>
        <section
          v-if="rightPane?.rendered.value"
          id="home-keychains"
          ref="keychainsPanel"
          class="keychain-section keychain-section--shell"
          :inert="app.keychainsCollapsed"
          aria-labelledby="keychains-heading"
          :aria-busy="loading"
        >
          <header
            class="keychains-shell-header"
            :class="{
              'keychains-shell-header--controls': rightPane?.showWindowControlsInPane.value,
            }"
            data-tauri-drag-region
          >
            <div class="flex items-center gap-2 min-w-0" data-tauri-drag-region>
              <KeyRound :size="15" class="text-muted-foreground shrink-0" aria-hidden="true" />
              <h2 id="keychains-heading" class="text-sm font-semibold truncate">
                {{ $t('home.keychains') }}
              </h2>
              <span v-if="!loading && !loadError" class="subtle keychain-count">
                {{ secrets.length }}
              </span>
            </div>
            <div class="flex items-center gap-2 shrink-0">
              <KeychainControls
                v-if="!app.keychainsCollapsed"
                ref="desktopKeychainControls"
                :expanded="true"
                :show-add="true"
                @add="openKeyDialog('home-add-keychain')"
                @toggle="toggleKeychains"
              />
              <WindowControls v-if="rightPane?.showWindowControlsInPane.value" />
            </div>
          </header>
          <div class="keychains-content keychains-content--shell">
            <ul v-if="secrets.length" class="keychain-list keychain-list--shell">
              <li v-for="secret in secrets" :key="secret.id">
                <button
                  :id="`keychain-${secret.id}`"
                  type="button"
                  class="keychain-name ui-pressable"
                  @click="openKeyDialog(`keychain-${secret.id}`, secret)"
                >
                  <span class="keychain-icon">
                    <component
                      :is="secret.type === SecretType.PASSWORD ? LockKeyhole : KeyRound"
                      :size="15"
                      aria-hidden="true"
                    />
                  </span>
                  <span>
                    <strong>{{ secret.name }}</strong>
                    <small class="subtle">
                      {{ $t(keychainTypeLabels[secret.type]) }}
                      · {{ $t('home.linkedHosts', linkedHosts(secret).length) }}
                    </small>
                  </span>
                </button>
                <DropdownMenu>
                  <DropdownMenuTrigger as-child>
                    <Button
                      :id="`keychain-actions-${secret.id}`"
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      :aria-label="$t('home.keyActions', { name: secret.name })"
                    >
                      <Ellipsis :size="17" aria-hidden="true" />
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end">
                    <DropdownMenuItem
                      @select="openKeyDialog(`keychain-actions-${secret.id}`, secret)"
                    >
                      {{ $t('ssh.operations.edit') }}
                    </DropdownMenuItem>
                    <DropdownMenuItem
                      class="text-destructive-text"
                      @select="requestRemoval(`keychain-actions-${secret.id}`, { key: secret })"
                    >
                      {{ $t('common.remove') }}
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
              </li>
            </ul>
            <p v-if="loading && !secrets.length" class="empty-row subtle" role="status">
              {{ $t('common.loading') }}
            </p>
            <p v-else-if="!secrets.length" class="empty-row subtle">
              {{ $t('home.noKeychains') }}
            </p>
          </div>
        </section>
      </Teleport>

      <!-- Compact Keychains section -->
      <Transition v-if="compactHome" name="keychains">
        <section
          v-show="!app.keychainsCollapsed"
          id="home-keychains"
          ref="keychainsPanel"
          class="keychain-section"
          :inert="app.keychainsCollapsed"
          aria-labelledby="keychains-heading"
          :aria-busy="loading"
        >
          <div class="keychains-content">
            <div class="section-heading">
              <div class="flex items-center gap-2 min-w-0">
                <KeyRound :size="15" class="text-muted-foreground shrink-0" aria-hidden="true" />
                <h2 id="keychains-heading">{{ $t('home.keychains') }}</h2>
                <span v-if="!loading && !loadError" class="subtle keychain-count">
                  {{ secrets.length }}
                </span>
              </div>
              <KeychainControls
                v-if="!app.keychainsCollapsed"
                ref="compactKeychainControls"
                :expanded="true"
                :show-add="true"
                @add="openKeyDialog('home-add-keychain')"
                @toggle="toggleKeychains"
              />
            </div>
            <ul v-if="secrets.length" class="keychain-list">
              <li v-for="secret in secrets" :key="secret.id">
                <button
                  :id="`keychain-${secret.id}`"
                  type="button"
                  class="keychain-name ui-pressable"
                  @click="openKeyDialog(`keychain-${secret.id}`, secret)"
                >
                  <span class="keychain-icon">
                    <component
                      :is="secret.type === SecretType.PASSWORD ? LockKeyhole : KeyRound"
                      :size="15"
                      aria-hidden="true"
                    />
                  </span>
                  <span>
                    <strong>{{ secret.name }}</strong>
                    <small class="subtle">
                      {{ $t(keychainTypeLabels[secret.type]) }}
                      · {{ $t('home.linkedHosts', linkedHosts(secret).length) }}
                    </small>
                  </span>
                </button>
                <DropdownMenu>
                  <DropdownMenuTrigger as-child>
                    <Button
                      :id="`keychain-actions-${secret.id}`"
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      :aria-label="$t('home.keyActions', { name: secret.name })"
                    >
                      <Ellipsis :size="17" aria-hidden="true" />
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end">
                    <DropdownMenuItem
                      @select="openKeyDialog(`keychain-actions-${secret.id}`, secret)"
                    >
                      {{ $t('ssh.operations.edit') }}
                    </DropdownMenuItem>
                    <DropdownMenuItem
                      class="text-destructive-text"
                      @select="requestRemoval(`keychain-actions-${secret.id}`, { key: secret })"
                    >
                      {{ $t('common.remove') }}
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
              </li>
            </ul>
            <p v-if="loading && !secrets.length" class="empty-row subtle" role="status">
              {{ $t('common.loading') }}
            </p>
            <p v-else-if="!secrets.length" class="empty-row subtle">
              {{ $t('home.noKeychains') }}
            </p>
          </div>
        </section>
      </Transition>
    </div>

    <MonitorPicker
      v-if="monitorHostId"
      :host-id="monitorHostId"
      @close="closeMonitorPicker"
      @select="showMonitoring"
    />
    <HostEditorDialog ref="hostDialog" @close-auto-focus="restoreDialogFocus($event, 'host')" />
    <MoveConnectionDialog ref="moveDialog" @close-auto-focus="restoreDialogFocus($event, 'move')" />
    <KeychainDialog ref="keyDialog" @close-auto-focus="restoreDialogFocus($event, 'keychain')" />
    <HostImportDialog
      ref="importDialog"
      @close-auto-focus="restoreDialogFocus($event, 'transfer')"
      @imported="count => reportTransfer('hostLibrary.imported', count)"
    />
    <ForwardingDialog ref="forwarding" />

    <!-- SSH tunnel prerequisite prompt (never falls back to direct!) -->
    <Dialog :open="Boolean(tunnelPrompt)" @update:open="val => !val && (tunnelPrompt = null)">
      <DialogContent class="sm:max-w-md" :aria-describedby="undefined">
        <DialogHeader>
          <DialogTitle>{{ $t('home.tunnelNeedsSshTitle') }}</DialogTitle>
        </DialogHeader>
        <p v-if="tunnelPrompt" class="text-sm text-muted-foreground">
          {{
            $t('home.tunnelNeedsSshBody', {
              desktop: tunnelPrompt.host.name,
              port: tunnelPrompt.connection.port,
              ssh: tunnelPrompt.sshHost
                ? `${tunnelPrompt.sshHost.name} (${tunnelPrompt.sshConnection?.username || tunnelPrompt.sshConnection?.label || 'SSH'})`
                : tunnelPrompt.connection.desktopSshConnectionId,
            })
          }}
        </p>
        <DialogFooter class="gap-2">
          <Button type="button" variant="outline" @click="tunnelPrompt = null">
            {{ $t('dialogOps.cancel') }}
          </Button>
          <Button
            v-if="tunnelPrompt?.sshHost && tunnelPrompt?.sshConnection"
            type="button"
            @click="connectRequiredSshTunnel"
          >
            {{ $t('home.connectSshAndDesktop') }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <DestructiveConfirmDialog
      :open="!!pending"
      :loading="removing"
      :confirm-disabled="!removalReady || hasBlockedRemoveDependencies"
      :title="$t(pending && 'host' in pending ? 'home.removeHost' : 'home.removeKeychain')"
      :message="
        $t('home.removeDescription', {
          name: pending ? ('host' in pending ? pending.host.name : pending.key.name) : '',
        })
      "
      :confirm-label="$t('common.remove')"
      :loading-label="$t('common.removing')"
      @close-auto-focus="restoreDialogFocus($event, 'remove')"
      @update:open="
        open => {
          if (!open && !removing) {
            pending = undefined;
            removeDependencies = [];
          }
        }
      "
      @confirm="remove"
    >
      <div v-if="removeDependencies.length" class="grid gap-1 text-xs">
        <p v-if="hasBlockedRemoveDependencies" class="font-medium text-destructive-text">
          {{ $t('home.dependenciesBlocked') }}
        </p>
        <template v-for="dep in removeDependencies" :key="dep.connectionId">
          <p v-for="j in dep.dependentJumps" :key="j.connectionId" class="text-destructive-text">
            · {{ $t('home.dependentJump', { name: j.hostName }) }}
          </p>
          <p v-for="d in dep.dependentDesktops" :key="d.connectionId" class="text-destructive-text">
            · {{ $t('home.dependentDesktop', { name: d.hostName }) }}
          </p>
          <p v-if="dep.forwardingRuleCount > 0" class="text-muted-foreground">
            · {{ $t('home.dependentForwards', { count: dep.forwardingRuleCount }) }}
          </p>
        </template>
      </div>
      <p v-if="removeError" class="text-destructive-text" role="alert">
        {{ removeError }}
      </p>
    </DestructiveConfirmDialog>
  </section>
</template>

<script setup lang="ts">
import { useAssistantWorkspace } from '@/composables/useAssistantWorkspace';
import SessionIcon from '@/components/terminal/session-icon.vue';
import { savedSshTarget, matchesSshTarget } from '@/common/hosts';
import {
  Check,
  ChevronDown,
  Ellipsis,
  FileDown,
  FileUp,
  Folder,
  History,
  KeyRound,
  ListFilter,
  LockKeyhole,
  Plus,
  Search,
  Server,
  Star,
} from 'lucide-vue-next';
import { storeToRefs } from 'pinia';
import { toast } from 'vue-sonner';
import { useElementSize, useMediaQuery } from '@vueuse/core';
import MonitorPicker from '@/views/monitoring/monitor-picker.vue';
import HostCard from './host-card.vue';
import {
  connectionAccount,
  connectionToSshConnection,
  describeRoute,
  effectiveHostAddress,
  formatEndpoint,
  type ConnectionDependencies,
  type ConnectionProtocol,
  type ConnectionRecord,
  type HostRecord,
} from '@/common/hosts';
import { exportHosts } from '@/common/hostTransfer';
import {
  defaultLocalShell,
  localShells,
  localShellsFailed,
  refreshLocalShells,
} from '@/common/localShells';
import { launchSavedConnection } from '@/common/sessionLauncher';
import { WindowControls } from '@/components/layout';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useRouteActive, useShellRightPane } from '@/composables';
import { touchTerminal } from '@/composables/usePlatform';
import { useLang } from '@/lang';
import {
  keychainTypeLabels,
  SecretType,
  sessionStatusTone,
  useAppStore,
  useConnectionStore,
  useSecretStore,
  useSessionStore,
  type Secret,
  type SessionStatus,
  type WorkspaceSession,
} from '@/store';
import { useHostLibrary } from '@/store/hostLibrary';
import { useMonitoringStore } from '@/store/monitoringStore';
import ForwardingDialog from '@/views/ssh/components/forwarding-dialog.vue';
import HostEditorDialog from '@/views/ssh/components/host-editor-dialog.vue';
import KeychainDialog from '@/views/secret/components/new-key-dialog.vue';
import HostImportDialog from './host-import-dialog.vue';
import KeychainControls from './keychain-controls.vue';
import MoveConnectionDialog from './move-connection-dialog.vue';

const app = useAppStore();
const isPageActive = useRouteActive();
const compactHome = useMediaQuery('(max-width: 620px)');
const { dockOpen, closeDock } = useAssistantWorkspace();
const rightPane = useShellRightPane();
const syncHomeRightPane = () => {
  if (!rightPane || !isPageActive.value) return;
  if (compactHome.value) {
    rightPane.resetConfig('home');
    return;
  }
  rightPane.setConfig({
    owner: 'home',
    open: !app.keychainsCollapsed,
    widthCss: 'clamp(242px, 30vw, 380px)',
    gapPx: 4,
    trackClass: 'home-columns',
    keychainsCollapsed: app.keychainsCollapsed,
  });
};
watch([isPageActive, compactHome, () => app.keychainsCollapsed], syncHomeRightPane, {
  immediate: true,
  flush: 'sync',
});
onDeactivated(() => rightPane?.resetConfig('home'));
onBeforeUnmount(() => rightPane?.resetConfig('home'));

const hostStore = useConnectionStore();
const monitoring = useMonitoringStore();
const monitorHostId = ref('');
const closeMonitorPicker = async () => {
  const id = monitorHostId.value;
  monitorHostId.value = '';
  await nextTick();
  document.getElementById('host-actions-' + id)?.focus();
};
const showMonitoring = (ids: string[]) => {
  monitoring.startWatching(ids);
  void router.push({ name: 'Monitoring' });
};
const monitorHost = (host: HostRecord) => {
  const ssh = sshConnections(host);
  if (ssh.length === 1) showMonitoring([ssh[0].id]);
  else monitorHostId.value = host.id;
};
const keyStore = useSecretStore();
const sessionStore = useSessionStore();
const { hostRecords } = storeToRefs(hostStore);
const { secrets } = storeToRefs(keyStore);
const router = useRouter();
const route = useRoute();
const { t } = useLang();

const forwarding = useTemplateRef<InstanceType<typeof ForwardingDialog>>('forwarding');
const hostDialog = ref<InstanceType<typeof HostEditorDialog>>();
const moveDialog = ref<InstanceType<typeof MoveConnectionDialog>>();
const keyDialog = ref<InstanceType<typeof KeychainDialog>>();
const keychainsPanel = ref<HTMLElement>();
const collapsedKeychainControls = useTemplateRef<InstanceType<typeof KeychainControls>>(
  'collapsedKeychainControls',
);
const desktopKeychainControls =
  useTemplateRef<InstanceType<typeof KeychainControls>>('desktopKeychainControls');
const compactKeychainControls =
  useTemplateRef<InstanceType<typeof KeychainControls>>('compactKeychainControls');

const query = ref('');
const library = useHostLibrary();
const filter = ref<'all' | 'favorites' | 'recent'>('all');
const loading = ref(false);
const loadError = ref(false);
const removing = ref(false);
const removeError = ref('');
const removeDependencies = ref<ConnectionDependencies[]>([]);
const hasBlockedRemoveDependencies = computed(() =>
  removeDependencies.value.some(dep => dep.blocked),
);
const restoring = ref(false);
type Removal = { host: HostRecord } | { key: Secret };
type HomeDialog = 'move' | 'host' | 'keychain' | 'remove' | 'transfer';
const pending = ref<Removal>();
const dialogOpeners: Partial<Record<HomeDialog, string>> = {};
const tunnelPrompt = ref<{
  host: HostRecord;
  connection: ConnectionRecord;
  sshHost?: HostRecord;
  sshConnection?: ConnectionRecord;
} | null>(null);

const importDialog = useTemplateRef<InstanceType<typeof HostImportDialog>>('importDialog');
const exporting = ref(false);
const transferStatus = ref('');
const transferError = ref('');

const reportTransfer = (key: string, count: number) => {
  transferError.value = '';
  transferStatus.value = t(key, { count }, count);
};

const exportConnections = async () => {
  if (exporting.value) return;
  exporting.value = true;
  transferStatus.value = '';
  transferError.value = '';
  try {
    const count = await exportHosts();
    if (count !== null) reportTransfer('hostLibrary.exported', count);
  } catch (err) {
    transferError.value = t(
      String(err) === 'CONNECTION_NEEDS_REPAIR'
        ? 'hostLibrary.exportRepair'
        : 'hostLibrary.exportFailed',
    );
  } finally {
    exporting.value = false;
    document.getElementById('home-add-item')?.focus();
  }
};

const restoreLayout = async () => {
  if (restoring.value || loading.value) return;
  restoring.value = true;
  try {
    if (
      sessionStore.previousLayout?.panes.some(
        pane => pane?.shell && pane.shell !== defaultLocalShell.id,
      )
    ) {
      await refreshLocalShells();
      if (localShellsFailed.value) {
        toast.error(t('localTerminal.discoveryFailed'));
        return;
      }
    }
    const skipped = sessionStore.restoreLayout(hostRecords.value, [
      defaultLocalShell,
      ...localShells.value,
    ]);
    if (skipped) toast.warning(t('continuity.skipped', { count: skipped }));
    if (sessionStore.activeId) await router.push({ name: 'Terminal' });
  } finally {
    restoring.value = false;
  }
};

const isFavorite = (host: HostRecord) =>
  host.favorite ||
  library.favorites.includes(host.id) ||
  host.connections.some(c => library.favorites.includes(c.id));

const toggleFavorite = async (host: HostRecord) => {
  const next = !isFavorite(host);
  for (const connection of host.connections) {
    if (connection.id !== host.id && library.favorites.includes(connection.id))
      library.toggle(connection.id);
  }
  if (next !== library.favorites.includes(host.id)) library.toggle(host.id);
  try {
    await hostStore.setHostFavorite(host.id, next);
  } catch {
    /* Local preference store already updated as fallback. */
  }
};

const environmentLabel = (env: string) => {
  if (env === 'production') return t('home.envProduction');
  if (env === 'staging') return t('home.envStaging');
  if (env === 'development') return t('home.envDevelopment');
  return env;
};

const sshConnections = (host: HostRecord) => host.connections.filter(c => c.protocol === 'ssh');
const firstSshConnection = (host: HostRecord) => sshConnections(host)[0];

const sessionsByConnection = computed(() => {
  const byId = new Map<string, WorkspaceSession[]>();
  for (const session of sessionStore.sessions) {
    const id =
      session.kind === 'ssh'
        ? session.connection.id
        : session.kind === 'rdp' || session.kind === 'vnc'
          ? session.connectionId
          : undefined;
    if (!id) continue;
    const entries = byId.get(id);
    if (entries) entries.push(session);
    else byId.set(id, [session]);
  }
  return byId;
});

const sessionsForConnection = (id: string) => sessionsByConnection.value.get(id) ?? [];
const protocolOrder: ConnectionProtocol[] = ['ssh', 'rdp', 'vnc'];
const statusPriority: SessionStatus[] = ['connected', 'connecting', 'error', 'disconnected'];
const aggregateStatus = (entries: { status?: SessionStatus }[]) =>
  statusPriority.find(status => entries.some(entry => entry.status === status));

const cardFor = (host: HostRecord) => {
  const groups = protocolOrder.flatMap(protocol => {
    const connections = host.connections.filter(connection => connection.protocol === protocol);
    if (!connections.length) return [];
    const sessions = connections.flatMap(connection => sessionsForConnection(connection.id));
    return [
      {
        protocol,
        label: protocol.toUpperCase(),
        connections,
        sessions,
        connected: sessions.filter(session => session.status === 'connected').length,
        status: aggregateStatus(sessions),
      },
    ];
  });
  return {
    host,
    groups,
    status: aggregateStatus(groups),
    connected: groups.reduce((sum, group) => sum + group.connected, 0),
  };
};

type ProtocolGroup = ReturnType<typeof cardFor>['groups'][number];

const singleProtocolAria = (host: HostRecord, group: ProtocolGroup) => {
  const conn = group.connections[0];
  const account = connectionAccount(conn, secrets.value);
  const statusText = group.status ? t(`sessions.status.${group.status}`) : '';
  if (group.protocol === 'ssh') {
    if (group.sessions.length === 1) {
      return t('home.openNamed', { name: host.name });
    }
    if (!statusText) {
      return t('home.connectNamed', { name: host.name });
    }
  }
  return [`${group.label} ${host.name}`, account, statusText].filter(Boolean).join(' · ');
};

const pickerTitle = (conn: ConnectionRecord) => {
  const label = conn.label.trim();
  const account = connectionAccount(conn, secrets.value);
  if (label && account) return `${label} · ${account}`;
  return label || account || conn.protocol.toUpperCase();
};

const pickerEndpoint = (host: HostRecord, conn: ConnectionRecord) => {
  const addr =
    conn.protocol !== 'ssh' && conn.desktopSshConnectionId
      ? '127.0.0.1'
      : effectiveHostAddress(host.address, conn);
  return formatEndpoint(addr, conn.port);
};

const focusRunningSession = async (sessionId: string) => {
  sessionStore.activate(sessionId);
  await router.push({ name: 'Terminal' });
};

const handleProtocolClick = async (
  host: HostRecord,
  conn: ConnectionRecord,
  opener: string,
  newSession = false,
) => {
  const result = launchSavedConnection(host, conn, {
    newSession,
    allHosts: hostRecords.value,
    secrets: secrets.value,
  });
  if (result.kind === 'opened' || result.kind === 'focused' || result.kind === 'duplicate') {
    await router.push({ name: 'Terminal' });
  } else if (result.kind === 'repair_required') {
    openHostDialog(opener, host, { expandConnectionId: conn.id });
  } else if (result.kind === 'ssh_tunnel_required') {
    tunnelPrompt.value = {
      host: result.host,
      connection: result.connection,
      sshHost: result.sshHost,
      sshConnection: result.sshConnection,
    };
  } else if (result.kind === 'limit_reached') {
    toast.error(t('sessions.limit'));
  }
};

const connectRequiredSshTunnel = async () => {
  const req = tunnelPrompt.value;
  if (!req?.sshHost || !req.sshConnection) return;
  tunnelPrompt.value = null;
  const via = savedSshTarget(req.sshHost, req.sshConnection, hostRecords.value, secrets.value);
  const active = sessionStore.sshSessions.find(
    s => matchesSshTarget(s, via) && (s.status === 'connected' || s.status === 'connecting'),
  );
  const sshLaunch = active
    ? { kind: 'focused' as const, sessionId: active.id }
    : launchSavedConnection(req.sshHost, req.sshConnection, {
        allHosts: hostRecords.value,
        secrets: secrets.value,
        newSession: true,
      });
  if (sshLaunch.kind === 'repair_required')
    return toast.error(t('home.repairHelp', { issue: sshLaunch.issue }));
  if (sshLaunch.kind !== 'opened' && sshLaunch.kind !== 'focused')
    return toast.error(t('sessions.limit'));
  const desktop = launchSavedConnection(req.host, req.connection, {
    allHosts: hostRecords.value,
    secrets: secrets.value,
    sshSessionId: sshLaunch.sessionId,
    splitFrom: { paneId: sshLaunch.sessionId, direction: 'side' },
    allowPendingTunnel: true,
  });
  if (desktop.kind === 'limit_reached') toast.error(t('sessions.limit'));
  else if (desktop.kind === 'ssh_tunnel_required') toast.error(t('desktop.errors.VNC_SSH'));
  await router.push({ name: 'Terminal' });
};

// Keep one search result per host, including matches in any saved connection.
const searchIndex = computed(() =>
  hostRecords.value.map(host => ({
    host,
    fields: [
      host.name,
      host.address,
      host.environment,
      host.operatingSystem,
      host.group,
      ...(host.tags ?? []),
      ...host.connections.flatMap(conn => [
        conn.label,
        conn.protocol,
        conn.username,
        connectionAccount(conn, secrets.value),
        conn.effectiveHost,
        conn.hostOverride,
        String(conn.port),
      ]),
    ]
      .filter(Boolean)
      .join(' ')
      .toLocaleLowerCase(),
  })),
);

const filteredHosts = computed(() => {
  const terms = query.value.trim().toLocaleLowerCase().split(/\s+/).filter(Boolean);
  const matches = searchIndex.value
    .filter(({ fields }) => terms.every(term => fields.includes(term)))
    .map(({ host }) => host);
  if (filter.value === 'all') return matches;
  if (filter.value === 'favorites') return matches.filter(isFavorite);
  const recentOrder = new Map<string, number>();
  library.recent.forEach((id, idx) => recentOrder.set(id, idx));
  return matches
    .filter(h => recentOrder.has(h.id) || h.connections.some(c => recentOrder.has(c.id)))
    .sort((a, b) => {
      const rank = (h: HostRecord) =>
        Math.min(
          recentOrder.get(h.id) ?? Infinity,
          ...h.connections.map(c => recentOrder.get(c.id) ?? Infinity),
        );
      return rank(a) - rank(b);
    });
});

type InventoryRow =
  | { kind: 'group'; key: string; label: string; count: number; height: number }
  | { kind: 'cards'; key: string; hosts: HostRecord[]; height: number };

const hostViewport = useTemplateRef<HTMLDivElement>('hostViewport');
const { height: viewportHeight, width: viewportWidth } = useElementSize(hostViewport);
const cardGap = 12;
const minCardWidth = 266;
const columns = computed(() =>
  Math.max(1, Math.floor((viewportWidth.value + cardGap) / (minCardWidth + cardGap))),
);
const inventory = computed(() => {
  const groups = new Map<string, HostRecord[]>();
  for (const host of filteredHosts.value) {
    const group = filter.value === 'recent' ? '' : (host.group ?? '');
    const entries = groups.get(group);
    if (entries) entries.push(host);
    else groups.set(group, [host]);
  }
  const names = [...groups.keys()].sort((a, b) => {
    if (!a || !b) return a ? -1 : 1;
    return a.localeCompare(b);
  });
  const rows: InventoryRow[] = [];
  for (const name of names) {
    const hosts = groups.get(name)!;
    if (name || names.length > 1) {
      rows.push({
        kind: 'group',
        key: `group-${name}`,
        label: name || t('hostLibrary.ungrouped'),
        count: hosts.length,
        height: 36,
      });
    }
    for (let start = 0; start < hosts.length; start += columns.value) {
      const batch = hosts.slice(start, start + columns.value);
      const labels = batch.some(
        host => host.tags.length || host.environment || host.connections.some(c => c.repairIssue),
      );
      const height = touchTerminal ? (labels ? 188 : 156) : labels ? 160 : 134;
      rows.push({
        kind: 'cards',
        key: 'cards-' + batch[0].id,
        hosts: batch,
        height: height + cardGap,
      });
    }
  }
  let offset = 0;
  return rows.map(row => {
    const top = offset;
    offset += row.height;
    return { ...row, top, end: offset };
  });
});

const scrollTop = ref(0);
let atEnd = false;
const onHostScroll = () => {
  const viewport = hostViewport.value;
  scrollTop.value = viewport?.scrollTop ?? 0;
  atEnd = !!viewport && viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop <= 1;
};
const virtualized = computed(() => filteredHosts.value.length >= 50);
const windowRows = computed(() => {
  const rows = inventory.value;
  if (!virtualized.value) return { rows, before: 0, after: 0 };
  const overscan = 340;
  const first = rows.findIndex(row => row.end > scrollTop.value - overscan);
  if (first < 0) return { rows: rows.slice(0, 15), before: 0, after: 0 };
  const next = rows.findIndex(row => row.top >= scrollTop.value + viewportHeight.value + overscan);
  const end = next < 0 ? rows.length : next;
  return {
    rows: rows.slice(first, end),
    before: rows[first].top,
    after: rows[rows.length - 1].end - rows[end - 1].end,
  };
});

// Only inspect session state for the cards actually on screen.
const visibleRows = computed(() =>
  windowRows.value.rows.map(row =>
    row.kind === 'group' ? row : { ...row, cards: row.hosts.map(cardFor) },
  ),
);

// Keep the leading visible host in view when the utility pane or window changes width.
watch(
  inventory,
  (rows, previous) => {
    if (!virtualized.value || !scrollTop.value || !hostViewport.value) return;
    if (atEnd) {
      hostViewport.value.scrollTop = hostViewport.value.scrollHeight;
      onHostScroll();
      return;
    }
    const anchor = previous.find(row => row.end > scrollTop.value);
    if (!anchor || anchor.kind !== 'cards') return;
    const next = rows.find(
      row => row.kind === 'cards' && row.hosts.some(h => h.id === anchor.hosts[0].id),
    );
    if (!next || next.top === anchor.top) return;
    hostViewport.value.scrollTop = next.top + (scrollTop.value - anchor.top);
    onHostScroll();
  },
  { flush: 'post' },
);

const resetHostScroll = () => {
  atEnd = false;
  if (hostViewport.value) hostViewport.value.scrollTop = 0;
  scrollTop.value = 0;
};
watch([query, filter, virtualized], resetHostScroll);

const toggleKeychains = async (event?: MouseEvent) => {
  if (dockOpen.value) {
    closeDock();
    app.keychainsCollapsed = false;
  } else {
    app.keychainsCollapsed = !app.keychainsCollapsed;
  }
  await nextTick();
  const keyboardActivation = !event || event.detail === 0;
  if (app.keychainsCollapsed) {
    if (keyboardActivation) collapsedKeychainControls.value?.focusToggle();
    return;
  }
  if (compactHome.value) {
    if (keyboardActivation) compactKeychainControls.value?.focusToggle();
    const behavior = matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth';
    keychainsPanel.value?.scrollIntoView({ block: 'start', behavior });
    return;
  }
  if (keyboardActivation) desktopKeychainControls.value?.focusToggle();
};

const openImportDialog = (opener: string) => {
  dialogOpeners.transfer = opener;
  importDialog.value?.open();
};

const openHostDialog = (
  opener: string,
  host?: HostRecord,
  options?: {
    expandConnectionId?: string;
    addProtocol?: ConnectionProtocol;
    showOrganization?: boolean;
  },
) => {
  dialogOpeners.host = opener;
  hostDialog.value?.open(host, options);
};

const openRequestedHost = () => {
  if (route.name !== 'Home') return;
  if (route.query.addHost === '1') {
    openHostDialog('home-add-item');
    void router.replace({ name: 'Home' });
  } else if (typeof route.query.editHost === 'string') {
    const target = hostStore.findHostById(route.query.editHost);
    if (target) {
      openHostDialog('home-add-item', target, {
        expandConnectionId: typeof route.query.conn === 'string' ? route.query.conn : undefined,
        addProtocol:
          route.query.addProtocol === 'ssh' ||
          route.query.addProtocol === 'rdp' ||
          route.query.addProtocol === 'vnc'
            ? route.query.addProtocol
            : undefined,
      });
    }
    void router.replace({ name: 'Home' });
  }
};
onMounted(openRequestedHost);
watch(() => [route.query.addHost, route.query.editHost], openRequestedHost, { flush: 'post' });

const openKeyDialog = (opener: string, key?: Secret) => {
  dialogOpeners.keychain = opener;
  keyDialog.value?.open(key);
};

const restoreDialogFocus = (event: Event, dialog: HomeDialog) => {
  event.preventDefault();
  const opener = dialogOpeners[dialog];
  const fallback = 'home-add-item';
  const target = document.getElementById(opener ?? fallback) ?? document.getElementById(fallback);
  target?.focus();
};

const linkedHosts = (secret: Secret) =>
  hostRecords.value.filter(host => host.connections.some(c => c.secretId === secret.id));

let removalRevision = 0;
const removalReady = ref(false);
const requestRemoval = async (opener: string, target: Removal) => {
  if ('key' in target && linkedHosts(target.key).length) {
    toast.error(t('home.keychainInUse', { name: target.key.name }));
    return;
  }
  const revision = ++removalRevision;
  dialogOpeners.remove = opener;
  removeDependencies.value = [];
  removeError.value = '';
  pending.value = target;
  removalReady.value = 'key' in target;
  if ('host' in target) {
    try {
      const dependencies = await hostStore.previewRemoveHost(target.host.id);
      if (revision !== removalRevision || !pending.value) return;
      removeDependencies.value = dependencies;
      removalReady.value = true;
    } catch {
      if (revision === removalRevision && pending.value) removeError.value = t('home.removeFailed');
    }
  }
};

const remove = async () => {
  if (!pending.value || removing.value || !removalReady.value || hasBlockedRemoveDependencies.value)
    return;
  removing.value = true;
  removeError.value = '';
  try {
    if ('host' in pending.value) {
      await hostStore.removeHostRecord(pending.value.host.id);
    } else {
      await keyStore.removeSecret(pending.value.key);
    }
    pending.value = undefined;
    removeDependencies.value = [];
  } catch (failure) {
    const failures: Record<string, string> = {
      DESKTOP_HOST_IN_USE: 'desktop.errors.DESKTOP_HOST_IN_USE',
      DESKTOP_KEYCHAIN_IN_USE: 'desktop.errors.DESKTOP_KEYCHAIN_IN_USE',
      SSH_JUMP_IN_USE: 'forwarding.jumpInUse',
      FORWARD_RULE_RUNNING: 'forwarding.hostRulesRunning',
    };
    const code = failure instanceof Error ? failure.message : String(failure);
    removeError.value = t(failures[code] ?? 'home.removeFailed');
  } finally {
    removing.value = false;
  }
};

const load = async () => {
  if (loading.value) return;
  loading.value = true;
  const results = await Promise.allSettled([hostStore.fetchConnections(), keyStore.loadSecrets()]);
  loadError.value = results.some(result => result.status === 'rejected');
  loading.value = false;
};

onMounted(load);
</script>

<style scoped>
.home-page {
  display: flex;
  min-height: 100%;
  flex-direction: column;
}

.home-actions {
  display: flex;
  min-width: 0;
  flex: 0 1 auto;
  align-items: center;
  gap: 6px;
}

.home-actions button {
  flex-shrink: 0;
}

.keychain-count {
  font-variant-numeric: tabular-nums;
}

.add-menu-trigger {
  inline-size: 28px;
}

.transfer-notice {
  color: hsl(var(--foreground));
}

.transfer-complete {
  color: hsl(var(--status-success));
}

.home-body {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
}

.home-columns {
  --keychains-duration: 200ms;

  display: grid;
  grid-template-columns: minmax(0, 1.65fr) minmax(242px, 1fr);
  flex: 1;
}

.home-columns[data-keychains-collapsed='true'] {
  grid-template-columns: minmax(0, 1.65fr) minmax(0px, 0fr);
}

.home-section {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  padding: 16px var(--page-gutter);
}

.home-empty {
  display: grid;
  flex: 1;
  place-content: center;
  justify-items: center;
  gap: 8px;
  padding-block: 36px 56px;
  text-align: center;
}

.home-empty-icon {
  display: grid;
  width: 42px;
  height: 42px;
  margin-block-end: 4px;
  place-items: center;
  border: 1px solid hsl(var(--border));
  border-radius: 10px;
  background: hsl(var(--surface));
  color: hsl(var(--muted-foreground));
}

.home-empty h2 {
  font-size: 16px;
  font-weight: 600;
  letter-spacing: -0.015em;
}

.home-empty p {
  max-width: 34ch;
}

.home-empty-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 8px;
  margin-block-start: 8px;
}

.keychain-section {
  min-width: 0;
  overflow: hidden;
  border-inline-start: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  background: hsl(var(--background));
}

.keychain-section--shell {
  display: flex;
  height: 100%;
  flex-direction: column;
  border-inline-start: 0;
}

.keychains-shell-header {
  position: relative;
  display: flex;
  height: var(--title-row-height, 40px);
  flex: 0 0 auto;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding-inline: 16px calc(10px + var(--pane-controls-width, 0px));
}

.keychains-shell-header::after {
  content: '';
  position: absolute;
  inset-inline: 0;
  bottom: 0;
  border-block-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  pointer-events: none;
}

.keychains-shell-header--controls {
  padding-inline-end: 0;
}

.keychains-content {
  min-width: 242px;
  padding: 16px var(--page-gutter);
}

.keychains-content--shell {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 8px 16px 16px;
}

.keychain-list--shell {
  margin-block-start: 0;
  border-block-start: 0;
}

@media (prefers-reduced-motion: no-preference) {
  .home-columns {
    transition: grid-template-columns var(--right-pane-duration, 210ms)
      var(--motion-ease-panel, cubic-bezier(0.16, 1, 0.3, 1));
  }

  .keychains-enter-active {
    transition:
      opacity 180ms var(--motion-ease-out, cubic-bezier(0.16, 1, 0.3, 1)),
      transform 180ms var(--motion-ease-out, cubic-bezier(0.16, 1, 0.3, 1));
  }

  .keychains-leave-active {
    transition:
      opacity 120ms var(--motion-ease-in, cubic-bezier(0.4, 0, 1, 1)),
      transform 120ms var(--motion-ease-in, cubic-bezier(0.4, 0, 1, 1));
  }

  .keychains-enter-from,
  .keychains-leave-to {
    opacity: 0;
    transform: translateY(-4px);
  }
}

.search {
  position: relative;
  min-width: 110px;
  width: clamp(130px, 24vw, 230px);
  flex: 1 1 130px;
}

.search svg {
  position: absolute;
  inset-block-start: 50%;
  inset-inline-start: 9px;
  transform: translateY(-50%);
  color: hsl(var(--muted-foreground));
  pointer-events: none;
}

.search input {
  padding-inline-start: 29px;
}

.host-viewport {
  isolation: isolate;
}

.host-viewport.is-virtual {
  max-block-size: min(65dvh, 720px);
  overflow: auto;
  overflow-anchor: none;
  scrollbar-gutter: stable;
  scroll-padding-block-start: 8px;
}

.host-match-count {
  margin-block-end: 8px;
}

.host-group {
  display: flex;
  align-items: center;
  gap: 8px;
  padding-block-end: 6px;
  font-size: 13px;
}
.host-group strong,
.keychain-name strong {
  font-weight: 600;
}
.host-group svg {
  flex-shrink: 0;
  color: hsl(var(--muted-foreground));
}
.host-grid {
  display: grid;
  gap: v-bind('cardGap + "px"');
  padding-block-end: v-bind('cardGap + "px"');
}
.keychain-name strong {
  overflow-wrap: anywhere;
}
.protocol-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  container-type: inline-size;
}
.protocol-btn {
  gap: 6px;
  height: 30px;
  min-width: 0;
  padding-inline: 10px;
  font-size: 12px;
  font-weight: 500;
}
.protocol-symbol {
  display: inline-flex;
  position: relative;
  flex: none;
}
.protocol-symbol .proto-dot {
  position: absolute;
  right: -2px;
  bottom: -2px;
  box-shadow: 0 0 0 1.5px hsl(var(--surface));
}
.protocol-btn[data-session-status='connected'] .protocol-symbol {
  color: hsl(var(--status-success));
}
.protocol-btn[data-session-status='connecting'] .proto-dot {
  background: hsl(var(--primary-text));
}
@container (max-width: 290px) {
  .protocol-btn {
    padding-inline: 6px;
    gap: 4px;
  }
}
@container (max-width: 260px) {
  .protocol-actions:has(> .protocol-btn:nth-child(3)) .protocol-btn {
    gap: 3px;
    padding-inline: 5px;
  }
}
@container (max-width: 224px) {
  .protocol-actions:has(> .protocol-btn:nth-child(3)) .protocol-btn {
    padding-inline: 3px;
    gap: 2px;
    font-size: 11px;
  }
}
.host-grid.touch .card-actions button {
  width: 44px;
  height: 44px;
}
.host-grid.touch .protocol-actions,
.host-grid.touch .protocol-btn {
  height: 44px;
}
.proto-dot {
  display: inline-block;
  width: 6px;
  height: 6px;
  flex: 0 0 6px;
  border-radius: 50%;
  background: hsl(var(--muted-foreground));
}

.proto-dot[data-tone='success'] {
  background: hsl(var(--status-success));
}

.proto-dot[data-tone='warning'] {
  background: hsl(var(--status-warning));
}

.proto-dot[data-tone='error'] {
  background: hsl(var(--destructive-text));
}

.card-actions {
  display: flex;
  justify-content: end;
  align-items: center;
  gap: 2px;
}

.keychain-list {
  margin-block-start: 12px;
}

.keychain-list li {
  display: flex;
  min-height: 54px;
  align-items: center;
  gap: 5px;
}

.keychain-name {
  display: flex;
  flex: 1;
  min-width: 0;
  align-items: center;
  gap: 9px;
  margin-inline-start: -8px;
  border-radius: 8px;
  padding: 8px;
  text-align: start;
}

.keychain-name:hover {
  background: var(--list-hover-bg);
}

.keychain-name small {
  display: block;
  margin-block-start: 2px;
}

.keychain-icon {
  display: grid;
  width: 29px;
  height: 29px;
  flex: 0 0 29px;
  place-items: center;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  color: hsl(var(--muted-foreground));
}

.empty-row {
  padding-block: 15px;
}

@media (max-width: 620px) {
  .home-columns,
  .home-columns[data-keychains-collapsed='true'] {
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
    align-content: start;
  }

  .keychain-section {
    border-inline-start: 0;
    border-block-start: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
    scroll-margin-block-start: 16px;
  }
}

@media (max-width: 440px) {
  .search {
    min-width: 72px;
    width: auto;
  }
}

:global(.app-shell:not([data-touch]) .app-main-bar:has(.session-tabs) .home-actions .search) {
  flex: none;
  width: clamp(90px, calc(100cqw - 552px), 220px);
  min-width: 0;
}
@container main-bar (max-width: 500px) {
  :global(.app-shell:not([data-touch]) .home-actions .search) {
    flex: none;
    width: clamp(70px, calc(100cqw - 290px), 130px);
    min-width: 0;
  }
}
</style>
