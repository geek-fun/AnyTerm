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
          v-if="app.keychainsCollapsed"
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
          <p class="subtle">{{ $t('home.noHosts') }}</p>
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

          <table class="host-table" :aria-rowcount="inventory.length">
            <colgroup>
              <col />
              <col class="host-protocols-col" />
              <col class="host-menu-col" />
            </colgroup>
            <tbody>
              <tr v-if="windowRows.before" aria-hidden="true" class="host-spacer">
                <td colspan="3" :style="{ height: `${windowRows.before}px` }" />
              </tr>
              <template v-for="row in windowRows.rows" :key="row.key">
                <tr v-if="row.kind === 'group'" class="host-group" :aria-rowindex="row.index + 1">
                  <th colspan="3" scope="row">
                    <div class="flex items-center gap-2">
                      <Folder :size="14" aria-hidden="true" />
                      <strong class="truncate" :title="row.label">{{ row.label }}</strong>
                      <span class="subtle">{{ row.count }}</span>
                    </div>
                  </th>
                </tr>

                <tr
                  v-else
                  class="host-row"
                  :data-host-id="row.host.id"
                  :aria-rowindex="row.index + 1"
                >
                  <td>
                    <div class="host-name">
                      <span
                        class="host-marker"
                        :data-host-color="row.host.color"
                        aria-hidden="true"
                      >
                        <component :is="hostIcon(row.host.icon)" :size="16" />
                      </span>
                      <div class="min-w-0 flex-1">
                        <div class="flex flex-wrap items-center gap-1.5">
                          <button
                            :id="`host-detail-${row.host.id}`"
                            type="button"
                            class="host-name-btn ui-pressable truncate text-start"
                            :aria-label="$t('home.openDetails', { name: row.host.name })"
                            @click="openHostDialog(`host-detail-${row.host.id}`, row.host)"
                          >
                            <Star
                              v-if="isFavorite(row.host)"
                              class="mr-1 inline text-[hsl(var(--status-warning))]"
                              :size="12"
                              fill="currentColor"
                              :aria-label="$t('home.favorites')"
                            /><strong>{{ row.host.name }}</strong>
                          </button>
                          <Badge
                            v-if="row.host.environment"
                            variant="outline"
                            class="host-env-badge text-[10px] uppercase tracking-wide"
                          >
                            {{ environmentLabel(row.host.environment) }}
                          </Badge>
                          <Badge
                            v-if="hostHasRepairIssue(row.host)"
                            variant="destructive"
                            class="text-[10px]"
                          >
                            {{ $t('home.needsRepair') }}
                          </Badge>
                        </div>
                        <span class="host-address subtle truncate" :title="hostSubtitle(row.host)">
                          {{ hostSubtitle(row.host) }}
                        </span>
                      </div>
                    </div>
                    <div
                      v-if="row.host.tags?.length"
                      class="host-tags"
                      :title="row.host.tags.join(', ')"
                    >
                      <span v-for="tag in row.host.tags" :key="tag" class="host-tag">{{
                        tag
                      }}</span>
                    </div>
                  </td>

                  <td>
                    <div
                      class="protocol-actions"
                      role="group"
                      :aria-label="`${row.host.name} ${$t('home.connections')}`"
                    >
                      <template v-for="group in protocolGroupsFor(row.host)" :key="group.protocol">
                        <!-- Single config & <=1 running session: direct click connects or focuses -->
                        <Button
                          v-if="group.connections.length === 1 && group.runningSessions.length <= 1"
                          :id="`host-launch-${row.host.id}-${group.protocol}`"
                          type="button"
                          size="sm"
                          variant="outline"
                          class="protocol-btn gap-1.5"
                          :data-protocol="group.protocol"
                          :data-state="group.status ?? 'idle'"
                          :aria-label="singleProtocolAria(row.host, group)"
                          @click="
                            handleProtocolClick(
                              row.host,
                              group.connections[0],
                              `host-launch-${row.host.id}-${group.protocol}`,
                            )
                          "
                        >
                          <span
                            v-if="group.status"
                            class="proto-dot"
                            :data-tone="sessionStatusTone(group.status)"
                            aria-hidden="true"
                          />
                          <span>{{ group.label }}</span>
                          <span v-if="group.status" class="sr-only">
                            {{ $t(`sessions.status.${group.status}`) }}
                          </span>
                        </Button>

                        <!-- Multiple configs OR multiple running instances: accessible picker popover -->
                        <Popover v-else>
                          <PopoverTrigger as-child>
                            <Button
                              :id="`host-picker-${row.host.id}-${group.protocol}`"
                              type="button"
                              size="sm"
                              variant="outline"
                              class="protocol-btn gap-1.5"
                              :data-protocol="group.protocol"
                              :data-state="group.status ?? 'idle'"
                              :aria-label="
                                $t('home.chooseConnection', {
                                  protocol: group.label,
                                  name: row.host.name,
                                })
                              "
                            >
                              <span
                                v-if="group.status"
                                class="proto-dot"
                                :data-tone="sessionStatusTone(group.status)"
                                aria-hidden="true"
                              />
                              <span>
                                {{
                                  group.connections.length > 1
                                    ? `${group.label} (${group.connections.length})`
                                    : group.label
                                }}
                              </span>
                              <span
                                v-if="group.runningSessions.length"
                                class="proto-running-count"
                                :title="
                                  $t('home.activeSessions', { count: group.runningSessions.length })
                                "
                              >
                                · {{ group.runningSessions.length }}
                              </span>
                            </Button>
                          </PopoverTrigger>
                          <PopoverContent align="end" class="conn-picker w-80 p-2">
                            <div
                              class="mb-1.5 flex items-center justify-between px-1.5 text-xs text-muted-foreground"
                            >
                              <span>{{
                                $t('home.savedConfigs', { count: group.connections.length })
                              }}</span>
                              <span>{{
                                $t('home.activeSessions', { count: group.runningSessions.length })
                              }}</span>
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
                                      {{ pickerEndpoint(row.host, conn) }}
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
                                          row.host,
                                          conn,
                                          `host-picker-${row.host.id}-${group.protocol}`,
                                          true,
                                        )
                                      "
                                    >
                                      {{ $t('home.newSession') }}
                                    </Button>
                                  </div>
                                </div>
                                <!-- Running instances for this specific connection -->
                                <div
                                  v-if="runningSessionsForConnection(conn.id).length"
                                  class="mt-1.5 flex flex-wrap gap-1 border-t border-border pt-1.5"
                                >
                                  <Button
                                    v-for="(live, idx) in runningSessionsForConnection(conn.id)"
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
                        v-if="!protocolGroupsFor(row.host).length"
                        type="button"
                        size="sm"
                        variant="ghost"
                        class="text-xs text-muted-foreground"
                        @click="openHostDialog(`host-detail-${row.host.id}`, row.host)"
                      >
                        {{ $t('home.noConnections') }}
                      </Button>
                    </div>
                  </td>

                  <td>
                    <div class="row-actions">
                      <DropdownMenu>
                        <DropdownMenuTrigger as-child>
                          <Button
                            :id="`host-actions-${row.host.id}`"
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            :aria-label="$t('home.hostActions', { name: row.host.name })"
                          >
                            <Ellipsis :size="17" aria-hidden="true" />
                          </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="end">
                          <DropdownMenuItem @select="toggleFavorite(row.host)">
                            {{ $t(isFavorite(row.host) ? 'home.unfavorite' : 'home.favorite') }}
                          </DropdownMenuItem>
                          <DropdownMenuItem
                            @select="openHostDialog(`host-actions-${row.host.id}`, row.host)"
                          >
                            {{ $t('ssh.operations.edit') }}
                          </DropdownMenuItem>
                          <DropdownMenuItem
                            v-if="hostRecords.length > 1 && row.host.connections.length"
                            @select="moveDialog?.open(row.host)"
                          >
                            {{ $t('home.moveConnection') }}
                          </DropdownMenuItem>
                          <DropdownMenuItem
                            v-if="firstSshConnection(row.host)"
                            @select="
                              forwarding?.open(
                                connectionToSshConnection(row.host, firstSshConnection(row.host)!),
                                `host-actions-${row.host.id}`,
                              )
                            "
                          >
                            {{ $t('forwarding.title') }}
                          </DropdownMenuItem>
                          <DropdownMenuItem
                            v-if="firstSshConnection(row.host)"
                            @select="toggleHostWatch(firstSshConnection(row.host)!.id)"
                          >
                            {{
                              $t(
                                monitoring.watched.includes(firstSshConnection(row.host)!.id)
                                  ? 'monitoring.unwatchHost'
                                  : 'monitoring.watchHost',
                              )
                            }}
                          </DropdownMenuItem>
                          <DropdownMenuSeparator />
                          <DropdownMenuItem
                            class="text-destructive-text"
                            @select="
                              requestRemoval(`host-actions-${row.host.id}`, { host: row.host })
                            "
                          >
                            {{ $t('common.remove') }}
                          </DropdownMenuItem>
                        </DropdownMenuContent>
                      </DropdownMenu>
                    </div>
                  </td>
                </tr>
              </template>
              <tr v-if="windowRows.after" aria-hidden="true" class="host-spacer">
                <td colspan="3" :style="{ height: `${windowRows.after}px` }" />
              </tr>
            </tbody>
          </table>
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
                      · {{ $t('home.linkedHosts', linkedConnections(secret).length) }}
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
                      · {{ $t('home.linkedHosts', linkedConnections(secret).length) }}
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

    <HostEditorDialog
      ref="hostDialog"
      @add-keychain="type => openKeyDialog('host-add-keychain', undefined, type)"
      @close-auto-focus="restoreDialogFocus($event, 'host')"
    />
    <MoveConnectionDialog ref="moveDialog" />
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
import {
  Check,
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
import { accountStatus } from '@/common/account';
import { hostIcon } from '@/common/hostMarkers';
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
const toggleHostWatch = (connectionId: string) => monitoring.toggleWatch(connectionId);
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
type HomeDialog = 'host' | 'keychain' | 'remove' | 'transfer';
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
    const skipped = sessionStore.restoreLayout(
      hostRecords.value,
      [defaultLocalShell, ...localShells.value],
      { desktopEntitled: Boolean(accountStatus.value?.ultimate) },
    );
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

const hostHasRepairIssue = (host: HostRecord) => host.connections.some(c => Boolean(c.repairIssue));

const firstSshConnection = (host: HostRecord) => host.connections.find(c => c.protocol === 'ssh');

const hostSubtitle = (host: HostRecord) => {
  if (host.address.trim()) return host.address.trim();
  const first = host.connections[0];
  return first ? formatEndpoint(first.effectiveHost, first.port) : '';
};

const runningSessionsForConnection = (connectionId: string): WorkspaceSession[] =>
  sessionStore.sessions.filter(
    s =>
      (s.kind === 'ssh' && s.connection.id === connectionId) ||
      ((s.kind === 'rdp' || s.kind === 'vnc') && s.connectionId === connectionId),
  );

type ProtocolGroup = {
  protocol: ConnectionProtocol;
  label: string;
  connections: ConnectionRecord[];
  runningSessions: WorkspaceSession[];
  status?: SessionStatus;
};

const protocolOrder: ConnectionProtocol[] = ['ssh', 'rdp', 'vnc'];

const protocolGroupsFor = (host: HostRecord): ProtocolGroup[] => {
  const visibleProtocols = touchTerminal ? (['ssh'] as ConnectionProtocol[]) : protocolOrder;
  const groups: ProtocolGroup[] = [];
  for (const protocol of visibleProtocols) {
    const list = host.connections.filter(c => c.protocol === protocol);
    if (!list.length) continue;
    const running = list.flatMap(c => runningSessionsForConnection(c.id));
    const status: SessionStatus | undefined = running.some(s => s.status === 'connected')
      ? 'connected'
      : running.some(s => s.status === 'connecting')
        ? 'connecting'
        : running.some(s => s.status === 'error')
          ? 'error'
          : running.some(s => s.status === 'disconnected')
            ? 'disconnected'
            : undefined;
    groups.push({
      protocol,
      label: protocol.toUpperCase(),
      connections: list,
      runningSessions: running,
      status,
    });
  }
  return groups;
};

const singleProtocolAria = (host: HostRecord, group: ProtocolGroup) => {
  const conn = group.connections[0];
  const account = connectionAccount(conn, secrets.value);
  const statusText = group.status ? t(`sessions.status.${group.status}`) : '';
  if (group.protocol === 'ssh') {
    if (group.runningSessions.length === 1) {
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
  const active = sessionStore.sshSessions.find(
    s =>
      s.connection.id === req.sshConnection?.id &&
      (s.status === 'connected' || s.status === 'connecting'),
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

// Search across host name, address, environment, group, tags AND all child connections' labels, accounts, protocols, overrides.
const searchIndex = computed(() =>
  hostRecords.value.map(host => ({
    host,
    fields: [
      host.name,
      host.address,
      host.environment,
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
  | { kind: 'group'; key: string; label: string; count: number }
  | { kind: 'host'; key: string; host: HostRecord };

const groupHeight = 36;
const hostHeight = 68;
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
      });
    }
    rows.push(...hosts.map(host => ({ kind: 'host' as const, key: `host-${host.id}`, host })));
  }
  let offset = 0;
  return rows.map((row, index) => {
    const top = offset;
    offset += row.kind === 'group' ? groupHeight : hostHeight;
    return { ...row, index, top, end: offset };
  });
});

const hostViewport = useTemplateRef<HTMLDivElement>('hostViewport');
const { height: viewportHeight } = useElementSize(hostViewport);
const scrollTop = ref(0);
const onHostScroll = () => {
  scrollTop.value = hostViewport.value?.scrollTop ?? 0;
};
const virtualized = computed(() => inventory.value.length >= 50);
const windowRows = computed(() => {
  const rows = inventory.value;
  if (!virtualized.value) return { rows, before: 0, after: 0 };
  const overscan = 5 * hostHeight;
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

const resetHostScroll = () => {
  if (hostViewport.value) hostViewport.value.scrollTop = 0;
  scrollTop.value = 0;
};
watch([query, virtualized], resetHostScroll);

const toggleKeychains = async (event?: MouseEvent) => {
  app.keychainsCollapsed = !app.keychainsCollapsed;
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
  options?: { expandConnectionId?: string; addProtocol?: ConnectionProtocol },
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

const openKeyDialog = (opener: string, key?: Secret, type?: SecretType) => {
  dialogOpeners.keychain = opener;
  keyDialog.value?.open(key, type);
};

const restoreDialogFocus = (event: Event, dialog: HomeDialog) => {
  event.preventDefault();
  const opener = dialogOpeners[dialog];
  const fallback = opener === 'host-add-keychain' ? 'host-editor-save' : 'home-add-item';
  const target = document.getElementById(opener ?? fallback) ?? document.getElementById(fallback);
  target?.focus();
};

const linkedConnections = (secret: Secret) =>
  hostRecords.value.flatMap(host => host.connections.filter(c => c.secretId === secret.id));

const requestRemoval = async (opener: string, target: Removal) => {
  if ('key' in target && linkedConnections(target.key).length) {
    toast.error(t('home.keychainInUse', { name: target.key.name }));
    return;
  }
  dialogOpeners.remove = opener;
  removeDependencies.value = [];
  pending.value = target;
  if ('host' in target) {
    try {
      removeDependencies.value = await hostStore.previewRemoveHost(target.host.id);
    } catch {
      removeDependencies.value = [];
    }
  }
};

watch(pending, () => (removeError.value = ''));

const remove = async () => {
  if (!pending.value || removing.value) return;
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
  height: 40px;
  flex: 0 0 auto;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding-inline: 16px 10px;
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

.host-table {
  width: calc(100% + 20px);
  margin-inline: -10px;
  table-layout: fixed;
  border-collapse: separate;
  border-spacing: 0;
  text-align: start;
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

.host-protocols-col {
  width: clamp(10.5rem, 34%, 18rem);
}

.host-menu-col {
  width: 2.75rem;
}

.host-table :is(th, td) {
  padding: 8px 6px;
  text-align: start;
}

.host-table .host-row td {
  min-height: 64px;
  padding-block: 6px;
  transition: background-color var(--motion-fast, 150ms) var(--motion-ease-out, ease-out);
}

.host-table .host-row:hover td {
  background: var(--list-hover-bg);
}

.host-table .host-row td:first-child {
  border-start-start-radius: 8px;
  border-end-start-radius: 8px;
  padding-inline-start: 10px;
}

.host-table .host-row td:last-child {
  border-start-end-radius: 8px;
  border-end-end-radius: 8px;
  padding-inline-end: 8px;
}

.host-table .host-group th {
  height: 34px;
  padding: 0 10px;
  border-radius: 6px;
  background: hsl(var(--surface));
  color: hsl(var(--muted-foreground));
  font-size: 12px;
  font-weight: 500;
}

.host-table .host-spacer td {
  padding: 0;
}

.host-name {
  display: flex;
  align-items: center;
  gap: 8px;
}

.host-name-btn {
  display: inline-flex;
  max-width: 100%;
  align-items: center;
  border-radius: 4px;
  padding: 1px 4px;
  margin-inline-start: -4px;
  color: hsl(var(--foreground));
}

.host-name-btn:hover {
  color: hsl(var(--primary-text));
}

.host-marker {
  display: grid;
  width: 29px;
  height: 29px;
  flex: 0 0 29px;
  place-items: center;
  border-radius: 6px;
  background: hsl(var(--host-marker-color, var(--muted-foreground)) / 0.12);
  color: hsl(var(--host-marker-color, var(--muted-foreground)));
}

.host-table strong,
.keychain-name strong {
  font-weight: 600;
}

.keychain-name strong {
  overflow-wrap: anywhere;
}

.host-address {
  display: block;
}

.host-tags {
  display: flex;
  overflow: hidden;
  gap: 4px;
  margin-block-start: 2px;
  margin-inline-start: 37px;
}

.host-tag {
  overflow: hidden;
  padding-inline: 5px;
  border-radius: 4px;
  background: hsl(var(--muted));
  color: hsl(var(--muted-foreground));
  font-size: 11px;
  line-height: 16px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.protocol-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: 4px;
}

.protocol-btn {
  height: 28px;
  padding-inline: 8px;
  font-size: 12px;
  font-weight: 500;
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

.proto-running-count {
  font-size: 11px;
  color: hsl(var(--muted-foreground));
  font-variant-numeric: tabular-nums;
}

.row-actions {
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

  .host-protocols-col {
    width: 9.5rem;
  }
}

@media (max-width: 440px) {
  .search {
    min-width: 72px;
    width: auto;
  }
}
</style>
