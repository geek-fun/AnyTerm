<template>
  <Dialog :open="show" @update:open="setOpen">
    <DialogContent
      mobile="page"
      :mobile-dirty="phone && hostDirty"
      class="host-editor-dialog flex max-h-[calc(100dvh-1.5rem)] flex-col gap-3 max-w-xl overflow-hidden p-4 sm:p-6"
      :show-close="!saving"
      :aria-describedby="undefined"
      @open-auto-focus="focusName"
      @close-auto-focus="$emit('close-auto-focus', $event)"
    >
      <DialogHeader class="shrink-0">
        <DialogTitle>
          <Server :size="18" aria-hidden="true" />
          {{ $t(editingExisting ? 'home.editHost' : 'home.addHost') }}
        </DialogTitle>
      </DialogHeader>

      <div
        id="host-connection-form"
        class="grid min-h-0 flex-1 gap-4 overflow-y-auto"
        @keydown.enter="onFormEnter"
        @input="clearFeedback"
      >
        <!-- Machine identity entered once -->
        <section class="editor-machine grid gap-3">
          <div class="grid gap-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
            <div class="grid gap-1.5">
              <Label for="conn-name">{{ $t('home.displayName') }}</Label>
              <Input
                id="conn-name"
                v-model="draft.name"
                :aria-describedby="fieldErrors.name ? 'name-error' : undefined"
                :disabled="busy"
                :aria-invalid="fieldErrors.name ? 'true' : undefined"
                required
                @input="fieldErrors.name = undefined"
              />
              <p
                v-if="fieldErrors.name"
                id="name-error"
                role="alert"
                class="text-xs text-destructive-text"
              >
                {{ fieldErrors.name }}
              </p>
            </div>
            <div class="grid gap-1.5">
              <Label for="host-address">{{ $t('home.defaultAddress') }}</Label>
              <Input
                id="host-address"
                v-model="draft.address"
                :disabled="busy"
                :aria-invalid="fieldErrors.address ? 'true' : undefined"
                spellcheck="false"
                :placeholder="$t('home.addressHint')"
                :aria-describedby="fieldErrors.address ? 'address-error' : undefined"
                @input="fieldErrors.address = undefined"
              />
              <p
                v-if="fieldErrors.address"
                id="address-error"
                role="alert"
                class="text-xs text-destructive-text"
              >
                {{ fieldErrors.address }}
              </p>
            </div>
          </div>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            class="disclosure"
            :aria-expanded="showOrg"
            aria-controls="host-organization"
            @click="showOrg = !showOrg"
          >
            <ChevronRight :size="14" aria-hidden="true" />
            {{ $t('home.organizeHost') }}
            <span v-if="!showOrg && organizationSummary" class="truncate text-muted-foreground">{{
              organizationSummary
            }}</span>
          </Button>
          <div v-if="showOrg" id="host-organization" class="grid gap-3">
            <div class="grid gap-1.5">
              <Label for="host-environment">{{ $t('home.environment') }}</Label>
              <Select
                :model-value="draft.environment || '__none__'"
                :disabled="busy"
                @update:model-value="
                  val => (draft.environment = val === '__none__' ? null : String(val))
                "
              >
                <SelectTrigger id="host-environment">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="__none__">{{ $t('home.environmentNone') }}</SelectItem>
                  <SelectItem value="production">{{ $t('home.envProduction') }}</SelectItem>
                  <SelectItem value="staging">{{ $t('home.envStaging') }}</SelectItem>
                  <SelectItem value="development">{{ $t('home.envDevelopment') }}</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <HostOrganization
              v-model:group="groupInput"
              v-model:tags="tagsInput"
              v-model:icon="iconInput"
              v-model:color="colorInput"
              :groups="existingGroups"
              :disabled="busy"
            />
          </div>

          <p
            v-if="inheritingCountAfterAddressChange > 0"
            class="editor-notice rounded-md border border-border bg-surface px-3 py-2 text-xs text-muted-foreground"
            role="status"
          >
            {{ $t('home.addressImpact', { count: inheritingCountAfterAddressChange }) }}
          </p>
        </section>

        <section class="connections min-w-0" aria-labelledby="connections-title">
          <div class="grid grid-cols-[minmax(0,1fr)_auto] items-center gap-x-2">
            <div class="contents min-w-0 sm:block">
              <h3 id="connections-title" class="text-sm font-semibold">
                {{ $t('home.connectionMethods') }}
              </h3>
              <p
                v-if="supportsRemoteDesktop && visibleConnections.length < 2"
                id="connections-help"
                class="col-span-2 mt-1 text-xs text-muted-foreground"
              >
                {{ $t('home.addMethodsHelp') }}
              </p>
            </div>
            <Button
              v-if="!supportsRemoteDesktop"
              id="add-connection"
              type="button"
              variant="outline"
              size="sm"
              class="col-start-2 row-start-1 gap-1.5"
              :disabled="busy"
              @click="addSsh"
            >
              <Plus :size="14" aria-hidden="true" /> {{ $t('home.addSsh') }}
            </Button>
            <DropdownMenu v-else>
              <DropdownMenuTrigger as-child>
                <Button
                  id="add-connection"
                  type="button"
                  variant="outline"
                  size="sm"
                  class="col-start-2 row-start-1 gap-1.5"
                  :aria-describedby="visibleConnections.length < 2 ? 'connections-help' : undefined"
                  :disabled="busy"
                >
                  <Plus :size="14" aria-hidden="true" /> {{ $t('home.addConnection') }}
                  <ChevronDown :size="13" aria-hidden="true" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" class="min-w-52" @close-auto-focus="onAddMenuClose">
                <DropdownMenuItem
                  v-for="protocol in protocols"
                  :key="protocol"
                  @select="selectProtocol(protocol)"
                >
                  <component :is="protocolIcons[protocol]" :size="15" aria-hidden="true" />
                  {{ protocol.toUpperCase() }} · {{ $t(descriptions[protocol]) }}
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
          <div
            v-if="visibleConnections.length"
            class="mt-3 divide-y divide-border border-t border-border"
          >
            <div
              v-for="conn in visibleConnections"
              :key="conn.id"
              class="connection-entry"
              :data-protocol="conn.protocol"
              :data-expanded="expandedId === conn.id || undefined"
            >
              <div class="flex min-w-0 items-center gap-1 py-1">
                <button
                  :id="'edit-conn-' + conn.id"
                  type="button"
                  class="connection-heading ui-pressable"
                  :disabled="busy"
                  :aria-expanded="phone ? undefined : expandedId === conn.id"
                  :aria-controls="'fields-' + conn.id"
                  @click="toggleExpand(conn.id)"
                >
                  <component
                    :is="protocolIcons[conn.protocol]"
                    :size="16"
                    aria-hidden="true"
                    class="shrink-0"
                  />
                  <span class="min-w-0 flex-1">
                    <span class="flex flex-wrap items-center gap-x-2 gap-y-1">
                      <span class="font-semibold">{{ conn.protocol.toUpperCase() }}</span>
                      <span class="truncate text-muted-foreground">{{ connectionName(conn) }}</span>
                      <Badge v-if="conn.repairIssue" variant="destructive">{{
                        $t('home.needsRepair')
                      }}</Badge>
                    </span>
                    <span
                      v-if="connectionSummary(conn)"
                      class="block truncate text-xs text-muted-foreground"
                      :title="connectionSummary(conn)"
                      >{{ connectionSummary(conn) }}</span
                    >
                  </span>
                  <ChevronRight
                    class="shrink-0 text-muted-foreground"
                    :size="15"
                    aria-hidden="true"
                  />
                </button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  class="text-muted-foreground hover:text-destructive-text"
                  :aria-label="$t('home.removeMethod', { name: removalName(conn) })"
                  :disabled="busy"
                  @click="removeConnection(conn)"
                >
                  <Trash2 :size="15" aria-hidden="true" />
                </Button>
              </div>
              <HostConnectionPanel
                v-if="expandedId === conn.id"
                :id="'fields-' + conn.id"
                :busy="busy"
                :target="draft.name.trim() || draft.address.trim()"
                :initial-focus="panelFocus"
                class="conn-body grid min-w-0 gap-3 pb-3 pt-1"
                :aria-describedby="connectionErrors[conn.id] ? 'error-' + conn.id : undefined"
                @back="returnToHost(conn.id)"
                @input="clearFeedback"
              >
                <p v-if="conn.repairIssue" class="text-xs text-destructive-text" role="alert">
                  {{ $t('home.repairHelp', { issue: conn.repairIssue }) }}
                </p>
                <label v-if="conn.repairIssue" class="flex items-start gap-2 text-xs">
                  <input
                    v-model="confirmedRepairs"
                    type="checkbox"
                    :value="conn.id"
                    :disabled="busy"
                  />
                  {{ $t('home.confirmRepair') }}
                </label>
                <p
                  v-if="connectionErrors[conn.id]"
                  :id="'error-' + conn.id"
                  role="alert"
                  class="text-sm text-destructive-text"
                >
                  {{ connectionErrors[conn.id] }}
                </p>

                <template v-if="conn.protocol === 'ssh'">
                  <Tabs v-model="sshSubTab" class="grid min-w-0 gap-1">
                    <TabsList class="login-tabs h-auto w-full flex-wrap justify-start">
                      <TabsTrigger value="login">{{ $t('home.signInTab') }}</TabsTrigger>
                      <TabsTrigger value="route">{{ $t('sshRoute.title') }}</TabsTrigger>
                      <TabsTrigger value="advanced">{{ $t('home.optionsTab') }}</TabsTrigger>
                      <TabsTrigger v-if="!phone && isSavedConnection(conn.id)" value="forwarding">
                        {{ $t('forwarding.title') }}
                      </TabsTrigger>
                      <TabsTrigger value="ai">{{ $t('assistant.hostTab') }}</TabsTrigger>
                    </TabsList>
                    <TabsContent value="login" class="grid gap-3">
                      <div class="account-row">
                        <div class="grid gap-1">
                          <Label :for="`conn-user-${conn.id}`">{{ $t('secret.username') }}</Label>
                          <Input
                            :id="`conn-user-${conn.id}`"
                            v-model="conn.username"
                            :disabled="busy"
                            :placeholder="linkedKeychain(conn)?.username || ''"
                            spellcheck="false"
                          />
                        </div>
                        <div class="grid gap-1">
                          <Label :for="`conn-port-${conn.id}`">{{ $t('ssh.port') }}</Label>
                          <Input
                            :id="`conn-port-${conn.id}`"
                            v-model.number="conn.port"
                            type="number"
                            min="1"
                            max="65535"
                            :disabled="busy"
                            required
                          />
                        </div>
                      </div>
                      <div class="grid gap-3 sm:grid-cols-2">
                        <div class="grid gap-1">
                          <Label for="conn-method">{{ $t('sshAuth.method') }}</Label>
                          <Select
                            :model-value="conn.authMethod"
                            :disabled="busy"
                            @update:model-value="val => changeSshMethod(conn, val as SshAuthMethod)"
                          >
                            <SelectTrigger id="conn-method">
                              <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                              <SelectItem
                                v-if="isUnsupportedMobileAuth(conn)"
                                :value="conn.authMethod"
                                disabled
                              >
                                {{ $t(`sshAuth.${conn.authMethod}`) }}
                              </SelectItem>
                              <SelectItem v-for="m in availableSshMethods" :key="m" :value="m">
                                {{ $t(`sshAuth.${m}`) }}
                              </SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                        <div
                          v-if="!isUnsupportedMobileAuth(conn) && conn.authMethod !== 'agent'"
                          class="grid gap-1"
                        >
                          <Label for="conn-keychain">
                            {{
                              $t(
                                conn.authMethod === 'keyFile'
                                  ? 'sshAuth.passphraseKeychain'
                                  : conn.authMethod === 'keyboardInteractive'
                                    ? 'sshAuth.otpKeychain'
                                    : 'home.keychain',
                              )
                            }}
                          </Label>
                          <div class="flex items-center gap-2">
                            <Select
                              :model-value="conn.secretId || '__prompt__'"
                              :disabled="busy"
                              @update:model-value="
                                val => (conn.secretId = val === '__prompt__' ? null : String(val))
                              "
                            >
                              <SelectTrigger id="conn-keychain" class="min-w-0 flex-1">
                                <SelectValue :placeholder="$t('home.chooseKeychain')" />
                              </SelectTrigger>
                              <SelectContent>
                                <SelectItem
                                  v-if="conn.authMethod !== 'savedKey'"
                                  value="__prompt__"
                                >
                                  {{
                                    $t(
                                      conn.authMethod === 'password'
                                        ? 'home.askOnConnect'
                                        : 'sshAuth.none',
                                    )
                                  }}
                                </SelectItem>
                                <SelectItem
                                  v-for="secret in matchingKeychainsFor(conn)"
                                  :key="secret.id"
                                  :value="secret.id"
                                >
                                  {{ secret.name }}
                                </SelectItem>
                              </SelectContent>
                            </Select>
                            <Tooltip>
                              <TooltipTrigger as-child>
                                <Button
                                  id="host-add-keychain"
                                  type="button"
                                  variant="outline"
                                  size="icon"
                                  :aria-label="$t('home.addKeychain')"
                                  :disabled="busy"
                                  @click="requestAddKeychain(conn)"
                                >
                                  <Plus :size="15" aria-hidden="true" />
                                </Button>
                              </TooltipTrigger>
                              <TooltipContent>{{ $t('home.addKeychain') }}</TooltipContent>
                            </Tooltip>
                          </div>
                        </div>
                      </div>
                      <p
                        v-if="isUnsupportedMobileAuth(conn)"
                        role="alert"
                        class="text-xs text-destructive-text"
                      >
                        {{ $t('sshAuth.desktopOnly') }}
                      </p>

                      <p
                        v-if="isOhos && conn.authMethod === 'keyFile'"
                        class="text-xs text-muted-foreground"
                      >
                        {{ $t('sshAuth.pickEachTime') }}
                      </p>
                      <div v-if="!sandboxed && conn.authMethod === 'keyFile'" class="grid gap-1">
                        <Label :for="`conn-key-file`">{{ $t('sshAuth.identityFile') }}</Label>
                        <div class="flex gap-2">
                          <Input
                            id="conn-key-file"
                            :model-value="conn.identityFile ?? ''"
                            :disabled="busy"
                            @update:model-value="val => (conn.identityFile = String(val) || null)"
                          />
                          <Button
                            type="button"
                            variant="outline"
                            :disabled="busy"
                            @click="browseKeyFile(conn)"
                          >
                            {{ $t('sshAuth.browse') }}
                          </Button>
                        </div>
                      </div>

                      <div
                        v-if="(!sandboxed || isOhos) && conn.authMethod === 'agent'"
                        class="grid gap-2"
                      >
                        <AgentKeys
                          v-if="isOhos"
                          :disabled="busy || loadingAgentKeys === conn.id"
                          show-list
                          @pending="agentBusy = $event"
                          @loaded="conn.agentIdentity = $event"
                          @refresh="loadAgentKeys(conn)"
                        />
                        <div v-else class="grid gap-1">
                          <Label for="conn-agent-socket">{{ $t('sshAuth.agentSocket') }}</Label>
                          <div class="flex gap-2">
                            <Input
                              id="conn-agent-socket"
                              :model-value="conn.agentSocket ?? ''"
                              :disabled="busy"
                              :placeholder="$t('sshAuth.systemAgent')"
                              @update:model-value="val => (conn.agentSocket = String(val) || null)"
                            />
                            <Button
                              type="button"
                              variant="outline"
                              :disabled="busy || loadingAgentKeys === conn.id"
                              @click="loadAgentKeys(conn)"
                            >
                              {{ $t('sshAuth.listKeys') }}
                            </Button>
                          </div>
                        </div>
                        <div
                          v-if="conn.agentIdentity || agentKeysByConn[conn.id]?.length"
                          class="grid gap-1"
                        >
                          <Label :for="`conn-agent-id-${conn.id}`">{{
                            $t('sshAuth.agentIdentity')
                          }}</Label>
                          <Select
                            :model-value="conn.agentIdentity || '__auto__'"
                            :disabled="busy"
                            @update:model-value="
                              val => (conn.agentIdentity = val === '__auto__' ? null : String(val))
                            "
                          >
                            <SelectTrigger :id="`conn-agent-id-${conn.id}`">
                              <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                              <SelectItem value="__auto__">{{
                                $t('sshAuth.automatic')
                              }}</SelectItem>
                              <SelectItem
                                v-if="
                                  conn.agentIdentity &&
                                  !agentKeysByConn[conn.id]?.some(
                                    k => k.fingerprint === conn.agentIdentity,
                                  )
                                "
                                :value="conn.agentIdentity"
                                >{{ conn.agentIdentity }}</SelectItem
                              >
                              <SelectItem
                                v-for="key in agentKeysByConn[conn.id]"
                                :key="key.fingerprint"
                                :value="key.fingerprint"
                              >
                                {{ key.comment || key.fingerprint }}
                              </SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                      </div>
                      <!-- Host key fingerprint visible right on the SSH connection -->
                      <div
                        v-if="isSavedConnection(conn.id)"
                        class="grid gap-1 rounded border border-border bg-card px-2.5 py-2"
                      >
                        <p class="text-xs font-medium">{{ $t('sshRoute.hostKey') }}</p>
                        <p class="break-all font-mono text-xs text-muted-foreground">
                          {{
                            fingerprintError ||
                            fingerprint ||
                            (fingerprint === null
                              ? $t(sandboxed ? 'sshAuth.firstUse' : 'sshRoute.hostKeyFirstUse')
                              : '')
                          }}
                        </p>
                        <Button
                          v-if="fingerprint"
                          type="button"
                          variant="link"
                          size="sm"
                          class="h-auto justify-self-start p-0 text-xs"
                          @click="unpinTarget = trustTarget"
                        >
                          {{ $t('sshRoute.clearKey') }}
                        </Button>
                      </div>
                    </TabsContent>
                    <TabsContent value="route" class="grid gap-2">
                      <label class="flex items-center gap-2 text-xs">
                        <input
                          v-model="conn.useSystemProxy"
                          type="checkbox"
                          class="ui-field"
                          :disabled="busy"
                        />
                        {{ $t('sshRoute.systemProxy') }}
                      </label>
                      <ol
                        v-if="conn.routeHops.length"
                        class="divide-y divide-border rounded border border-border bg-card"
                      >
                        <li
                          v-for="(hopId, idx) in conn.routeHops"
                          :key="hopId"
                          :draggable="!busy && !touchTerminal"
                          class="flex items-center justify-between gap-2 px-2 py-1 text-xs"
                          @dragstart="draggedHop = hopId"
                          @dragend="draggedHop = null"
                          @dragover.prevent
                          @drop.prevent="
                            moveJumpHop(conn, conn.routeHops.indexOf(draggedHop ?? ''), idx)
                          "
                        >
                          <span class="truncate">{{ sshConnectionName(hopId) }}</span>
                          <div class="flex items-center gap-0.5">
                            <Button
                              type="button"
                              size="icon-sm"
                              variant="ghost"
                              :aria-label="
                                $t('sshRoute.moveUp', { host: sshConnectionName(hopId) })
                              "
                              :disabled="busy || idx === 0"
                              @click="moveJumpHop(conn, idx, idx - 1)"
                            >
                              <ArrowUp :size="13" aria-hidden="true" />
                            </Button>
                            <Button
                              type="button"
                              size="icon-sm"
                              variant="ghost"
                              :aria-label="
                                $t('sshRoute.moveDown', { host: sshConnectionName(hopId) })
                              "
                              :disabled="busy || idx === conn.routeHops.length - 1"
                              @click="moveJumpHop(conn, idx, idx + 1)"
                            >
                              <ArrowDown :size="13" aria-hidden="true" />
                            </Button>
                            <Button
                              type="button"
                              size="icon-sm"
                              variant="ghost"
                              :aria-label="
                                $t('sshRoute.removeHop', { host: sshConnectionName(hopId) })
                              "
                              :disabled="busy"
                              @click="conn.routeHops = conn.routeHops.filter(h => h !== hopId)"
                            >
                              <X :size="13" aria-hidden="true" />
                            </Button>
                          </div>
                        </li>
                      </ol>
                      <p v-if="conn.routeHops.length" class="text-xs text-muted-foreground">
                        {{
                          [
                            ...conn.routeHops.map(id => sshConnectionName(id)),
                            draft.name.trim() || $t('sshRoute.target'),
                          ].join(' → ')
                        }}
                      </p>
                      <div class="flex flex-wrap items-center gap-2">
                        <Select
                          :model-value="jumpSelection[conn.id] || undefined"
                          :disabled="busy || !availableJumpsFor(conn).length"
                          @update:model-value="val => (jumpSelection[conn.id] = String(val))"
                        >
                          <SelectTrigger
                            class="min-w-36 flex-1"
                            :aria-label="$t('sshRoute.addHop')"
                          >
                            <SelectValue :placeholder="$t('forwarding.jumpHost')" />
                          </SelectTrigger>
                          <SelectContent>
                            <SelectItem
                              v-for="item in availableJumpsFor(conn)"
                              :key="item.id"
                              :value="item.id"
                            >
                              {{ item.display }}
                            </SelectItem>
                          </SelectContent>
                        </Select>
                        <Button
                          type="button"
                          size="sm"
                          variant="outline"
                          :disabled="busy || !jumpSelection[conn.id]"
                          @click="addJumpHop(conn)"
                        >
                          {{ $t('sshRoute.add') }}
                        </Button>
                      </div>
                    </TabsContent>

                    <TabsContent value="advanced" class="grid gap-2">
                      <HostConnectionOptions
                        v-model:label="conn.label"
                        v-model:address="conn.hostOverride"
                        :host="draft.address"
                        :disabled="busy"
                      />
                      <div class="grid gap-1">
                        <Label :for="`conn-keepalive-${conn.id}`">{{
                          $t('hostLibrary.keepalive')
                        }}</Label>
                        <Input
                          :id="`conn-keepalive-${conn.id}`"
                          :model-value="conn.keepaliveSeconds ?? ''"
                          type="number"
                          min="5"
                          placeholder="30"
                          :disabled="busy"
                          @update:model-value="
                            val => {
                              const n = Number(val);
                              conn.keepaliveSeconds =
                                String(val).trim() && Number.isInteger(n) ? n : null;
                            }
                          "
                        />
                      </div>
                      <details
                        v-if="conn.sshOptions?.length"
                        class="rounded border border-border bg-card px-2.5 py-1.5 text-xs"
                      >
                        <summary class="cursor-pointer font-medium">
                          {{ $t('hostLibrary.sshOptions') }}
                        </summary>
                        <p class="mt-1 text-muted-foreground">
                          {{ $t('hostLibrary.sshOptionsHelp') }}
                        </p>
                        <ul class="mt-1 grid gap-0.5 font-mono">
                          <li v-for="option in conn.sshOptions" :key="option">{{ option }}</li>
                        </ul>
                      </details>
                    </TabsContent>

                    <TabsContent v-if="!phone && isSavedConnection(conn.id)" value="forwarding">
                      <ForwardingDialog :inline-connection="asLegacySshConnection(conn)" />
                    </TabsContent>

                    <TabsContent value="ai" class="grid gap-2">
                      <AccessLevelPicker
                        :model-value="parseConnAiPolicy(conn)"
                        :inherited-policy="assistantConfig.permissionDefaults"
                        allow-inherit
                        :disabled="busy"
                        @update:model-value="val => setConnAiPolicy(conn, val)"
                      />
                      <div class="grid gap-1">
                        <Label :for="`conn-ai-prompt-${conn.id}`">{{
                          $t('assistant.hostPrompt')
                        }}</Label>
                        <textarea
                          :id="`conn-ai-prompt-${conn.id}`"
                          :value="conn.aiPrompt ?? ''"
                          class="ui-field min-h-20 w-full rounded-md border border-input bg-background px-2.5 py-1.5 text-xs"
                          maxlength="4000"
                          :disabled="busy"
                          @input="
                            e => (conn.aiPrompt = (e.target as HTMLTextAreaElement).value || null)
                          "
                        />
                      </div>
                    </TabsContent>
                  </Tabs>
                </template>
                <template v-else>
                  <div class="account-row">
                    <template v-if="conn.protocol === 'rdp'">
                      <div class="grid gap-1">
                        <Label :for="`conn-user-${conn.id}`">{{ $t('desktop.username') }}</Label>
                        <Input
                          :id="`conn-user-${conn.id}`"
                          v-model="conn.username"
                          :disabled="busy"
                          :placeholder="$t('home.windowsUserHint')"
                          spellcheck="false"
                          required
                        />
                      </div>
                    </template>
                    <template v-else>
                      <div class="grid gap-1">
                        <Label :for="`conn-vnc-sec-${conn.id}`">{{
                          $t('desktop.authMethod')
                        }}</Label>
                        <Select
                          :model-value="vncSecurityMode(conn)"
                          :disabled="busy"
                          @update:model-value="val => setVncSecurityMode(conn, String(val))"
                        >
                          <SelectTrigger :id="`conn-vnc-sec-${conn.id}`">
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            <SelectItem value="tls">TLS · VeNCrypt</SelectItem>
                            <SelectItem value="classic">{{ $t('home.vncClassic') }}</SelectItem>
                            <SelectItem value="rsaEncrypted">{{
                              $t('home.vncEncrypted')
                            }}</SelectItem>
                            <SelectItem v-if="conn.desktopSshConnectionId" value="rsaLoginOnly">
                              {{ $t('home.vncLoginOnly') }}
                            </SelectItem>
                          </SelectContent>
                        </Select>
                      </div>
                    </template>
                    <div class="grid gap-1">
                      <Label :for="`conn-port-${conn.id}`">{{ $t('ssh.port') }}</Label>
                      <Input
                        :id="`conn-port-${conn.id}`"
                        v-model.number="conn.port"
                        type="number"
                        min="1"
                        max="65535"
                        :disabled="busy"
                        required
                      />
                    </div>
                  </div>
                  <div
                    v-if="conn.protocol === 'vnc' && conn.desktopPreferences.rsa !== 'off'"
                    class="grid gap-1"
                  >
                    <Label :for="`conn-user-${conn.id}`">{{ $t('secret.username') }}</Label>
                    <Input
                      :id="`conn-user-${conn.id}`"
                      v-model="conn.username"
                      :disabled="busy"
                      spellcheck="false"
                    />
                  </div>
                  <div class="grid gap-1">
                    <Label :for="`conn-keychain-${conn.id}`">{{ $t('desktop.password') }}</Label>
                    <div class="flex items-center gap-2">
                      <Select
                        :model-value="conn.secretId || '__prompt__'"
                        :disabled="busy"
                        @update:model-value="
                          val => (conn.secretId = val === '__prompt__' ? null : String(val))
                        "
                      >
                        <SelectTrigger :id="`conn-keychain-${conn.id}`" class="min-w-0 flex-1">
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="__prompt__">{{ $t('home.askOnConnect') }}</SelectItem>
                          <SelectItem
                            v-for="secret in passwordKeychains"
                            :key="secret.id"
                            :value="secret.id"
                          >
                            {{ secret.name }}
                          </SelectItem>
                        </SelectContent>
                      </Select>
                      <Button
                        type="button"
                        variant="outline"
                        class="gap-1.5 px-2"
                        :aria-label="$t('home.addKeychain')"
                        :disabled="busy"
                        @click="requestAddKeychain(conn)"
                      >
                        <Plus :size="15" aria-hidden="true" />
                        <span class="hidden sm:inline">{{ $t('home.addKeychain') }}</span>
                        <span class="sm:hidden">{{ $t('home.addMethod') }}</span>
                      </Button>
                    </div>
                  </div>
                  <div class="flex flex-wrap items-center justify-between gap-2">
                    <label class="flex items-center gap-2 text-sm">
                      <input
                        v-model="conn.desktopPreferences.viewOnly"
                        type="checkbox"
                        class="ui-field"
                        :disabled="busy"
                      />
                      {{ $t('desktop.viewOnly') }}
                    </label>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      class="disclosure"
                      :aria-expanded="showDesktopOptions"
                      :aria-controls="'options-' + conn.id"
                      @click="showDesktopOptions = !showDesktopOptions"
                    >
                      <ChevronRight :size="14" aria-hidden="true" />{{ $t('home.moreOptions') }}
                    </Button>
                  </div>
                  <div v-if="showDesktopOptions" :id="'options-' + conn.id" class="grid gap-3">
                    <div class="grid gap-3 sm:grid-cols-2">
                      <div class="grid gap-1">
                        <Label :for="`conn-route-${conn.id}`">{{ $t('desktop.route') }}</Label>
                        <Select
                          :model-value="conn.desktopSshConnectionId || '__direct__'"
                          :disabled="busy"
                          @update:model-value="val => setDesktopRoute(conn, String(val))"
                        >
                          <SelectTrigger :id="`conn-route-${conn.id}`">
                            <SelectValue />
                          </SelectTrigger>
                          <SelectContent>
                            <SelectItem value="__direct__">{{ $t('desktop.direct') }}</SelectItem>
                            <SelectItem
                              v-for="sshOpt in availableDesktopSshRoutes"
                              :key="sshOpt.id"
                              :value="sshOpt.id"
                            >
                              SSH · {{ sshOpt.display }}
                            </SelectItem>
                          </SelectContent>
                        </Select>
                      </div>
                      <template v-if="conn.protocol === 'rdp'">
                        <div class="grid gap-1">
                          <Label :for="`conn-res-${conn.id}`">{{ $t('desktop.resolution') }}</Label>
                          <Select
                            v-model="conn.desktopResolution"
                            :disabled="busy || conn.desktopPreferences.span"
                          >
                            <SelectTrigger :id="`conn-res-${conn.id}`">
                              <SelectValue />
                            </SelectTrigger>
                            <SelectContent>
                              <SelectItem v-for="res in desktopResolutions" :key="res" :value="res">
                                {{ res }}
                              </SelectItem>
                            </SelectContent>
                          </Select>
                        </div>
                      </template>
                    </div>
                    <HostConnectionOptions
                      v-model:label="conn.label"
                      v-model:address="conn.hostOverride"
                      :host="draft.address"
                      :disabled="busy"
                      :tunneled="!!conn.desktopSshConnectionId"
                    />
                    <div v-if="conn.protocol === 'rdp'" class="grid gap-2 text-sm">
                      <label class="flex items-center gap-1.5">
                        <input
                          v-model="conn.desktopPreferences.sound"
                          type="checkbox"
                          class="ui-field"
                          :disabled="busy"
                        />
                        {{ $t('desktop.sound') }}
                      </label>
                      <label class="flex items-center gap-1.5">
                        <input
                          v-model="conn.desktopPreferences.span"
                          type="checkbox"
                          class="ui-field"
                          :disabled="busy"
                        />
                        {{ $t('desktop.span') }}
                      </label>
                    </div>
                    <DesktopCertificates />
                  </div>
                </template>
                <template #test>
                  <Button
                    type="button"
                    variant="outline"
                    class="w-full"
                    :disabled="busy || !!conn.repairIssue || isUnsupportedMobileAuth(conn)"
                    :pending="testingConnId === conn.id"
                    :pending-label="$t('home.testing')"
                    @click="testSshConn(conn)"
                    >{{ $t('ssh.test') }}</Button
                  >
                  <Button
                    v-if="isSavedConnection(conn.id)"
                    id="open-host-forwarding"
                    type="button"
                    variant="outline"
                    :disabled="busy"
                    @click="
                      phoneForwarding?.openForHost(
                        asLegacySshConnection(conn),
                        'open-host-forwarding',
                      )
                    "
                  >
                    {{ $t('forwarding.title') }}
                  </Button>
                  <p v-if="testStatus" role="status" class="text-sm">{{ testStatus }}</p>
                  <p v-if="saveError" role="alert" class="text-sm text-destructive-text">
                    {{ saveError }}
                  </p>
                </template>
              </HostConnectionPanel>
            </div>
          </div>
          <Button
            v-if="lastRemoved"
            type="button"
            size="sm"
            variant="link"
            class="mt-1 max-w-full gap-1.5 px-0 text-xs"
            :disabled="busy"
            @click="undoRemove"
          >
            <Undo2 :size="14" aria-hidden="true" /><span class="truncate">{{
              $t('home.undoRemove', { name: removalName(lastRemoved.conn) })
            }}</span>
          </Button>
        </section>
      </div>
      <p
        v-if="testStatus && !phone"
        class="text-xs text-[hsl(var(--status-success))]"
        role="status"
      >
        {{ testStatus }}
      </p>
      <div
        v-if="saveError && !(phone && expandedId)"
        class="rounded-md border border-[hsl(var(--destructive-text)/0.4)] bg-surface px-3 py-2 text-xs text-destructive-text"
        role="alert"
      >
        {{ saveError }}
      </div>
      <DialogFooter
        class="flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-border pt-3"
      >
        <span v-if="saving" class="sr-only" role="status">{{ $t('common.saving') }}</span>
        <Button
          v-if="activeSsh && !phone"
          type="button"
          variant="outline"
          class="me-auto"
          :disabled="busy || !!activeSsh.repairIssue || isUnsupportedMobileAuth(activeSsh)"
          :pending="testingConnId === activeSsh.id"
          :pending-label="$t('home.testing')"
          @click="testSshConn(activeSsh)"
          >{{ $t('ssh.test') }}</Button
        >
        <Button
          id="host-editor-cancel"
          data-page-cancel
          type="button"
          variant="ghost"
          :disabled="saving"
          @click="setOpen(false)"
        >
          {{ $t('dialogOps.cancel') }}
        </Button>
        <DialogPageAction
          ><Button
            id="host-editor-save"
            type="button"
            :disabled="busy || hasUnsupportedMobileAuth"
            :pending="saving"
            :pending-label="$t('common.saving')"
            @click="save"
          >
            {{ $t('common.save') }}
          </Button></DialogPageAction
        >
      </DialogFooter>
    </DialogContent>
  </Dialog>

  <ForwardingDialog v-if="touchTerminal" ref="phoneForwarding" />
  <KeychainDialog
    ref="keyDialog"
    @saved="useAddedKeychain"
    @close-auto-focus="returnFromKeychain"
  />
  <DestructiveConfirmDialog
    :open="Boolean(unpinTarget)"
    :loading="unpinning"
    :title="$t('sshRoute.clearKey')"
    :message="
      unpinTarget
        ? $t('sshRoute.clearKeyMessage', {
            host: formatEndpoint(unpinTarget.host, unpinTarget.port),
          })
        : ''
    "
    :detail="fingerprint ?? undefined"
    :confirm-label="$t('sshRoute.clearKey')"
    @cancel="unpinTarget = null"
    @confirm="confirmUnpinHostKey"
  />
