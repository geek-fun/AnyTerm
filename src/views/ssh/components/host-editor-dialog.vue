<template>
  <Dialog :open="show" @update:open="setOpen">
    <DialogContent
      class="host-editor-dialog flex max-h-[calc(100dvh-1.5rem)] flex-col gap-3 overflow-hidden p-4 sm:max-w-2xl sm:p-6"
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
        class="grid min-h-0 flex-1 gap-4 overflow-y-auto pe-1"
        @keydown.enter="onFormEnter"
      >
        <!-- Machine identity entered once -->
        <section class="editor-machine grid gap-3">
          <div class="grid gap-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
            <div class="grid gap-1.5">
              <Label for="conn-name">{{ $t('ssh.name') }}</Label>
              <Input
                id="conn-name"
                v-model="draft.name"
                :disabled="busy"
                :aria-invalid="fieldErrors.name ? 'true' : undefined"
                required
              />
            </div>
            <div class="grid gap-1.5">
              <Label for="host-address">{{ $t('home.defaultAddress') }}</Label>
              <Input
                id="host-address"
                v-model="draft.address"
                :disabled="busy"
                :aria-invalid="fieldErrors.address ? 'true' : undefined"
                spellcheck="false"
                placeholder="ws-03.example"
              />
            </div>
          </div>

          <div class="grid gap-3 sm:grid-cols-[minmax(0,12rem)_minmax(0,1fr)] sm:items-end">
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
            <div class="flex flex-wrap items-center justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                size="sm"
                :aria-expanded="showOrg"
                @click="showOrg = !showOrg"
              >
                <Folder :size="14" aria-hidden="true" />
                {{ $t('hostLibrary.organization') }}
              </Button>
              <DesktopCertificates v-if="!touchTerminal" />
            </div>
          </div>

          <div v-if="showOrg" class="rounded-md border border-border bg-surface p-3">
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

        <!-- Undo bar for draft removals before save -->
        <div
          v-if="lastRemoved"
          class="flex items-center justify-between gap-2 rounded-md border border-border bg-surface px-3 py-2 text-xs"
          role="status"
        >
          <span>{{ $t('home.undoRemove', { name: connectionTitle(lastRemoved.conn) }) }}</span>
          <Button type="button" size="sm" variant="outline" @click="undoRemove">
            {{ $t('home.undo') }}
          </Button>
        </div>

        <!-- Additive protocol sections: SSH · Terminal, RDP · Remote desktop, VNC · Screen sharing -->
        <section class="grid gap-3" :aria-label="$t('home.connections')">
          <div
            v-for="section in protocolSections"
            :key="section.protocol"
            class="protocol-section rounded-md border border-border bg-card"
            :data-protocol="section.protocol"
          >
            <header class="protocol-header flex items-center justify-between gap-2 px-3 py-2">
              <div class="flex min-w-0 items-center gap-2">
                <component
                  :is="section.icon"
                  :size="15"
                  class="shrink-0 text-muted-foreground"
                  aria-hidden="true"
                />
                <span class="text-sm font-medium">{{ $t(section.titleKey) }}</span>
                <Badge v-if="connectionsFor(section.protocol).length" variant="secondary">
                  {{ connectionsFor(section.protocol).length }}
                </Badge>
                <Badge
                  v-if="section.protocol !== 'ssh' && !accountStatus?.ultimate"
                  variant="outline"
                  class="text-[11px]"
                >
                  Ultimate
                </Badge>
              </div>
              <Button
                :id="`add-conn-${section.protocol}`"
                type="button"
                size="sm"
                variant="outline"
                :disabled="busy"
                @click="addConnection(section.protocol)"
              >
                <Plus :size="14" aria-hidden="true" />
                {{
                  $t(
                    connectionsFor(section.protocol).length && section.protocol === 'ssh'
                      ? 'home.addAnotherAccount'
                      : section.addKey,
                  )
                }}
              </Button>
            </header>

            <div
              v-if="
                section.protocol !== 'ssh' &&
                !accountStatus?.ultimate &&
                connectionsFor(section.protocol).length
              "
              class="flex flex-wrap items-center justify-between gap-2 border-t border-border bg-surface px-3 py-1.5 text-xs text-muted-foreground"
            >
              <span>{{ $t('desktop.ultimate') }}</span>
              <Button
                type="button"
                size="sm"
                variant="link"
                class="h-auto p-0 text-xs"
                @click="openAccount"
              >
                {{ $t('account.open') }}
              </Button>
            </div>

            <div
              v-if="connectionsFor(section.protocol).length"
              class="divide-y divide-border border-t border-border"
            >
              <div
                v-for="conn in connectionsFor(section.protocol)"
                :key="conn.id"
                class="conn-item"
                :data-conn-id="conn.id"
                :data-expanded="expandedId === conn.id || undefined"
              >
                <div
                  class="conn-summary flex flex-wrap items-center justify-between gap-2 px-3 py-1.5"
                >
                  <button
                    type="button"
                    class="ui-pressable flex min-w-0 flex-1 items-center gap-2 rounded px-1 py-0.5 text-start"
                    :aria-expanded="expandedId === conn.id"
                    @click="toggleExpand(conn.id)"
                  >
                    <ChevronDown
                      v-if="expandedId === conn.id"
                      :size="14"
                      class="shrink-0 text-muted-foreground"
                      aria-hidden="true"
                    />
                    <ChevronRight
                      v-else
                      :size="14"
                      class="shrink-0 text-muted-foreground"
                      aria-hidden="true"
                    />
                    <div class="min-w-0 flex-1">
                      <div class="flex flex-wrap items-center gap-1.5">
                        <strong class="truncate text-sm font-medium">{{
                          connectionTitle(conn)
                        }}</strong>
                        <span class="font-mono text-xs text-muted-foreground">
                          {{ effectiveDestination(conn) }}
                        </span>
                        <Badge v-if="conn.repairIssue" variant="destructive" class="text-[11px]">
                          {{ $t('home.needsRepair') }}
                        </Badge>
                        <Badge
                          v-else-if="connectionErrors[conn.id]"
                          variant="destructive"
                          class="text-[11px]"
                        >
                          {{ connectionErrors[conn.id] }}
                        </Badge>
                      </div>
                      <p class="truncate text-xs text-muted-foreground">
                        {{ routeLabel(conn) }} · {{ credentialLabel(conn) }}
                      </p>
                    </div>
                  </button>
                  <div class="flex shrink-0 items-center gap-1">
                    <Button
                      v-if="conn.protocol === 'ssh'"
                      type="button"
                      size="sm"
                      variant="ghost"
                      :disabled="busy || !!conn.repairIssue || isUnsupportedMobileAuth(conn)"
                      :pending="testingConnId === conn.id"
                      :pending-label="$t('home.testing')"
                      @click="testSshConn(conn)"
                    >
                      {{ $t('ssh.test') }}
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="ghost"
                      :disabled="busy"
                      @click="toggleExpand(conn.id)"
                    >
                      {{ $t(expandedId === conn.id ? 'vault.finish' : 'common.edit') }}
                    </Button>
                    <Button
                      type="button"
                      size="icon-sm"
                      variant="ghost"
                      class="text-destructive-text"
                      :aria-label="`${$t('common.remove')} ${connectionTitle(conn)}`"
                      :disabled="busy"
                      @click="removeConnection(conn)"
                    >
                      <Trash2 :size="14" aria-hidden="true" />
                    </Button>
                  </div>
                </div>

                <!-- Expanded connection fields -->
                <div
                  v-if="expandedId === conn.id"
                  class="conn-body grid gap-3 border-t border-border bg-surface/60 px-3 py-3"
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

                  <!-- Common label, host override, port -->
                  <div class="grid gap-3 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_5.5rem]">
                    <div class="grid gap-1">
                      <Label :for="`conn-label-${conn.id}`">{{ $t('home.connectionLabel') }}</Label>
                      <Input
                        :id="`conn-label-${conn.id}`"
                        v-model="conn.label"
                        :disabled="busy"
                        :placeholder="$t('home.connectionLabelPlaceholder')"
                      />
                    </div>
                    <div class="grid gap-1">
                      <Label :for="`conn-override-${conn.id}`">{{ $t('home.hostOverride') }}</Label>
                      <Input
                        :id="`conn-override-${conn.id}`"
                        :model-value="conn.hostOverride ?? ''"
                        :disabled="
                          busy || Boolean(conn.protocol !== 'ssh' && conn.desktopSshConnectionId)
                        "
                        :placeholder="
                          conn.protocol !== 'ssh' && conn.desktopSshConnectionId
                            ? '127.0.0.1'
                            : $t('home.hostOverridePlaceholder', { address: draft.address || '—' })
                        "
                        spellcheck="false"
                        @update:model-value="
                          val => (conn.hostOverride = String(val).trim() || null)
                        "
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
                  <p class="font-mono text-xs text-muted-foreground">
                    {{ $t('home.effectiveDestination', { target: effectiveDestination(conn) }) }}
                  </p>

                  <!-- SSH-specific fields -->
                  <template v-if="conn.protocol === 'ssh'">
                    <div class="grid gap-3 sm:grid-cols-2">
                      <div class="grid gap-1">
                        <Label
                          :for="expandedId === conn.id ? 'conn-method' : `conn-method-${conn.id}`"
                          >{{ $t('sshAuth.method') }}</Label
                        >
                        <Select
                          :model-value="conn.authMethod"
                          :disabled="busy"
                          @update:model-value="val => changeSshMethod(conn, val as SshAuthMethod)"
                        >
                          <SelectTrigger
                            :id="expandedId === conn.id ? 'conn-method' : `conn-method-${conn.id}`"
                          >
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
                      <div class="grid gap-1">
                        <Label :for="`conn-user-${conn.id}`">{{ $t('secret.username') }}</Label>
                        <Input
                          :id="`conn-user-${conn.id}`"
                          v-model="conn.username"
                          :disabled="busy"
                          :placeholder="linkedKeychain(conn)?.username || 'ops'"
                          spellcheck="false"
                        />
                      </div>
                    </div>

                    <p
                      v-if="isUnsupportedMobileAuth(conn)"
                      role="alert"
                      class="text-xs text-destructive-text"
                    >
                      {{ $t('sshAuth.desktopOnly') }}
                    </p>

                    <div v-if="!touchTerminal && conn.authMethod === 'keyFile'" class="grid gap-1">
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

                    <div v-if="!touchTerminal && conn.authMethod === 'agent'" class="grid gap-2">
                      <div class="grid gap-1">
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
                      <div v-if="agentKeysByConn[conn.id]?.length" class="grid gap-1">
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
                            <SelectItem value="__auto__">{{ $t('sshAuth.automatic') }}</SelectItem>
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

                    <div
                      v-if="!isUnsupportedMobileAuth(conn) && conn.authMethod !== 'agent'"
                      class="grid gap-1"
                    >
                      <Label
                        :for="expandedId === conn.id ? 'conn-keychain' : `conn-keychain-${conn.id}`"
                      >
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
                          <SelectTrigger
                            :id="
                              expandedId === conn.id ? 'conn-keychain' : `conn-keychain-${conn.id}`
                            "
                            class="min-w-0 flex-1"
                          >
                            <SelectValue :placeholder="$t('home.chooseKeychain')" />
                          </SelectTrigger>
                          <SelectContent>
                            <SelectItem v-if="conn.authMethod !== 'savedKey'" value="__prompt__">
                              {{
                                $t(
                                  conn.authMethod === 'password'
                                    ? 'home.promptAtConnect'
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
                              :id="expandedId === conn.id ? 'host-add-keychain' : undefined"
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

                    <!-- Host key fingerprint visible right on the SSH connection -->
                    <div
                      v-if="isSavedConnection(conn.id)"
                      class="grid gap-1 rounded border border-border bg-card px-2.5 py-2"
                    >
                      <p class="text-xs font-medium">{{ $t('sshRoute.hostKey') }}</p>
                      <p class="break-all font-mono text-xs text-muted-foreground">
                        {{ fingerprintByConn[conn.id] || $t('sshRoute.hostKeyFirstUse') }}
                      </p>
                      <Button
                        v-if="fingerprintByConn[conn.id]"
                        type="button"
                        variant="link"
                        size="sm"
                        class="h-auto justify-self-start p-0 text-xs"
                        @click="unpinTargetConn = conn"
                      >
                        {{ $t('sshRoute.clearKey') }}
                      </Button>
                    </div>

                    <!-- SSH advanced tabs: Route, Connection options, Forwarding, AI -->
                    <Tabs v-model="sshSubTab" class="grid gap-2 pt-1">
                      <TabsList class="w-full">
                        <TabsTrigger value="route">{{ $t('sshRoute.title') }}</TabsTrigger>
                        <TabsTrigger value="advanced">{{ $t('sshRoute.connection') }}</TabsTrigger>
                        <TabsTrigger v-if="isSavedConnection(conn.id)" value="forwarding">
                          {{ $t('forwarding.title') }}
                        </TabsTrigger>
                        <TabsTrigger value="ai">{{ $t('assistant.hostTab') }}</TabsTrigger>
                      </TabsList>

                      <TabsContent value="route" class="grid gap-2">
                        <p
                          v-if="!routeAllowed && (conn.routeHops.length || conn.useSystemProxy)"
                          class="text-xs text-muted-foreground"
                          role="status"
                        >
                          {{ $t('sshRoute.skipped') }}
                        </p>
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
                            class="flex items-center justify-between gap-2 px-2 py-1 text-xs"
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

                      <TabsContent v-if="isSavedConnection(conn.id)" value="forwarding">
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

                  <!-- RDP-specific fields -->
                  <template v-else-if="conn.protocol === 'rdp'">
                    <div class="grid gap-3 sm:grid-cols-2">
                      <div class="grid gap-1">
                        <Label :for="`conn-user-${conn.id}`">{{ $t('desktop.username') }}</Label>
                        <Input
                          :id="`conn-user-${conn.id}`"
                          v-model="conn.username"
                          :disabled="busy"
                          placeholder="designer"
                          spellcheck="false"
                          required
                        />
                      </div>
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
                    </div>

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
                      <div class="grid gap-1">
                        <Label :for="`conn-keychain-${conn.id}`">{{ $t('home.keychain') }}</Label>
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
                              <SelectItem value="__prompt__">{{
                                $t('home.promptAtConnect')
                              }}</SelectItem>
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
                            size="icon-sm"
                            :aria-label="$t('home.addKeychain')"
                            :disabled="busy"
                            @click="requestAddKeychain(conn)"
                          >
                            <Plus :size="15" aria-hidden="true" />
                          </Button>
                        </div>
                      </div>
                    </div>

                    <div class="flex flex-wrap gap-4 pt-1 text-xs">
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
                      <label class="flex items-center gap-1.5">
                        <input
                          v-model="conn.desktopPreferences.viewOnly"
                          type="checkbox"
                          class="ui-field"
                          :disabled="busy"
                        />
                        {{ $t('desktop.viewOnly') }}
                      </label>
                    </div>
                  </template>

                  <!-- VNC-specific fields -->
                  <template v-else>
                    <div class="grid gap-3 sm:grid-cols-2">
                      <div class="grid gap-1">
                        <Label :for="`conn-vnc-sec-${conn.id}`">{{ $t('desktop.security') }}</Label>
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
                            <SelectItem value="classic">Classic VNC</SelectItem>
                            <SelectItem value="rsaEncrypted">RSA-AES · Encrypted</SelectItem>
                            <SelectItem v-if="conn.desktopSshConnectionId" value="rsaLoginOnly">
                              RSA-AES · Sign-in only (SSH)
                            </SelectItem>
                          </SelectContent>
                        </Select>
                      </div>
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
                    </div>

                    <div class="grid gap-3 sm:grid-cols-2">
                      <div v-if="conn.desktopPreferences.rsa !== 'off'" class="grid gap-1">
                        <Label :for="`conn-user-${conn.id}`">{{ $t('secret.username') }}</Label>
                        <Input
                          :id="`conn-user-${conn.id}`"
                          v-model="conn.username"
                          :disabled="busy"
                          spellcheck="false"
                        />
                      </div>
                      <div class="grid gap-1">
                        <Label :for="`conn-keychain-${conn.id}`">{{ $t('home.keychain') }}</Label>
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
                              <SelectItem value="__prompt__">{{
                                $t('home.promptAtConnect')
                              }}</SelectItem>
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
                            size="icon-sm"
                            :aria-label="$t('home.addKeychain')"
                            :disabled="busy"
                            @click="requestAddKeychain(conn)"
                          >
                            <Plus :size="15" aria-hidden="true" />
                          </Button>
                        </div>
                      </div>
                    </div>

                    <label class="flex items-center gap-1.5 text-xs">
                      <input
                        v-model="conn.desktopPreferences.viewOnly"
                        type="checkbox"
                        class="ui-field"
                        :disabled="busy"
                      />
                      {{ $t('desktop.viewOnly') }}
                    </label>
                  </template>
                </div>
              </div>
            </div>
          </div>
        </section>

        <!-- Test result or save / dependency errors -->
        <p v-if="testStatus" class="text-xs text-[hsl(var(--status-success))]" role="status">
          {{ testStatus }}
        </p>
        <div
          v-if="saveError"
          class="rounded-md border border-[hsl(var(--destructive-text)/0.4)] bg-surface px-3 py-2 text-xs text-destructive-text"
          role="alert"
        >
          {{ saveError }}
        </div>
      </div>

      <DialogFooter
        class="flex shrink-0 flex-wrap items-center justify-end gap-2 border-t border-border pt-3"
      >
        <span v-if="saving" class="sr-only" role="status">{{ $t('common.saving') }}</span>
        <Button
          id="host-editor-cancel"
          type="button"
          variant="outline"
          :disabled="saving"
          @click="setOpen(false)"
        >
          {{ $t('dialogOps.cancel') }}
        </Button>
        <Button
          id="host-editor-save"
          type="button"
          :disabled="busy || hasUnsupportedMobileAuth"
          :pending="saving"
          :pending-label="$t('common.saving')"
          @click="save"
        >
          {{ $t('common.save') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>

  <DestructiveConfirmDialog
    :open="Boolean(unpinTargetConn)"
    :title="$t('sshRoute.clearKey')"
    :message="
      unpinTargetConn
        ? $t('sshRoute.clearKeyMessage', {
            host: effectiveDestination(unpinTargetConn),
          })
        : ''
    "
    :detail="unpinTargetConn ? (fingerprintByConn[unpinTargetConn.id] ?? undefined) : undefined"
    :confirm-label="$t('sshRoute.clearKey')"
    @cancel="unpinTargetConn = null"
    @confirm="confirmUnpinHostKey"
  />
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core';
import {
  ArrowDown,
  ArrowUp,
  ChevronDown,
  ChevronRight,
  Folder,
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
import { useRouter } from 'vue-router';
import { accountStatus } from '@/common/account';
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
import { touchTerminal } from '@/composables/usePlatform';
import {
  SecretType,
  sshAuthMethods,
  useConnectionStore,
  useSecretStore,
  type SshAuthMethod,
} from '@/store';
import DesktopCertificates from './desktop/certificates.vue';
import ForwardingDialog from './forwarding-dialog.vue';
import HostOrganization from './host-organization.vue';

const emit = defineEmits<{
  'add-keychain': [type: SecretType];
  'close-auto-focus': [event: Event];
  saved: [host: HostRecord];
}>();

const { t } = useI18n();
const router = useRouter();
const connectionStore = useConnectionStore();
const secretStore = useSecretStore();

const desktopResolutions = ['1280x720', '1600x900', '1920x1080', '2560x1440'];
const protocolSections = computed(() => {
  const base: {
    protocol: ConnectionProtocol;
    titleKey: string;
    addKey: string;
    icon: typeof Terminal;
  }[] = [{ protocol: 'ssh', titleKey: 'home.sshRowTitle', addKey: 'home.addSsh', icon: Terminal }];
  if (!touchTerminal) {
    base.push(
      { protocol: 'rdp', titleKey: 'home.rdpRowTitle', addKey: 'home.addRdp', icon: Monitor },
      {
        protocol: 'vnc',
        titleKey: 'home.vncRowTitle',
        addKey: 'home.addVnc',
        icon: MonitorSmartphone,
      },
    );
  }
  return base;
});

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
const sshSubTab = ref('route');
const showOrg = ref(false);
const groupInput = ref('');
const tagsInput = ref('');
const iconInput = ref('');
const colorInput = ref('');
const saving = ref(false);
const testingConnId = ref<string | null>(null);
const testStatus = ref('');
const saveError = ref('');
const fieldErrors = reactive<{ name?: string; address?: string }>({});
const connectionErrors = reactive<Record<string, string>>({});
const jumpSelection = reactive<Record<string, string>>({});
const fingerprintByConn = reactive<Record<string, string | null>>({});
const unpinTargetConn = ref<ConnectionRecord | null>(null);
const lastRemoved = ref<{ conn: ConnectionRecord; index: number } | null>(null);
const pendingKeychainConnId = ref<string | null>(null);
const agentKeysByConn = reactive<Record<string, AgentIdentity[]>>({});
const loadingAgentKeys = ref<string | null>(null);
const routeAllowed = ref(true);

const isUnsupportedMobileAuth = (conn: ConnectionRecord) =>
  touchTerminal &&
  conn.protocol === 'ssh' &&
  (conn.authMethod === 'agent' || conn.authMethod === 'keyFile');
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
const onFormEnter = (event: KeyboardEvent) => {
  const target = event.target as HTMLElement | null;
  if (target instanceof HTMLInputElement && !target.closest('form')) {
    event.preventDefault();
    void save();
  }
};

const busy = computed(() => saving.value || Boolean(testingConnId.value));
const availableSshMethods = computed(() =>
  touchTerminal
    ? sshAuthMethods.filter(m => m !== 'agent' && m !== 'keyFile')
    : [...sshAuthMethods],
);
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

const connectionsFor = (protocol: ConnectionProtocol) =>
  draft.value.connections.filter(c => c.protocol === protocol);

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
    const base = draft.value.name || 'This host';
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
  const host =
    conn.protocol !== 'ssh' && conn.desktopSshConnectionId
      ? '127.0.0.1'
      : effectiveHostAddress(draft.value.address, conn);
  return formatEndpoint(host || '—', conn.port || defaultPortForProtocol(conn.protocol));
};

const connectionTitle = (conn: ConnectionRecord) => {
  const label = conn.label.trim();
  const account = connectionAccount(conn, secretStore.secrets);
  if (label && account) return `${label} (${account})`;
  if (label) return label;
  if (account) return account;
  return conn.protocol.toUpperCase();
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
      s => s.type === SecretType.PASSWORD || s.type === SecretType.OTP_SEED,
    );
  return [];
};

const credentialLabel = (conn: ConnectionRecord) => {
  const linked = linkedKeychain(conn);
  if (linked) return `${t('home.configured')}: ${linked.name}`;
  if (conn.protocol === 'ssh' && conn.authMethod === 'agent') return t('sshAuth.agent');
  if (conn.protocol === 'ssh' && conn.authMethod === 'keyFile')
    return conn.identityFile || t('sshAuth.keyFile');
  return t('home.promptAtConnect');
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
  if (next === 'agent') conn.secretId = null;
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
    authMethod: protocol === 'ssh' && !touchTerminal ? 'password' : 'password',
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
  draft.value.connections.push(conn);
  expandedId.value = id;
  saveError.value = '';
};

const removeConnection = (conn: ConnectionRecord) => {
  const index = draft.value.connections.findIndex(c => c.id === conn.id);
  if (index < 0) return;
  draft.value.connections.splice(index, 1);
  lastRemoved.value = { conn: structuredClone(toRaw(conn)), index };
  if (expandedId.value === conn.id) expandedId.value = null;
  delete connectionErrors[conn.id];
};

const undoRemove = () => {
  if (!lastRemoved.value) return;
  const { conn, index } = lastRemoved.value;
  draft.value.connections.splice(Math.min(index, draft.value.connections.length), 0, conn);
  expandedId.value = conn.id;
  lastRemoved.value = null;
};

const toggleExpand = (connId: string) => {
  expandedId.value = expandedId.value === connId ? null : connId;
  const conn = draft.value.connections.find(c => c.id === connId);
  if (conn?.protocol === 'ssh' && expandedId.value === connId) {
    loadHostFingerprint(conn);
  }
};

const loadHostFingerprint = async (conn: ConnectionRecord) => {
  const host = effectiveHostAddress(draft.value.address, conn);
  if (!host || !conn.port) return;
  try {
    fingerprintByConn[conn.id] = await invoke<string | null>('ssh_host_fingerprint', {
      host,
      port: conn.port,
    });
  } catch {
    fingerprintByConn[conn.id] = null;
  }
};

const confirmUnpinHostKey = async () => {
  const conn = unpinTargetConn.value;
  if (!conn) return;
  const host = effectiveHostAddress(draft.value.address, conn);
  await invoke('unpin_ssh_host', { host, port: conn.port }).catch(() => {});
  fingerprintByConn[conn.id] = null;
  unpinTargetConn.value = null;
};

const addJumpHop = (conn: ConnectionRecord) => {
  const hop = jumpSelection[conn.id];
  if (!hop || conn.routeHops.includes(hop)) return;
  conn.routeHops.push(hop);
  jumpSelection[conn.id] = '';
};

const moveJumpHop = (conn: ConnectionRecord, from: number, to: number) => {
  if (to < 0 || to >= conn.routeHops.length) return;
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
  emit('add-keychain', kind);
};

watch(
  () => secretStore.secrets.length,
  (next, prev) => {
    if (next > prev && pendingKeychainConnId.value) {
      const conn = draft.value.connections.find(c => c.id === pendingKeychainConnId.value);
      const newest = secretStore.secrets[secretStore.secrets.length - 1];
      if (conn && newest) conn.secretId = newest.id;
      pendingKeychainConnId.value = null;
    }
  },
);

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

const testSshConn = async (conn: ConnectionRecord) => {
  testStatus.value = '';
  saveError.value = '';
  testingConnId.value = conn.id;
  const auth = createSshAuthentication();
  try {
    await testSshConnection(asLegacySshConnection(conn), auth.onAuth);
    testStatus.value = t('ssh.testSuccess');
  } catch (error) {
    saveError.value = sshErrorText(error, t);
  } finally {
    auth.finish();
    testingConnId.value = null;
    await nextTick();
    if (!document.activeElement || document.activeElement === document.body) {
      document.getElementById('host-editor-cancel')?.focus();
    }
  }
};

const validateDraft = (): boolean => {
  fieldErrors.name = undefined;
  fieldErrors.address = undefined;
  for (const key of Object.keys(connectionErrors)) delete connectionErrors[key];

  if (!draft.value.name.trim()) {
    fieldErrors.name = t('ssh.name');
    document.getElementById('conn-name')?.focus();
    return false;
  }
  const hasAddress = Boolean(draft.value.address.trim());
  if (
    !hasAddress &&
    (!draft.value.connections.length || draft.value.connections.some(c => !c.hostOverride?.trim()))
  ) {
    fieldErrors.address = t('home.defaultAddress');
    document.getElementById('host-address')?.focus();
    return false;
  }

  for (const conn of draft.value.connections) {
    const eff =
      conn.protocol !== 'ssh' && conn.desktopSshConnectionId
        ? '127.0.0.1'
        : effectiveHostAddress(draft.value.address, conn);
    if (!eff || !conn.port || conn.port < 1 || conn.port > 65535) {
      connectionErrors[conn.id] = t('desktop.errors.DESKTOP_INVALID');
      expandedId.value = conn.id;
      return false;
    }
    if (conn.protocol === 'rdp' && !conn.username.trim()) {
      connectionErrors[conn.id] = t('desktop.username');
      expandedId.value = conn.id;
      return false;
    }
    if (conn.protocol === 'ssh') {
      const account = connectionAccount(conn, secretStore.secrets);
      if (!account && conn.authMethod !== 'password') {
        connectionErrors[conn.id] = t('secret.username');
        expandedId.value = conn.id;
        return false;
      }
      if (conn.authMethod === 'savedKey' && !conn.secretId) {
        connectionErrors[conn.id] = t('sessions.credentialMissing');
        expandedId.value = conn.id;
        return false;
      }
      if (
        conn.keepaliveSeconds !== null &&
        conn.keepaliveSeconds !== undefined &&
        conn.keepaliveSeconds < 5
      ) {
        connectionErrors[conn.id] = t('hostLibrary.keepaliveHelp');
        expandedId.value = conn.id;
        return false;
      }
    }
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
      group: groupInput.value.trim() || null,
      tags,
      icon: iconInput.value || null,
      color: colorInput.value || null,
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
  if (saving.value) return;
  saveError.value = '';
  testStatus.value = '';
  if (!validateDraft()) return;
  saving.value = true;
  try {
    const payload = buildPayload();
    const saved = await connectionStore.saveHostRecord(payload, confirmedRepairs.value);
    emit('saved', saved);
    show.value = false;
  } catch {
    saveError.value = t('home.saveFailed');
  } finally {
    saving.value = false;
  }
};

const openAccount = () => {
  show.value = false;
  router.push({ name: 'Settings', query: { section: 'account' } });
};

const focusName = (event: Event) => {
  event.preventDefault();
  nextTick(() => document.getElementById('conn-name')?.focus());
};

const setOpen = (next: boolean) => {
  if (!next && saving.value) return;
  show.value = next;
  if (!next) {
    lastRemoved.value = null;
    saveError.value = '';
    testStatus.value = '';
  }
};

const open = (
  host?: HostRecord,
  options?: {
    expandConnectionId?: string;
    addProtocol?: ConnectionProtocol;
    prefillAddress?: string;
  },
) => {
  saveError.value = '';
  testStatus.value = '';
  confirmedRepairs.value = [];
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
    iconInput.value = host.icon ?? '';
    colorInput.value = host.color ?? '';
    showOrg.value = Boolean(host.group || host.tags?.length || host.icon || host.color);
    expandedId.value =
      options?.expandConnectionId ??
      (host.connections.length === 1 ? host.connections[0].id : null);
    if (expandedId.value) {
      const expandedConn = draft.value.connections.find(c => c.id === expandedId.value);
      if (expandedConn?.protocol === 'ssh') void loadHostFingerprint(expandedConn);
    }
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
    iconInput.value = '';
    colorInput.value = '';
    showOrg.value = false;
    expandedId.value = null;
  }

  if (options?.addProtocol) {
    addConnection(options.addProtocol);
  }
  void loadAssistantProvider().catch(() => {});
  void invoke<boolean>('ssh_route_allowed')
    .then(allowed => (routeAllowed.value = allowed))
    .catch(() => (routeAllowed.value = true));
  show.value = true;
};

defineExpose({ open });
</script>

<style scoped>
.protocol-section {
  overflow: hidden;
}

.protocol-header {
  background: hsl(var(--surface));
}
</style>