</template>

<script setup lang="ts">
import AgentKeys from './agent-keys.vue';
import { invoke } from '@tauri-apps/api/core';
import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  ChevronRight,
  Undo2,
  Monitor,
  MonitorSmartphone,
  Plus,
  Server,
  Terminal,
  Trash2,
  X,
} from 'lucide-vue-next';
import { ulid } from 'ulidx';
import { useI18n } from 'vue-i18n';
import {
  assistantConfig,
  loadAssistantProvider,
  type AiPermissionPolicy,
} from '@/common/assistant';
import {
  connectionAccount,
  connectionToSshConnection,
  defaultDesktopPreferences,
  defaultPortForProtocol,
  describeRoute,
  effectiveHostAddress,
  formatEndpoint,
  type ConnectionProtocol,
  type ConnectionRecord,
  type HostRecord,
} from '@/common/hosts';
import {
  createSshAuthentication,
  listSshAgentIdentities,
  pickSshKeyFile,
  sshErrorText,
  testSshConnection,
  type AgentIdentity,
} from '@/common/ssh';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import { AccessLevelPicker } from '@/components/assistant';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import {
  Dialog,
  DialogContent,
  DialogPageAction,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import {
  isOhos,
  supportsSshAuth,
  sandboxed,
  touchTerminal,
  supportsRemoteDesktop,
} from '@/composables/usePlatform';
import {
  SecretType,
  sshAuthMethods,
  useConnectionStore,
  useSecretStore,
  type SshAuthMethod,
} from '@/store';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import KeychainDialog from '@/views/secret/components/new-key-dialog.vue';
import HostConnectionPanel from './host-connection-panel.vue';
import HostConnectionOptions from './host-connection-options.vue';
import DesktopCertificates from './desktop/certificates.vue';
import ForwardingDialog from './forwarding-dialog.vue';
import HostOrganization from './host-organization.vue';

const emit = defineEmits<{
  'close-auto-focus': [event: Event];
  saved: [host: HostRecord];
}>();

const phone = usePhoneLayout();
const phoneForwarding = ref<InstanceType<typeof ForwardingDialog>>();
const keyDialog = ref<InstanceType<typeof KeychainDialog>>();
const { t } = useI18n();
const connectionStore = useConnectionStore();
const secretStore = useSecretStore();

const desktopResolutions = ['1280x720', '1600x900', '1920x1080', '2560x1440'];
const protocolIcons = { ssh: Terminal, rdp: Monitor, vnc: MonitorSmartphone };
const descriptions = {
  ssh: 'home.terminalMethod',
  rdp: 'home.remoteDesktopMethod',
  vnc: 'home.screenSharingMethod',
};
const protocols = ['ssh', 'rdp', 'vnc'] as const;

const blankHost = (): HostRecord => ({
  id: '',
  name: '',
  address: '',
  environment: null,
  group: null,
  tags: [],
  color: null,
  icon: null,
  favorite: false,
  managedDeviceId: null,
  revision: 1,
  updatedAt: 0,
  connections: [],
});

const show = ref(false);
const editingExisting = ref(false);
const originalHost = ref<HostRecord | null>(null);
const draft = ref<HostRecord>(blankHost());
const expandedId = ref<string | null>(null);
const panelFocus = ref<string>();
const sshSubTab = ref('login');
const showDesktopOptions = ref(false);
const showOrg = ref(false);
const groupInput = ref('');
const tagsInput = ref('');
const iconInput = ref('server');
const colorInput = ref('default');
const saving = ref(false);
const testingConnId = ref<string | null>(null);
const testStatus = ref('');
const saveError = ref('');
const fieldErrors = reactive<{ name?: string; address?: string }>({});
const connectionErrors = reactive<Record<string, string>>({});
const jumpSelection = reactive<Record<string, string>>({});
const fingerprint = ref<string | null>();
const fingerprintError = ref('');
const unpinTarget = shallowRef<{ host: string; port: number } | null>(null);
const lastRemoved = ref<{ conn: ConnectionRecord; index: number } | null>(null);
const pendingKeychainConnId = ref<string | null>(null);
const agentKeysByConn = reactive<Record<string, AgentIdentity[]>>({});
const loadingAgentKeys = ref<string | null>(null);

const isUnsupportedMobileAuth = (conn: ConnectionRecord) =>
  conn.protocol === 'ssh' && !supportsSshAuth(conn.authMethod);
const hasUnsupportedMobileAuth = computed(() =>
  draft.value.connections.some(isUnsupportedMobileAuth),
);
const loadAgentKeys = async (conn: ConnectionRecord) => {
  loadingAgentKeys.value = conn.id;
  saveError.value = '';
  try {
    agentKeysByConn[conn.id] = await listSshAgentIdentities(conn.agentSocket ?? '');
  } catch (error) {
    saveError.value = sshErrorText(error, t);
  } finally {
    loadingAgentKeys.value = null;
  }
};
const clearFeedback = () => {
  testStatus.value = '';
  saveError.value = '';
  if (expandedId.value) delete connectionErrors[expandedId.value];
};
const onFormEnter = (event: KeyboardEvent) => {
  const target = event.target as HTMLElement | null;
  if (
    !event.isComposing &&
    target instanceof HTMLInputElement &&
    target.type !== 'checkbox' &&
    !target.closest('form')
  ) {
    event.preventDefault();
    void save();
  }
};

const agentBusy = ref(false);
const busy = computed(() => agentBusy.value || saving.value || Boolean(testingConnId.value));
const availableSshMethods = sshAuthMethods.filter(supportsSshAuth);
const existingGroups = computed(() =>
  Array.from(
    new Set(
      connectionStore.hostRecords.map(h => h.group?.trim()).filter((g): g is string => Boolean(g)),
    ),
  ).sort(),
);
const passwordKeychains = computed(() =>
  secretStore.secrets.filter(s => s.type === SecretType.PASSWORD),
);

const visibleConnections = computed(() =>
  draft.value.connections.filter(conn => supportsRemoteDesktop || conn.protocol === 'ssh'),
);
const activeSsh = computed(() =>
  visibleConnections.value.find(c => c.id === expandedId.value && c.protocol === 'ssh'),
);
const organizationSummary = computed(() => {
  const environment = draft.value.environment;
  const label =
    environment === 'production'
      ? t('home.envProduction')
      : environment === 'development'
        ? t('home.envDevelopment')
        : environment === 'staging'
          ? t('home.envStaging')
          : environment;
  return [label, groupInput.value, tagsInput.value].filter(Boolean).join(' · ');
});

const isSavedConnection = (connId: string) =>
  Boolean(originalHost.value?.connections.some(c => c.id === connId));

const inheritingCountAfterAddressChange = computed(() => {
  if (!editingExisting.value || !originalHost.value) return 0;
  if (originalHost.value.address.trim() === draft.value.address.trim()) return 0;
  return draft.value.connections.filter(c => isSavedConnection(c.id) && !c.hostOverride?.trim())
    .length;
});

const allSshPool = computed(() => {
  const items: { id: string; display: string }[] = [];
  const seen = new Set<string>();
  const draftSsh = draft.value.connections.filter(c => c.protocol === 'ssh');
  for (const conn of draftSsh) {
    seen.add(conn.id);
    const label = conn.label.trim() || conn.username.trim();
    const base = draft.value.name.trim() || t('home.thisHost');
    const display = draftSsh.length > 1 || conn.label.trim() ? `${base} · ${label || 'SSH'}` : base;
    items.push({ id: conn.id, display });
  }
  for (const host of connectionStore.hostRecords) {
    if (host.id === draft.value.id) continue;
    const hostSsh = host.connections.filter(c => c.protocol === 'ssh');
    for (const conn of hostSsh) {
      if (seen.has(conn.id)) continue;
      seen.add(conn.id);
      const account = connectionAccount(conn, secretStore.secrets);
      const label = conn.label.trim() || account;
      const display =
        hostSsh.length > 1 || conn.label.trim() ? `${host.name} · ${label || 'SSH'}` : host.name;
      items.push({ id: conn.id, display });
    }
  }
  return items;
});

const availableDesktopSshRoutes = computed(() => allSshPool.value);

const availableJumpsFor = (conn: ConnectionRecord) =>
  allSshPool.value.filter(item => item.id !== conn.id && !conn.routeHops.includes(item.id));

const sshConnectionName = (id: string) =>
  allSshPool.value.find(item => item.id === id)?.display ?? id;

const effectiveDestination = (conn: ConnectionRecord) => {
  const address = conn.desktopSshConnectionId
    ? '127.0.0.1'
    : conn.hostOverride?.trim() || draft.value.address.trim();
  return address && conn.port ? formatEndpoint(address, conn.port) : '';
};

const connectionName = (conn: ConnectionRecord) => {
  if (conn.label.trim()) return conn.label.trim();
  const matches = visibleConnections.value.filter(c => c.protocol === conn.protocol);
  const name = t(descriptions[conn.protocol]);
  return matches.length > 1 ? name + ' ' + (matches.findIndex(c => c.id === conn.id) + 1) : name;
};

const removalName = (conn: ConnectionRecord) =>
  [conn.protocol.toUpperCase(), conn.label.trim() || connectionAccount(conn, secretStore.secrets)]
    .filter(Boolean)
    .join(' · ');

const connectionSummary = (conn: ConnectionRecord) => {
  const endpoint = effectiveDestination(conn);
  const account = connectionAccount(conn, secretStore.secrets);
  const route =
    conn.routeHops.length || conn.desktopSshConnectionId || conn.useSystemProxy
      ? routeLabel(conn)
      : '';
  const target = endpoint && account ? account + '@' + endpoint : endpoint;
  return [
    target,
    route,
    conn.protocol !== 'ssh' && conn.desktopPreferences.viewOnly ? t('desktop.viewOnly') : '',
  ]
    .filter(Boolean)
    .join(' · ');
};

const linkedKeychain = (conn: ConnectionRecord) =>
  conn.secretId ? secretStore.secrets.find(s => s.id === conn.secretId) : undefined;

const matchingKeychainsFor = (conn: ConnectionRecord) => {
  if (conn.protocol !== 'ssh') return passwordKeychains.value;
  if (conn.authMethod === 'password') return passwordKeychains.value;
  if (conn.authMethod === 'savedKey')
    return secretStore.secrets.filter(s => s.type === SecretType.SSH_KEY);
  if (conn.authMethod === 'keyFile')
    return secretStore.secrets.filter(s => s.type === SecretType.KEY_PASSPHRASE);
  if (conn.authMethod === 'keyboardInteractive')
    return secretStore.secrets.filter(
      s => (s.type === SecretType.PASSWORD && !!s.otpKind) || s.type === SecretType.OTP_SEED,
    );
  return [];
};

const routeLabel = (conn: ConnectionRecord) => {
  const all = [draft.value, ...connectionStore.hostRecords.filter(h => h.id !== draft.value.id)];
  return describeRoute(conn, all, secretStore.secrets);
};

const vncSecurityMode = (conn: ConnectionRecord) => {
  if (conn.desktopPreferences.rsa === 'encrypted') return 'rsaEncrypted';
  if (conn.desktopPreferences.rsa === 'loginOnly') return 'rsaLoginOnly';
  return conn.desktopTls ? 'tls' : 'classic';
};

const setVncSecurityMode = (conn: ConnectionRecord, mode: string) => {
  if (mode === 'tls') {
    conn.desktopTls = true;
    conn.desktopPreferences.rsa = 'off';
  } else if (mode === 'classic') {
    conn.desktopTls = false;
    conn.desktopPreferences.rsa = 'off';
  } else if (mode === 'rsaEncrypted') {
    conn.desktopTls = false;
    conn.desktopPreferences.rsa = 'encrypted';
  } else if (mode === 'rsaLoginOnly') {
    conn.desktopTls = false;
    conn.desktopPreferences.rsa = 'loginOnly';
  }
};

const setDesktopRoute = (conn: ConnectionRecord, val: string) => {
  if (val === '__direct__') {
    conn.desktopSshConnectionId = null;
    if (conn.hostOverride === '127.0.0.1') conn.hostOverride = null;
    if (conn.desktopPreferences.rsa === 'loginOnly') conn.desktopPreferences.rsa = 'encrypted';
  } else {
    conn.desktopSshConnectionId = val;
    conn.hostOverride = '127.0.0.1';
  }
};

const changeSshMethod = (conn: ConnectionRecord, next: SshAuthMethod) => {
  conn.authMethod = next;
  if (!matchingKeychainsFor(conn).some(key => key.id === conn.secretId)) conn.secretId = null;
  clearFeedback();
};

const addConnection = (protocol: ConnectionProtocol) => {
  const id = ulid();
  const conn: ConnectionRecord = {
    id,
    hostId: draft.value.id,
    label: '',
    protocol,
    hostOverride: null,
    effectiveHost: draft.value.address.trim(),
    port: defaultPortForProtocol(protocol),
    username: '',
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
    desktopTls: protocol === 'rdp' || protocol === 'vnc',
    desktopResolution: '1920x1080',
    desktopSshConnectionId: null,
    desktopPreferences: defaultDesktopPreferences(),
    repairIssue: null,
    revision: 1,
    updatedAt: 0,
  };
  if (
    lastRemoved.value?.conn.protocol === protocol &&
    !isSavedConnection(lastRemoved.value.conn.id)
  ) {
    lastRemoved.value = null;
  }
  draft.value.connections.push(conn);
  revealConnection(id);
  saveError.value = '';
  return conn;
};

const focusField = (id: string) =>
  nextTick(() => {
    const field = document.getElementById(id);
    field?.focus({ preventScroll: true });
    field?.scrollIntoView({ block: 'nearest' });
  });

const revealConnection = (id: string | null, field?: string) => {
  panelFocus.value = field;
  expandedId.value = id;
  sshSubTab.value = 'login';
  showDesktopOptions.value = false;
  testStatus.value = '';
};

const focusConnection = (conn: ConnectionRecord) =>
  focusField((conn.protocol === 'vnc' ? 'conn-vnc-sec-' : 'conn-user-') + conn.id);

const addSsh = () => {
  const conn = addConnection('ssh');
  if (phone.value) panelFocus.value = 'conn-user-' + conn.id;
  else void focusConnection(conn);
};
let addedFromMenu: ConnectionRecord | undefined;
const selectProtocol = (protocol: ConnectionProtocol) => {
  addedFromMenu = addConnection(protocol);
};
const onAddMenuClose = (event: Event) => {
  if (!addedFromMenu) return;
  event.preventDefault();
  void focusConnection(addedFromMenu);
  addedFromMenu = undefined;
};

const removeConnection = (conn: ConnectionRecord) => {
  const index = draft.value.connections.findIndex(c => c.id === conn.id);
  if (index < 0) return;
  draft.value.connections.splice(index, 1);
  lastRemoved.value = { conn: structuredClone(toRaw(conn)), index };
  if (expandedId.value === conn.id) revealConnection(null);
  delete connectionErrors[conn.id];
  saveError.value = '';
  void focusField('add-connection');
};

const undoRemove = () => {
  if (!lastRemoved.value) return;
  const { conn, index } = lastRemoved.value;
  draft.value.connections.splice(Math.min(index, draft.value.connections.length), 0, conn);
  lastRemoved.value = null;
  revealConnection(conn.id);
  if (!phone.value) void focusConnection(conn);
};

const returnToHost = (id: string) => {
  saveError.value = '';
  revealConnection(null);
  void focusField('edit-conn-' + id);
};

const toggleExpand = (connId: string) => {
  revealConnection(expandedId.value === connId ? null : connId);
};

// Trust follows the draft endpoint, even when a saved connection keeps its ID.
const trustTarget = computed(() => {
  const conn = activeSsh.value;
  if (!show.value || !conn || !isSavedConnection(conn.id)) return null;
  const host = conn.hostOverride?.trim() || draft.value.address.trim();
  const port = Number(conn.port);
  return host && Number.isInteger(port) && port > 0 && port <= 65535 ? { host, port } : null;
});
let fingerprintRequest = 0;
const loadHostFingerprint = async () => {
  const target = trustTarget.value;
  const request = ++fingerprintRequest;
  fingerprint.value = undefined;
  fingerprintError.value = '';
  if (!target) return;
  try {
    const key = await invoke<string | null>('ssh_host_fingerprint', target);
    if (request === fingerprintRequest) fingerprint.value = key;
  } catch {
    if (request === fingerprintRequest) fingerprintError.value = t('sshRoute.trustError');
  }
};
watch(
  trustTarget,
  () => {
    unpinTarget.value = null;
    void loadHostFingerprint();
  },
  { flush: 'sync' },
);

const unpinning = ref(false);
const confirmUnpinHostKey = async () => {
  const target = unpinTarget.value;
  if (!target || target !== trustTarget.value || unpinning.value) return;
  unpinning.value = true;
  try {
    await invoke('unpin_ssh_host', target);
    if (target === trustTarget.value) await loadHostFingerprint();
  } catch (failure) {
    if (target === trustTarget.value) saveError.value = sshErrorText(failure, t);
  } finally {
    unpinning.value = false;
    unpinTarget.value = null;
  }
};

const addJumpHop = (conn: ConnectionRecord) => {
  const hop = jumpSelection[conn.id];
  if (!hop || conn.routeHops.includes(hop)) return;
  conn.routeHops.push(hop);
  jumpSelection[conn.id] = '';
};

const draggedHop = ref<string | null>(null);
const moveJumpHop = (conn: ConnectionRecord, from: number, to: number) => {
  if (busy.value || from < 0 || from === to || to < 0 || to >= conn.routeHops.length) return;
  const [item] = conn.routeHops.splice(from, 1);
  conn.routeHops.splice(to, 0, item);
};

const browseKeyFile = async (conn: ConnectionRecord) => {
  const picked = await pickSshKeyFile();
  if (picked) conn.identityFile = picked;
};

const requestAddKeychain = (conn: ConnectionRecord) => {
  pendingKeychainConnId.value = conn.id;
  const kind =
    conn.protocol !== 'ssh'
      ? SecretType.PASSWORD
      : conn.authMethod === 'savedKey'
        ? SecretType.SSH_KEY
        : conn.authMethod === 'keyFile'
          ? SecretType.KEY_PASSPHRASE
          : conn.authMethod === 'keyboardInteractive'
            ? SecretType.OTP_SEED
            : SecretType.PASSWORD;
  keyDialog.value?.open(undefined, kind);
};

const useAddedKeychain = (id: string) => {
  const conn = draft.value.connections.find(item => item.id === pendingKeychainConnId.value);
  if (conn && matchingKeychainsFor(conn).some(key => key.id === id)) conn.secretId = id;
};
const returnFromKeychain = (event: Event) => {
  event.preventDefault();
  pendingKeychainConnId.value = null;
  void focusField('host-add-keychain');
};

const asLegacySshConnection = (conn: ConnectionRecord) =>
  connectionToSshConnection(draft.value, conn);

const parseConnAiPolicy = (conn: ConnectionRecord): AiPermissionPolicy | null => {
  if (!conn.aiPermissions) return null;
  try {
    return JSON.parse(conn.aiPermissions) as AiPermissionPolicy;
  } catch {
    return null;
  }
};

const setConnAiPolicy = (conn: ConnectionRecord, value: AiPermissionPolicy | null) => {
  conn.aiPermissions = value ? JSON.stringify(value) : null;
};

const testedSystem = ref<{ target: string; name: string }>();
const systemTarget = (conn: ConnectionRecord, address = draft.value.address) =>
  JSON.stringify([
    conn.id,
    conn.protocol,
    conn.desktopSshConnectionId,
    effectiveHostAddress(address, conn),
    conn.port,
    conn.routeHops,
    conn.useSystemProxy,
  ]);
const systemForSave = () => {
  const tested = testedSystem.value;
  if (
    tested &&
    draft.value.connections.some(c => c.protocol === 'ssh' && systemTarget(c) === tested.target)
  )
    return tested.name;
  const original = originalHost.value;
  if (!original || original.address.trim() !== draft.value.address.trim()) return null;
  const previous = new Set(original.connections.map(c => systemTarget(c, original.address)));
  if (previous.size && !draft.value.connections.some(c => previous.has(systemTarget(c))))
    return null;
  return (connectionStore.findHostById(original.id) ?? original).operatingSystem ?? null;
};

let currentTest: ReturnType<typeof createSshAuthentication> | undefined;
const cancelTest = () => {
  currentTest?.cancel();
  currentTest = undefined;
  testingConnId.value = null;
};
onBeforeUnmount(cancelTest);

const testSshConn = async (conn: ConnectionRecord) => {
  if (busy.value) return;
  testStatus.value = '';
  saveError.value = '';
  testingConnId.value = conn.id;
  const returnFocus = document.getElementById('host-editor-cancel') ?? undefined;
  const auth = createSshAuthentication(returnFocus);
  currentTest = auth;
  try {
    const target = systemTarget(conn);
    const name = await testSshConnection(asLegacySshConnection(conn), auth.onAuth);
    if (currentTest !== auth) return;
    if (name && target === systemTarget(conn)) testedSystem.value = { target, name };
    testStatus.value = [t('ssh.testSuccess'), name].filter(Boolean).join(' · ');
  } catch (error) {
    if (currentTest === auth) saveError.value = sshErrorText(error, t);
  } finally {
    auth.finish();
    if (currentTest === auth) {
      currentTest = undefined;
      testingConnId.value = null;
      void loadHostFingerprint();
      await nextTick();
      if (
        show.value &&
        !currentTest &&
        (!document.activeElement || document.activeElement === document.body)
      )
        returnFocus?.focus();
    }
  }
};

const invalidConnection = (
  conn: ConnectionRecord,
  message: string,
  field: string,
  tab = 'login',
) => {
  connectionErrors[conn.id] = message;
  revealConnection(conn.id, field);
  sshSubTab.value = tab;
  if (!phone.value) void focusField(field);
  return false;
};
const validateDraft = (): boolean => {
  fieldErrors.name = undefined;
  fieldErrors.address = undefined;
  for (const key of Object.keys(connectionErrors)) delete connectionErrors[key];
  if (!draft.value.name.trim()) {
    fieldErrors.name = t('home.nameRequired');
    void focusField('conn-name');
    return false;
  }
  const address = draft.value.address.trim();
  if (
    (!address &&
      (!draft.value.connections.length ||
        draft.value.connections.some(c => !c.hostOverride?.trim()))) ||
    /\s/.test(address)
  ) {
    fieldErrors.address = t('home.addressRequired');
    void focusField('host-address');
    return false;
  }
  for (const conn of visibleConnections.value) {
    if (!Number.isInteger(conn.port) || conn.port < 1 || conn.port > 65535)
      return invalidConnection(conn, t('home.invalidPort'), 'conn-port-' + conn.id);
    if (conn.protocol === 'rdp' && !conn.username.trim())
      return invalidConnection(conn, t('home.windowsUserRequired'), 'conn-user-' + conn.id);
    if (conn.protocol !== 'ssh') continue;
    if (!connectionAccount(conn, secretStore.secrets))
      return invalidConnection(conn, t('home.usernameRequired'), 'conn-user-' + conn.id);
    if (!isOhos && conn.authMethod === 'keyFile' && !conn.identityFile?.trim())
      return invalidConnection(conn, t('sshAuth.keyFileInvalid'), 'conn-key-file');
    if (conn.authMethod === 'savedKey' && !conn.secretId)
      return invalidConnection(conn, t('sessions.credentialMissing'), 'conn-keychain');
    if (conn.keepaliveSeconds != null && conn.keepaliveSeconds < 5)
      return invalidConnection(
        conn,
        t('hostLibrary.keepaliveHelp'),
        'conn-keepalive-' + conn.id,
        'advanced',
      );
  }
  return true;
};

const buildPayload = (): HostRecord => {
  const tags = Array.from(
    new Set(
      tagsInput.value
        .split(/[,，]/)
        .map(item => item.trim())
        .filter(Boolean),
    ),
  );
  const id = draft.value.id || ulid();
  return JSON.parse(
    JSON.stringify({
      ...draft.value,
      id,
      name: draft.value.name.trim(),
      address: draft.value.address.trim(),
      operatingSystem: systemForSave(),
      group: groupInput.value.trim() || null,
      tags,
      icon: iconInput.value === 'server' ? null : iconInput.value || null,
      color: colorInput.value === 'default' ? null : colorInput.value || null,
      connections: draft.value.connections.map(c => ({
        ...c,
        hostId: id,
        effectiveHost:
          c.protocol !== 'ssh' && c.desktopSshConnectionId
            ? '127.0.0.1'
            : effectiveHostAddress(draft.value.address, c),
      })),
    }),
  ) as HostRecord;
};

const confirmedRepairs = ref<string[]>([]);
const save = async () => {
  if (busy.value || hasUnsupportedMobileAuth.value) return;
  saveError.value = '';
  testStatus.value = '';
  if (!validateDraft()) return;
  saving.value = true;
  try {
    const payload = buildPayload();
    if (
      originalHost.value?.connections.some(old => !payload.connections.some(c => c.id === old.id))
    ) {
      const impact = await connectionStore.previewHostImpact(payload);
      const blocked = impact.removedConnections.filter(c => c.blocked);
      if (blocked.length) {
        saveError.value = [
          t('home.dependenciesBlocked'),
          ...blocked.flatMap(c => [
            ...c.dependentJumps.map(j => t('home.dependentJump', { name: j.hostName })),
            ...c.dependentDesktops.map(d => t('home.dependentDesktop', { name: d.hostName })),
          ]),
        ].join(' ');
        return;
      }
    }
    const saved = await connectionStore.saveHostRecord(payload, confirmedRepairs.value);
    emit('saved', saved);
    show.value = false;
  } catch (error) {
    const code = error instanceof Error ? error.message : String(error);
    const messages: Record<string, string> = {
      SSH_HOST_INVALID: 'home.addressRequired',
      DESKTOP_INVALID: 'desktop.errors.DESKTOP_INVALID',
      SSH_JUMP_CYCLE: 'forwarding.jumpCycle',
      SSH_JUMP_IN_USE: 'forwarding.jumpInUse',
      CONNECTION_NEEDS_REPAIR: 'home.needsRepair',
      DESKTOP_HOST_IN_USE: 'desktop.errors.DESKTOP_HOST_IN_USE',
      SSH_KEY_FILE_INVALID: 'sshAuth.keyFileInvalid',
      SSH_CREDENTIAL_MISSING: 'sessions.credentialMissing',
      SSH_USERNAME_REQUIRED: 'home.usernameRequired',
      FORWARD_RULE_RUNNING: 'forwarding.hostRulesRunning',
    };
    saveError.value = t(messages[code] ?? 'home.saveFailed');
  } finally {
    saving.value = false;
  }
};

const hostDirty = computed(() => {
  const original = originalHost.value ?? blankHost();
  return (
    JSON.stringify(draft.value) !== JSON.stringify(original) ||
    groupInput.value !== (original.group ?? '') ||
    tagsInput.value !== (original.tags ?? []).join(', ') ||
    iconInput.value !== (original.icon || 'server') ||
    colorInput.value !== (original.color || 'default') ||
    confirmedRepairs.value.length > 0
  );
});
const focusName = (event: Event) => {
  event.preventDefault();
  if (!phone.value)
    nextTick(() => document.getElementById(showOrg.value ? 'conn-tags' : 'conn-name')?.focus());
};

const setOpen = (next: boolean) => {
  if (!next && saving.value) return;
  show.value = next;
  if (!next) {
    lastRemoved.value = null;
    cancelTest();
    saveError.value = '';
    testStatus.value = '';
  }
};

const open = (
  host?: HostRecord,
  options?: {
    expandConnectionId?: string;
    showOrganization?: boolean;
    addProtocol?: ConnectionProtocol;
    prefillAddress?: string;
  },
) => {
  if (saving.value) return;
  cancelTest();
  saveError.value = '';
  testStatus.value = '';
  confirmedRepairs.value = [];
  addedFromMenu = undefined;
  panelFocus.value = undefined;
  sshSubTab.value = 'login';
  showDesktopOptions.value = false;
  testedSystem.value = undefined;
  showOrg.value = options?.showOrganization ?? false;
  lastRemoved.value = null;
  fieldErrors.name = undefined;
  fieldErrors.address = undefined;
  for (const key of Object.keys(connectionErrors)) delete connectionErrors[key];

  if (host) {
    editingExisting.value = true;
    originalHost.value = structuredClone(toRaw(host));
    draft.value = structuredClone(toRaw(host));
    groupInput.value = host.group ?? '';
    tagsInput.value = (host.tags ?? []).join(', ');
    iconInput.value = host.icon || 'server';
    colorInput.value = host.color || 'default';

    expandedId.value =
      options?.expandConnectionId ??
      (!phone.value && !showOrg.value && visibleConnections.value.length === 1
        ? visibleConnections.value[0].id
        : null);
  } else {
    editingExisting.value = false;
    originalHost.value = null;
    draft.value = blankHost();
    if (options?.prefillAddress) {
      draft.value.address = options.prefillAddress;
      draft.value.name = options.prefillAddress;
    }
    groupInput.value = '';
    tagsInput.value = '';
    iconInput.value = 'server';
    colorInput.value = 'default';
    expandedId.value = null;
  }

  if (options?.addProtocol && (supportsRemoteDesktop || options.addProtocol === 'ssh')) {
    addConnection(options.addProtocol);
  }
  void loadAssistantProvider().catch(() => {});
  show.value = true;
};

defineExpose({ open });
</script>

<style scoped>
#host-connection-form {
  margin-inline: -4px;
  padding: 2px 4px;
  grid-template-columns: minmax(0, 1fr);
}
.connections {
  border-top: 1px solid hsl(var(--border));
  padding-block-start: 1rem;
}
.disclosure {
  justify-self: start;
  margin-inline-start: -0.5rem;
  max-width: 100%;
  min-width: 0;
  gap: 0.375rem;
  color: hsl(var(--muted-foreground));
}
.disclosure[aria-expanded='true'],
.disclosure:hover {
  color: hsl(var(--foreground));
}
.disclosure[aria-expanded='true'] > svg,
.connection-heading[aria-expanded='true'] > svg:last-child {
  transform: rotate(90deg);
}
.connection-heading {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: start;
  gap: 0.75rem;
  padding: 0.375rem 0.5rem;
  width: 100%;
  min-width: 0;
  height: auto;
  min-height: 2.5rem;
  font-size: 0.875rem;
  line-height: 1.25rem;
  text-align: start;
  border-radius: 0.375rem;
}
.connection-heading:hover {
  background: var(--list-hover-bg);
}
.connection-entry[data-expanded] .connection-heading > svg:first-child {
  color: hsl(var(--primary));
}
.account-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 6rem;
  gap: 0.75rem;
}
.conn-body :deep(.ui-field[role='combobox']),
#host-environment {
  text-align: start;
}
.conn-body :deep(.login-tabs > [role='tab']) {
  flex: 1 1 auto;
  padding-inline: 0.5rem;
}
.conn-body :deep(.grid > *) {
  min-width: 0;
}
@media (prefers-reduced-motion: no-preference) {
  .disclosure > svg,
  .connection-heading > svg:last-child {
    transition: transform var(--motion-fast) var(--motion-ease-out);
  }
}
@media (max-width: 420px) {
  .account-row {
    grid-template-columns: minmax(0, 1fr) 5rem;
  }
  .conn-body :deep(.login-tabs > [role='tab']) {
    font-size: 0.8125rem;
  }
}
</style>
