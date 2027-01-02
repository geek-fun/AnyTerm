<template>
  <div class="assistant-settings">
    <div v-if="legacyCleanupPending" class="cleanup-notice">
      <p role="status">{{ $t('assistant.legacyKeychainCleanup') }}</p>
      <Button
        type="button"
        variant="outline"
        size="sm"
        :disabled="busyCleanup"
        :pending="busyCleanup"
        :pending-label="$t('vault.working')"
        @click="retryCleanup"
      >
        {{ $t('common.retry') }}
      </Button>
    </div>

    <p v-if="globalError" class="page-notice provider-notice" role="alert">
      <span>{{ $t(globalError) }}</span>
      <RouterLink
        v-if="globalError === 'vault.lockedHelp'"
        :to="{ name: 'Settings', query: { section: 'vault' } }"
      >
        {{ $t('vault.unlock') }}
      </RouterLink>
    </p>

    <p v-if="loadingSettings" role="status">{{ $t('common.loading') }}</p>
    <Button v-else-if="settingsUnavailable" variant="outline" @click="loadSettings">{{
      $t('common.retry')
    }}</Button>
    <template v-else>
      <div class="grid min-w-0 gap-5">
        <section class="grid gap-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <h3 class="text-sm font-semibold">{{ $t('assistant.modelProviders') }}</h3>
            <Button
              v-if="assistantProviders.length"
              type="button"
              size="sm"
              @click="providerDialog?.openCreate()"
            >
              <Plus :size="14" aria-hidden="true" />
              {{ $t('assistant.addProvider') }}
            </Button>
          </div>

          <div
            v-if="!assistantProviders.length"
            class="grid justify-items-start gap-2 rounded-lg border border-dashed border-border bg-surface/50 p-5"
          >
            <p class="text-sm font-medium">{{ $t('assistant.noProvidersTitle') }}</p>
            <p class="text-xs text-muted-foreground">{{ $t('assistant.noProvidersHelp') }}</p>
            <Button type="button" size="sm" class="mt-1" @click="providerDialog?.openCreate()">
              <Plus :size="14" aria-hidden="true" />
              {{ $t('assistant.addProvider') }}
            </Button>
          </div>

          <div v-else class="overflow-hidden rounded-lg border border-border bg-card">
            <div
              v-for="provider in assistantProviders"
              :key="provider.id"
              class="provider-card"
              :class="{ 'provider-card--selected': selectedProviderId === provider.id }"
            >
              <button
                type="button"
                class="ui-pressable grid min-w-0 flex-1 gap-1 text-start"
                :aria-pressed="selectedProviderId === provider.id"
                :aria-label="$t('assistant.modelsFor', { name: provider.name })"
                :disabled="
                  addingModelPending || probingAll || probingModels.size > 0 || syncingModels
                "
                @click="selectedProviderId = provider.id"
              >
                <span class="flex flex-wrap items-center gap-2">
                  <span
                    class="h-2 w-2 shrink-0 rounded-full"
                    :class="
                      provider.isDefault && provider.enabled
                        ? 'bg-[hsl(var(--status-success))]'
                        : 'bg-border'
                    "
                    aria-hidden="true"
                  />
                  <span class="truncate text-sm font-semibold">{{ provider.name }}</span>
                  <Badge v-if="provider.isDefault && provider.enabled" variant="accent">
                    {{ $t('assistant.active') }}
                  </Badge>
                  <Badge v-else-if="!provider.enabled" variant="outline">
                    {{ $t('assistant.disabled') }}
                  </Badge>
                  <span class="text-xs text-muted-foreground">
                    {{ protocolLabel(provider.apiStyle) }} ·
                    {{ $t('assistant.modelCount', { count: provider.models.length }) }}
                    <template v-if="provider.hasKey"> · {{ $t('assistant.vaultSaved') }}</template>
                  </span>
                </span>
                <span class="truncate font-mono text-xs text-muted-foreground">
                  {{ provider.baseUrl }}
                </span>
                <span
                  v-if="providerTestResults[provider.id]"
                  role="status"
                  class="text-xs"
                  :class="
                    providerTestResults[provider.id].valid
                      ? 'text-[hsl(var(--status-success))]'
                      : 'text-destructive-text'
                  "
                >
                  <template v-if="providerTestResults[provider.id].valid">
                    ✓
                    {{
                      $t('assistant.testSuccess', {
                        ms: providerTestResults[provider.id].latencyMs,
                      })
                    }}
                  </template>
                  <template v-else>
                    ✗ {{ $t(errorCategoryKey(providerTestResults[provider.id].errorCategory)) }}
                  </template>
                </span>
              </button>

              <div class="provider-actions flex flex-wrap items-center gap-1.5">
                <Button
                  v-if="!provider.isDefault && provider.enabled"
                  type="button"
                  size="sm"
                  variant="outline"
                  class="h-7 px-2.5 text-xs"
                  @click="activateProvider(provider)"
                >
                  {{ $t('assistant.use') }}
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  class="h-7 px-2 text-xs"
                  :disabled="!!testingProviderId"
                  :pending="testingProviderId === provider.id"
                  :pending-label="$t('assistant.testing')"
                  @click="testSavedProvider(provider)"
                >
                  {{ $t('assistant.test') }}
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  class="h-7 px-2 text-xs"
                  @click="providerDialog?.openEdit(provider)"
                >
                  {{ $t('common.edit') }}
                </Button>
                <Switch
                  :checked="provider.enabled"
                  :aria-label="$t('assistant.toggleProvider', { name: provider.name })"
                  @update:checked="val => toggleProvider(provider, val)"
                />
                <Button
                  type="button"
                  size="icon-sm"
                  variant="ghost"
                  :aria-label="$t('assistant.deleteProviderAria', { name: provider.name })"
                  @click="pendingDeleteProvider = provider"
                >
                  <Trash2 :size="14" aria-hidden="true" />
                </Button>
              </div>
            </div>
          </div>
        </section>

        <section v-if="selectedProvider" class="grid gap-3">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex flex-wrap items-baseline gap-2">
              <h3 class="text-sm font-semibold">
                {{ $t('assistant.modelsFor', { name: selectedProvider.name }) }}
              </h3>
              <span v-if="selectedProvider.modelsRefreshedAt" class="text-xs text-muted-foreground">
                {{ formatSyncedAt(selectedProvider.modelsRefreshedAt) }}
              </span>
            </div>

            <div class="flex flex-wrap items-center gap-1.5">
              <Button
                v-if="probingAll"
                type="button"
                size="sm"
                variant="outline"
                class="h-7 px-2.5 text-xs"
                @click="cancelProbeAll"
              >
                {{ $t('assistant.stop') }}
              </Button>
              <Button
                v-else-if="filteredModels.filter(model => model.enabled).length > 1"
                type="button"
                size="sm"
                variant="outline"
                class="h-7 px-2.5 text-xs"
                :disabled="!selectedProvider.enabled || syncingModels || probingModels.size > 0"
                @click="probeAllModels"
              >
                {{ $t('assistant.testAll') }}
              </Button>
              <Button
                type="button"
                size="sm"
                variant="outline"
                class="h-7 px-2.5 text-xs"
                :disabled="syncingModels || probingModels.size > 0 || probingAll"
                :pending="syncingModels"
                :pending-label="$t('assistant.syncing')"
                @click="syncModels"
              >
                <RefreshCw :size="13" aria-hidden="true" />
                {{ $t('assistant.syncModels') }}
              </Button>
              <Button
                v-if="!addingModel"
                id="assistant-add-model"
                type="button"
                size="sm"
                variant="ghost"
                class="h-7 px-2 text-xs"
                @click="beginAddModel"
              >
                <Plus :size="13" aria-hidden="true" />
                {{ $t('assistant.addModel') }}
              </Button>
            </div>
          </div>

          <form
            v-if="addingModel"
            class="flex flex-wrap items-center gap-2 rounded-md border border-border bg-surface p-2.5"
            @submit.prevent="submitManualModel"
          >
            <Input
              id="assistant-new-model"
              v-model="manualModelName"
              :disabled="addingModelPending"
              class="min-w-44 flex-1"
              maxlength="200"
              required
              :placeholder="$t('assistant.manualModelPlaceholder')"
              :aria-label="$t('assistant.model')"
              spellcheck="false"
            />
            <Button
              type="submit"
              size="sm"
              :pending="addingModelPending"
              :disabled="addingModelPending || !manualModelName.trim()"
            >
              {{ $t('assistant.addModel') }}
            </Button>
            <Button
              type="button"
              size="sm"
              variant="ghost"
              :disabled="addingModelPending"
              @click="endAddModel"
            >
              {{ $t('dialogOps.cancel') }}
            </Button>
          </form>

          <div
            v-if="
              selectedProvider.models.length > modelPreviewLimit ||
              modelSearch ||
              modelFilter !== 'all'
            "
            class="flex flex-wrap items-center justify-between gap-2"
          >
            <Input
              v-model="modelSearch"
              type="search"
              class="min-w-44 max-w-xs flex-1"
              :placeholder="$t('assistant.searchModels')"
              :aria-label="$t('assistant.searchModels')"
            />
            <div class="flex flex-wrap items-center gap-2">
              <SegmentedControl
                v-model="modelFilter"
                :options="modelFilterOptions"
                :aria-label="$t('assistant.filterModels')"
              />
              <Button
                v-if="filteredModels.length > modelPreviewLimit"
                aria-controls="assistant-model-list"
                type="button"
                size="sm"
                variant="ghost"
                class="h-7 min-w-28 text-xs"
                :aria-expanded="showAllModels"
                @click="showAllModels = !showAllModels"
              >
                {{
                  showAllModels
                    ? $t('assistant.showFewerModels')
                    : $t('assistant.showAllModels', { count: filteredModels.length })
                }}
              </Button>
            </div>
          </div>

          <div
            v-if="!filteredModels.length"
            class="rounded-lg border border-border bg-surface/50 px-4 py-5 text-center text-xs text-muted-foreground"
          >
            {{
              selectedProvider.models.length
                ? $t('assistant.noMatchingModels')
                : $t('assistant.noModelsYet')
            }}
          </div>

          <div
            v-else
            id="assistant-model-list"
            class="overflow-hidden rounded-lg border border-border bg-card"
          >
            <div v-for="model in visibleModels" :key="model.name" class="model-row">
              <div class="flex min-w-0 items-center gap-2">
                <button
                  type="button"
                  class="ui-pressable inline-flex h-6 w-6 shrink-0 items-center justify-center rounded text-muted-foreground hover:bg-accent"
                  :class="{ 'text-primary-text': isDefaultModel(selectedProvider, model.name) }"
                  :aria-label="$t('assistant.setActiveModel', { name: model.name })"
                  :disabled="
                    !model.enabled ||
                    !selectedProvider.enabled ||
                    isDefaultModel(selectedProvider, model.name)
                  "
                  @click="selectDefaultModel(selectedProvider, model.name)"
                >
                  <Star
                    :size="14"
                    :fill="isDefaultModel(selectedProvider, model.name) ? 'currentColor' : 'none'"
                    aria-hidden="true"
                  />
                </button>
                <div class="min-w-0">
                  <div class="flex flex-wrap items-center gap-1.5">
                    <span class="truncate font-mono text-xs font-medium">
                      {{ model.displayName || model.name }}
                    </span>
                    <Badge v-if="isDefaultModel(selectedProvider, model.name)" variant="accent">
                      {{ $t('assistant.active') }}
                    </Badge>
                    <Badge v-if="model.manual" variant="outline">
                      {{ $t('assistant.manual') }}
                    </Badge>
                  </div>
                </div>
              </div>

              <div class="flex max-w-full min-w-0 flex-wrap items-center gap-1.5">
                <Popover v-if="model.reasoningStops.length">
                  <PopoverTrigger as-child>
                    <button
                      type="button"
                      class="reasoning-trigger ui-pressable"
                      :aria-label="$t('assistant.configureReasoning', { name: model.name })"
                    >
                      <span
                        :class="
                          model.reasoningEffort === 'auto'
                            ? 'text-muted-foreground'
                            : 'font-medium text-primary-text'
                        "
                      >
                        {{ $t(reasoningEffortLabelKey(model.reasoningEffort)) }}
                      </span>
                      <ChevronDown :size="12" class="opacity-60" aria-hidden="true" />
                    </button>
                  </PopoverTrigger>
                  <PopoverContent align="end" class="w-64 p-3">
                    <div class="grid gap-3">
                      <div class="grid grid-cols-[24px_minmax(0,1fr)_24px] items-start gap-1">
                        <span aria-hidden="true" />
                        <div class="grid justify-items-center gap-0.5 text-center">
                          <span
                            class="text-sm font-semibold"
                            :class="
                              model.reasoningEffort === 'auto'
                                ? 'text-muted-foreground'
                                : 'text-primary-text'
                            "
                          >
                            {{ $t(reasoningEffortLabelKey(model.reasoningEffort)) }}
                          </span>
                          <span
                            class="max-w-full truncate font-mono text-[11px] text-muted-foreground"
                          >
                            {{ model.displayName || model.name }}
                          </span>
                        </div>
                        <button
                          type="button"
                          class="ui-pressable inline-flex h-6 w-6 items-center justify-center rounded text-muted-foreground hover:bg-accent disabled:opacity-35"
                          :disabled="model.reasoningEffort === 'auto'"
                          :aria-label="$t('assistant.resetReasoning')"
                          @click="setModelReasoning(selectedProvider.id, model.name, 'auto')"
                        >
                          <RotateCcw :size="13" aria-hidden="true" />
                        </button>
                      </div>
                      <ReasoningEffortSlider
                        :model-value="model.reasoningEffort"
                        :stops="model.reasoningStops"
                        :aria-label="$t('assistant.configureReasoning', { name: model.name })"
                        @update:model-value="
                          val => setModelReasoning(selectedProvider.id, model.name, val)
                        "
                      />
                    </div>
                  </PopoverContent>
                </Popover>
                <Button
                  v-else
                  type="button"
                  size="sm"
                  variant="ghost"
                  class="h-6 px-2 text-[11px] text-muted-foreground"
                  @click="enableCustomReasoning(selectedProvider.id, model.name)"
                >
                  {{ $t('assistant.enableReasoning') }}
                </Button>

                <Badge
                  v-if="model.lastProbeStatus === 'ok' && model.lastProbeLatencyMs != null"
                  :variant="latencyBadgeVariant(model.lastProbeLatencyMs)"
                >
                  ✓ {{ model.lastProbeLatencyMs }}ms
                </Badge>
                <Badge
                  v-else-if="model.lastProbeStatus === 'timeout'"
                  variant="destructive"
                  :title="model.lastProbeError || undefined"
                >
                  ✗ {{ $t('assistant.probeTimeout') }}
                </Badge>
                <Badge
                  v-else-if="model.lastProbeStatus === 'failed'"
                  variant="destructive"
                  :title="model.lastProbeError || undefined"
                >
                  ✗ {{ $t('assistant.probeFailed') }}
                </Badge>

                <div class="flex items-center gap-1.5">
                  <Button
                    type="button"
                    size="sm"
                    variant="ghost"
                    class="h-7 min-w-11 px-1.5 text-xs"
                    :disabled="
                      !model.enabled ||
                      !selectedProvider.enabled ||
                      probingModels.has(model.name) ||
                      probingAll ||
                      syncingModels
                    "
                    :aria-label="$t('assistant.testModel', { name: model.name })"
                    :pending="probingModels.has(model.name)"
                    @click="probeSingleModel(selectedProvider.id, model.name)"
                  >
                    <Spinner v-if="probingModels.has(model.name)" size="sm" />
                    <span v-else>{{ $t('assistant.test') }}</span>
                  </Button>

                  <Switch
                    :checked="model.enabled"
                    :disabled="probingModels.has(model.name) || probingAll || syncingModels"
                    :aria-label="$t('assistant.toggleModel', { name: model.name })"
                    @update:checked="
                      val => toggleModelEnabled(selectedProvider.id, model.name, val)
                    "
                  />

                  <Button
                    v-if="model.manual"
                    type="button"
                    size="icon-sm"
                    variant="ghost"
                    :disabled="probingModels.has(model.name) || probingAll || syncingModels"
                    :aria-label="$t('assistant.removeModel', { name: model.name })"
                    @click="removeModel(selectedProvider.id, model.name)"
                  >
                    <X :size="13" aria-hidden="true" />
                  </Button>
                </div>
              </div>
            </div>
          </div>
        </section>
      </div>

      <div class="assistant-defaults grid min-w-0 gap-5">
        <section class="grid gap-2.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="grid gap-0.5">
              <h3 class="text-sm font-semibold">{{ $t('assistant.globalSystemPrompt') }}</h3>
              <p class="text-xs text-muted-foreground">
                {{ $t('assistant.globalSystemPromptHelp') }}
              </p>
            </div>
            <div class="flex items-center gap-1.5">
              <Button type="button" size="sm" variant="outline" @click="openPromptEditor">
                {{ $t(configDraft.systemPrompt ? 'common.edit' : 'assistant.addPrompt') }}
              </Button>
              <Button
                v-if="configDraft.systemPrompt"
                type="button"
                size="sm"
                variant="ghost"
                @click="clearGlobalPrompt"
              >
                {{ $t('common.clear') }}
              </Button>
            </div>
          </div>
          <p
            v-if="configDraft.systemPrompt"
            class="line-clamp-3 whitespace-pre-wrap rounded-md border border-border bg-surface px-3 py-2 text-xs text-foreground"
          >
            {{ configDraft.systemPrompt }}
          </p>
        </section>

        <section class="grid gap-3">
          <div class="grid gap-0.5">
            <h3 class="text-sm font-semibold">{{ $t('assistant.defaultPermissions') }}</h3>
            <p class="text-xs text-muted-foreground">
              {{ $t('assistant.defaultPermissionsHelp') }}
            </p>
          </div>
          <AccessLevelPicker
            :model-value="configDraft.permissionDefaults"
            :disabled="savingConfig"
            @update:model-value="updateDefaultPermissions"
          />

          <details class="mt-1 rounded-md border border-border bg-surface/60">
            <summary
              class="ui-pressable flex cursor-pointer items-center justify-between px-3 py-2 text-xs font-medium"
            >
              <span>{{ $t('assistant.customBlockedPatterns') }}</span>
              <ChevronDown :size="14" class="text-muted-foreground" aria-hidden="true" />
            </summary>
            <form class="grid gap-2.5 border-t border-border p-3" @submit.prevent="saveRules">
              <Label for="assistant-command-rules">{{ $t('assistant.blockedPatterns') }}</Label>
              <textarea
                id="assistant-command-rules"
                v-model="blockedPatterns"
                class="ui-field rules-textarea"
                :disabled="savingRules || !rulesLoaded"
                aria-describedby="assistant-rules-help"
                maxlength="6432"
                rows="4"
                spellcheck="false"
              ></textarea>
              <small id="assistant-rules-help" class="text-xs text-muted-foreground">
                {{ $t('assistant.commandRulesHelp') }}
              </small>
              <p v-if="rulesError" class="page-notice text-xs" role="alert">{{ $t(rulesError) }}</p>
              <p
                v-else-if="rulesSaved"
                class="text-xs text-[hsl(var(--status-success))]"
                role="status"
              >
                {{ $t('assistant.commandRulesSaved') }}
              </p>
              <Button
                v-if="!rulesLoaded"
                type="button"
                size="sm"
                class="justify-self-start"
                variant="outline"
                :disabled="savingRules"
                @click="loadRules"
                >{{ $t('common.retry') }}</Button
              >
              <Button
                v-else
                type="submit"
                size="sm"
                variant="outline"
                class="justify-self-start"
                :disabled="savingRules"
                :pending="savingRules && rulesSubmitting"
                :pending-label="$t('assistant.saving')"
              >
                {{ $t('assistant.saveCommandRules') }}
              </Button>
            </form>
          </details>
        </section>

        <section class="grid gap-4">
          <h3 class="text-sm font-semibold">{{ $t('assistant.contextAndPrivacy') }}</h3>

          <div class="flex flex-wrap items-center justify-between gap-3">
            <div class="grid gap-0.5">
              <span class="text-sm font-medium">{{ $t('assistant.terminalOutputContext') }}</span>
              <span class="text-xs text-muted-foreground">
                {{ $t('assistant.terminalOutputContextHelp') }}
              </span>
            </div>
            <SegmentedControl
              :model-value="String(configDraft.contextLines)"
              :options="contextLineOptions"
              :aria-label="$t('assistant.terminalOutputContext')"
              @update:model-value="val => patchConfig({ contextLines: Number(val) })"
            />
          </div>

          <div class="flex items-center justify-between gap-3 border-t border-border pt-3">
            <div class="grid gap-0.5">
              <span class="text-sm font-medium">{{ $t('assistant.redactSecrets') }}</span>
              <span class="text-xs text-muted-foreground">
                {{ $t('assistant.redactSecretsHelp') }}
              </span>
            </div>
            <Switch
              :checked="configDraft.redactSecrets"
              :disabled="savingConfig"
              :aria-label="$t('assistant.redactSecrets')"
              @update:checked="val => patchConfig({ redactSecrets: val })"
            />
          </div>

          <div class="flex items-center justify-between gap-3 border-t border-border pt-3">
            <div class="grid gap-0.5">
              <span class="text-sm font-medium">{{ $t('assistant.autoCompact') }}</span>
              <span class="text-xs text-muted-foreground">
                {{ $t('assistant.autoCompactHelp') }}
              </span>
            </div>
            <Switch
              :checked="configDraft.autoCompact"
              :disabled="savingConfig"
              :aria-label="$t('assistant.autoCompact')"
              @update:checked="val => patchConfig({ autoCompact: val })"
            />
          </div>

          <div
            class="flex flex-wrap items-center justify-between gap-3 border-t border-border pt-3"
          >
            <div class="grid gap-0.5">
              <span class="text-sm font-medium">{{ $t('assistant.conversationHistory') }}</span>
              <span class="text-xs text-muted-foreground">
                {{ $t('assistant.conversationHistoryHelp') }}
              </span>
            </div>
            <div class="flex flex-wrap items-center gap-2">
              <select
                :value="String(configDraft.archiveRetentionDays)"
                class="ui-field retention-select"
                :disabled="savingConfig"
                :aria-label="$t('assistant.retention')"
                @change="
                  patchConfig({
                    archiveRetentionDays: Number(($event.target as HTMLSelectElement).value),
                  })
                "
              >
                <option value="0">{{ $t('assistant.retentionForever') }}</option>
                <option value="7">{{ $t('assistant.retention7d') }}</option>
                <option value="30">{{ $t('assistant.retention30d') }}</option>
                <option value="90">{{ $t('assistant.retention90d') }}</option>
              </select>
              <Button type="button" size="sm" variant="outline" @click="confirmClearHistory = true">
                {{ $t('assistant.clearHistory') }}
              </Button>
            </div>
          </div>

          <details class="rounded-md border border-border bg-surface/60">
            <summary
              class="ui-pressable flex cursor-pointer items-center justify-between px-3 py-2 text-xs font-medium"
            >
              <span>{{ $t('assistant.executionLimits') }}</span>
              <ChevronDown :size="14" class="text-muted-foreground" aria-hidden="true" />
            </summary>
            <div class="grid grid-cols-1 gap-3 border-t border-border p-3 sm:grid-cols-3">
              <div class="grid gap-1.5">
                <Label for="limit-iterations">{{ $t('assistant.maxIterations') }}</Label>
                <Input
                  id="limit-iterations"
                  v-model.number="configDraft.maxIterations"
                  type="number"
                  min="1"
                  max="50"
                  :disabled="savingConfig"
                  @change="saveCurrentConfig"
                />
              </div>
              <div class="grid gap-1.5">
                <Label for="limit-wallclock">{{ $t('assistant.wallClockBudget') }}</Label>
                <Input
                  id="limit-wallclock"
                  v-model.number="configDraft.wallClockBudgetMin"
                  type="number"
                  min="1"
                  max="30"
                  :disabled="savingConfig"
                  @change="saveCurrentConfig"
                />
              </div>
              <div class="grid gap-1.5">
                <Label for="limit-tokens">{{ $t('assistant.tokenBudget') }}</Label>
                <Input
                  id="limit-tokens"
                  v-model.number="configDraft.tokenBudget"
                  type="number"
                  min="10000"
                  max="2000000"
                  step="10000"
                  :disabled="savingConfig"
                  @change="saveCurrentConfig"
                />
              </div>
            </div>
          </details>

          <p v-if="configStatus" role="status" class="text-xs text-[hsl(var(--status-success))]">
            {{ $t(configStatus) }}
          </p>
        </section>
      </div>
    </template>

    <ProviderFormDialog ref="providerDialog" @saved="onProviderSaved" />

    <Dialog :open="promptDialogOpen" @update:open="!savingConfig && (promptDialogOpen = $event)">
      <DialogContent
        mobile="page"
        track-edits
        :show-close="!savingConfig"
        class="sm:max-w-lg"
        :aria-describedby="undefined"
      >
        <DialogHeader>
          <DialogTitle>{{ $t('assistant.globalSystemPrompt') }}</DialogTitle>
        </DialogHeader>
        <div class="grid gap-2">
          <textarea
            v-model="promptDraft"
            :disabled="savingConfig"
            class="ui-field rules-textarea"
            rows="6"
            maxlength="4000"
            :placeholder="$t('assistant.globalSystemPromptPlaceholder')"
          ></textarea>
          <span class="justify-self-end text-xs text-muted-foreground">
            {{ promptDraft.length }} / 4000
          </span>
          <p v-if="globalError" role="alert" class="text-destructive-text">{{ $t(globalError) }}</p>
        </div>
        <DialogFooter>
          <Button
            type="button"
            variant="outline"
            data-page-cancel
            :disabled="savingConfig"
            @click="promptDialogOpen = false"
          >
            {{ $t('dialogOps.cancel') }}
          </Button>
          <DialogPageAction
            ><Button type="button" :disabled="savingConfig" @click="saveGlobalPrompt">
              {{ $t('common.save') }}
            </Button></DialogPageAction
          >
        </DialogFooter>
      </DialogContent>
    </Dialog>

    <DestructiveConfirmDialog
      :open="!!pendingDeleteProvider"
      :title="$t('assistant.deleteProviderTitle')"
      :message="$t('assistant.deleteProviderMessage', { name: pendingDeleteProvider?.name ?? '' })"
      :confirm-label="$t('assistant.clearProvider')"
      :loading="deletingProvider"
      @confirm="confirmDeleteProvider"
      @update:open="if (!$event) pendingDeleteProvider = null;"
    />

    <DestructiveConfirmDialog
      :open="confirmClearHistory"
      :title="$t('assistant.clearHistory')"
      :message="$t('assistant.clearHistoryMessage')"
      :confirm-label="$t('assistant.clearHistory')"
      :loading="clearingHistory"
      @confirm="runClearHistory"
      @update:open="confirmClearHistory = $event"
    />
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core';
import { ChevronDown, Plus, RefreshCw, RotateCcw, Star, Trash2, X } from 'lucide-vue-next';
import { computed, onMounted, reactive, ref, watch } from 'vue';
import { AccessLevelPicker, ReasoningEffortSlider } from '@/components/assistant';
import { Badge } from '@/components/ui/badge';
import { Spinner } from '@/components/ui/spinner';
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
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { SegmentedControl } from '@/components/ui/segmented-control';
import { Switch } from '@/components/ui/switch';
import ProviderFormDialog from './provider-form-dialog.vue';
import {
  addAssistantModel,
  assistantConfig,
  assistantErrorKey,
  assistantProviders,
  clearAssistantHistory,
  defaultAssistantConfig,
  deleteAssistantModel,
  deleteAssistantProviderProfile,
  errorCategoryKey,
  loadAssistantProvider,
  probeAssistantModel,
  reasoningEffortLabelKey,
  saveAssistantConfig,
  setActiveAssistantProvider,
  syncAssistantProviderModels,
  testAssistantProvider,
  toggleAssistantProviderEnabled,
  updateAssistantModel,
  type AiPermissionPolicy,
  type ApiStyle,
  type AssistantConfig,
  type AssistantProviderProfile,
  type ConnectionTestResult,
  type ReasoningEffort,
} from '@/common/assistant';
import { retryVaultKeychainCleanup } from '@/common/vault';
import { useLang } from '@/lang';
import { useVaultStore } from '@/store/vaultStore';

const { t } = useLang();
const vault = useVaultStore();

const providerDialog = ref<InstanceType<typeof ProviderFormDialog> | null>(null);
const selectedProviderId = ref('');
const globalError = ref('');
const busyCleanup = ref(false);
const testingProviderId = ref('');
const providerTestResults = reactive<Record<string, ConnectionTestResult>>({});
const pendingDeleteProvider = ref<AssistantProviderProfile | null>(null);
const deletingProvider = ref(false);

const syncingModels = ref(false);
const addingModel = ref(false);
const manualModelName = ref('');
const modelSearch = ref('');
const modelFilter = ref<'all' | 'enabled'>('all');
const modelPreviewLimit = 3;
const recentlyAddedModel = ref('');
const showAllModels = ref(false);
const probingModels = reactive(new Set<string>());
const probingAll = ref(false);
let probeAllCancelled = false;

const configDraft = ref<AssistantConfig>(defaultAssistantConfig());
const savingConfig = ref(false);
const configStatus = ref('');
const promptDialogOpen = ref(false);
const promptDraft = ref('');
const confirmClearHistory = ref(false);
const clearingHistory = ref(false);

const blockedPatterns = ref('');
const rulesError = ref('');
const rulesSaved = ref(false);
const savingRules = ref(false);
const rulesSubmitting = ref(false);

const legacyCleanupPending = computed(() =>
  assistantProviders.value.some(provider => provider.legacyKeychainCleanupPending),
);

const selectedProvider = computed(
  () =>
    assistantProviders.value.find(p => p.id === selectedProviderId.value) ??
    assistantProviders.value.find(p => p.isDefault) ??
    assistantProviders.value[0] ??
    null,
);

const filteredModels = computed(() => {
  const provider = selectedProvider.value;
  if (!provider) return [];
  const query = modelSearch.value.trim().toLowerCase();
  return provider.models.filter(model => {
    if (modelFilter.value === 'enabled' && !model.enabled) return false;
    if (!query) return true;
    return (
      model.name.toLowerCase().includes(query) ||
      (model.displayName?.toLowerCase().includes(query) ?? false)
    );
  });
});

const visibleModels = computed(() => {
  const matches = filteredModels.value;
  if (showAllModels.value || matches.length <= modelPreviewLimit) return matches;
  const pinned = matches.filter(
    model =>
      model.name === selectedProvider.value?.selectedModel ||
      model.name === recentlyAddedModel.value,
  );
  const preview = new Set(pinned);
  for (const model of matches) {
    if (preview.size >= modelPreviewLimit) break;
    preview.add(model);
  }
  return matches.filter(model => preview.has(model));
});

const modelFilterOptions = computed(() => [
  { id: 'all', label: t('assistant.filterAll') },
  { id: 'enabled', label: t('assistant.filterEnabled') },
]);

const contextLineOptions = computed(() => [
  { id: '0', label: t('assistant.contextOff') },
  { id: '60', label: t('assistant.contextRecent') },
  { id: '120', label: t('assistant.contextExtended') },
]);

const protocolLabel = (style: ApiStyle) => {
  if (style === 'responses') return 'Responses';
  if (style === 'anthropic-messages') return 'Messages';
  return 'Chat';
};

const isDefaultModel = (provider: AssistantProviderProfile, modelName: string) =>
  provider.enabled &&
  provider.selectedModel === modelName &&
  provider.models.some(model => model.name === modelName && model.enabled);

const latencyBadgeVariant = (ms: number) => {
  if (ms < 800) return 'success';
  if (ms <= 2500) return 'warning';
  return 'destructive';
};

const formatSyncedAt = (unixSeconds: number) => {
  const diffSec = Math.max(0, Math.floor(Date.now() / 1000) - unixSeconds);
  if (diffSec < 60) return t('assistant.syncedJustNow');
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return t('assistant.syncedMinutesAgo', { count: mins });
  const hours = Math.floor(mins / 60);
  return t('assistant.syncedHoursAgo', { count: hours });
};

const syncSelection = () => {
  if (
    !selectedProviderId.value ||
    !assistantProviders.value.some(p => p.id === selectedProviderId.value)
  ) {
    selectedProviderId.value =
      assistantProviders.value.find(p => p.isDefault)?.id ?? assistantProviders.value[0]?.id ?? '';
  }
};

const settingsUnavailable = ref(false);
const loadingSettings = ref(false);
const rulesLoaded = ref(false);
const loadSettings = async () => {
  if (loadingSettings.value) return;
  loadingSettings.value = true;
  globalError.value = '';
  try {
    await loadAssistantProvider();
    configDraft.value = { ...defaultAssistantConfig(), ...assistantConfig.value };
    syncSelection();
    settingsUnavailable.value = false;
  } catch (failure) {
    settingsUnavailable.value = true;
    globalError.value =
      assistantErrorKey(failure) === 'vault.lockedHelp'
        ? 'vault.lockedHelp'
        : 'assistant.loadSettingsFailed';
  } finally {
    loadingSettings.value = false;
  }
};
onMounted(loadSettings);

const loadRules = async () => {
  if (savingRules.value) return;
  rulesError.value = '';
  savingRules.value = true;
  try {
    blockedPatterns.value = (await invoke<string[]>('get_assistant_command_rules')).join('\n');
    rulesLoaded.value = true;
  } catch {
    rulesError.value = 'assistant.commandRulesUnavailable';
  } finally {
    savingRules.value = false;
  }
};
onMounted(loadRules);

watch(
  () => vault.status?.locked,
  (locked, wasLocked) => {
    if (wasLocked && locked === false && globalError.value === 'vault.lockedHelp') {
      void loadSettings();
      if (!rulesLoaded.value) void loadRules();
    }
  },
);

watch(selectedProviderId, () => {
  modelSearch.value = '';
  recentlyAddedModel.value = '';
  modelFilter.value = 'all';
  showAllModels.value = false;
  manualModelName.value = '';
  addingModel.value = false;
});

const onProviderSaved = (profile: AssistantProviderProfile) => {
  delete providerTestResults[profile.id];
  selectedProviderId.value = profile.id;
  globalError.value = '';
};

const activateProvider = async (provider: AssistantProviderProfile) => {
  globalError.value = '';
  try {
    await setActiveAssistantProvider(provider.id, provider.selectedModel || undefined);
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  }
};

const toggleProvider = async (provider: AssistantProviderProfile, enabled: boolean) => {
  globalError.value = '';
  try {
    await toggleAssistantProviderEnabled(provider.id, enabled);
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  }
};

const testSavedProvider = async (provider: AssistantProviderProfile) => {
  if (testingProviderId.value) return;
  globalError.value = '';
  testingProviderId.value = provider.id;
  try {
    providerTestResults[provider.id] = await testAssistantProvider({
      id: provider.id,
      name: provider.name,
      kind: provider.kind,
      apiCompatibility: provider.apiCompatibility,
      apiStyle: provider.apiStyle,
      authStyle: provider.authStyle,
      baseUrl: provider.baseUrl,
      modelsUrl: provider.modelsUrl,
      proxyMode: provider.proxyMode,
      proxyUrl: provider.proxyUrl,
      proxyUsername: provider.proxyUsername,
      skipTlsVerify: provider.skipTlsVerify,
      selectedModel: provider.selectedModel,
    });
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  } finally {
    testingProviderId.value = '';
  }
};

const confirmDeleteProvider = async () => {
  const target = pendingDeleteProvider.value;
  if (!target || deletingProvider.value) return;
  deletingProvider.value = true;
  globalError.value = '';
  try {
    await deleteAssistantProviderProfile(target.id);
    pendingDeleteProvider.value = null;
    syncSelection();
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  } finally {
    deletingProvider.value = false;
  }
};

const syncModels = async () => {
  const provider = selectedProvider.value;
  if (!provider || syncingModels.value) return;
  syncingModels.value = true;
  globalError.value = '';
  try {
    await syncAssistantProviderModels(provider.id);
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  } finally {
    syncingModels.value = false;
  }
};

const addingModelPending = ref(false);
const beginAddModel = async () => {
  addingModel.value = true;
  await nextTick();
  document.getElementById('assistant-new-model')?.focus();
};
const endAddModel = async () => {
  addingModel.value = false;
  manualModelName.value = '';
  await nextTick();
  document.getElementById('assistant-add-model')?.focus();
};
const submitManualModel = async () => {
  const provider = selectedProvider.value;
  const name = manualModelName.value.trim();
  if (!provider || !name || addingModelPending.value) return;
  addingModelPending.value = true;
  globalError.value = '';
  try {
    await addAssistantModel(provider.id, name);
    if (selectedProvider.value?.id === provider.id) {
      recentlyAddedModel.value = name;
      if (!filteredModels.value.some(model => model.name === name)) {
        modelFilter.value = 'all';
        modelSearch.value = '';
      }
      await endAddModel();
    }
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  } finally {
    addingModelPending.value = false;
  }
};

const removeModel = async (providerId: string, name: string) => {
  globalError.value = '';
  try {
    await deleteAssistantModel(providerId, name);
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  }
};

const selectDefaultModel = async (provider: AssistantProviderProfile, name: string) => {
  globalError.value = '';
  try {
    await setActiveAssistantProvider(provider.id, name);
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  }
};

const toggleModelEnabled = async (providerId: string, name: string, enabled: boolean) => {
  globalError.value = '';
  try {
    await updateAssistantModel({ providerId, name, enabled });
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  }
};

const setModelReasoning = async (
  providerId: string,
  name: string,
  reasoningEffort: ReasoningEffort,
) => {
  globalError.value = '';
  try {
    await updateAssistantModel({ providerId, name, reasoningEffort });
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  }
};

const enableCustomReasoning = async (providerId: string, name: string) => {
  globalError.value = '';
  try {
    await updateAssistantModel({ providerId, name, supportsReasoning: true });
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  }
};

const probeSingleModel = async (providerId: string, name: string) => {
  if (probingModels.has(name)) return;
  probingModels.add(name);
  globalError.value = '';
  try {
    await probeAssistantModel(providerId, name, 10_000);
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  } finally {
    probingModels.delete(name);
  }
};

const probeAllModels = async () => {
  const provider = selectedProvider.value;
  if (!provider || probingAll.value) return;
  const targets = filteredModels.value.filter(m => m.enabled).map(m => m.name);
  if (!targets.length) return;
  probingAll.value = true;
  probeAllCancelled = false;
  let cursor = 0;
  const worker = async () => {
    while (!probeAllCancelled && cursor < targets.length) {
      const modelName = targets[cursor++];
      await probeSingleModel(provider.id, modelName);
    }
  };
  await Promise.all(Array.from({ length: Math.min(3, targets.length) }, () => worker()));
  probingAll.value = false;
};

const cancelProbeAll = () => {
  probeAllCancelled = true;
};

const retryCleanup = async () => {
  if (busyCleanup.value) return;
  busyCleanup.value = true;
  globalError.value = '';
  try {
    vault.apply(await retryVaultKeychainCleanup());
    await loadAssistantProvider();
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  } finally {
    busyCleanup.value = false;
  }
};

const saveCurrentConfig = async () => {
  if (savingConfig.value) return;
  savingConfig.value = true;
  globalError.value = '';
  configStatus.value = '';
  try {
    const saved = await saveAssistantConfig({
      ...configDraft.value,
      maxIterations: Math.min(50, Math.max(1, Math.floor(configDraft.value.maxIterations || 8))),
      wallClockBudgetMin: Math.min(
        30,
        Math.max(1, Math.floor(configDraft.value.wallClockBudgetMin || 5)),
      ),
      tokenBudget: Math.min(
        2_000_000,
        Math.max(10_000, Math.floor(configDraft.value.tokenBudget || 120_000)),
      ),
    });
    configDraft.value = saved;
    configStatus.value = 'assistant.configSaved';
    return true;
  } catch (failure) {
    configDraft.value = { ...defaultAssistantConfig(), ...assistantConfig.value };
    globalError.value = assistantErrorKey(failure);
  } finally {
    savingConfig.value = false;
  }
};

const patchConfig = (patch: Partial<AssistantConfig>) => {
  if (savingConfig.value) return;
  configDraft.value = { ...configDraft.value, ...patch };
  void saveCurrentConfig();
};

const updateDefaultPermissions = (policy: AiPermissionPolicy | null) => {
  if (!policy) return;
  patchConfig({ permissionDefaults: policy });
};

const openPromptEditor = () => {
  globalError.value = '';
  promptDraft.value = configDraft.value.systemPrompt;
  promptDialogOpen.value = true;
};

const saveGlobalPrompt = async () => {
  if (savingConfig.value) return;
  const previous = configDraft.value;
  configDraft.value = { ...previous, systemPrompt: promptDraft.value.trim() };
  if (await saveCurrentConfig()) promptDialogOpen.value = false;
  else configDraft.value = previous;
};

const clearGlobalPrompt = () => {
  patchConfig({ systemPrompt: '' });
};

const runClearHistory = async () => {
  if (clearingHistory.value) return;
  clearingHistory.value = true;
  globalError.value = '';
  try {
    await clearAssistantHistory();
    confirmClearHistory.value = false;
    configStatus.value = 'assistant.historyCleared';
  } catch (failure) {
    globalError.value = assistantErrorKey(failure);
  } finally {
    clearingHistory.value = false;
  }
};

const saveRules = async () => {
  if (!rulesLoaded.value || savingRules.value) return;
  rulesError.value = '';
  rulesSaved.value = false;
  savingRules.value = true;
  rulesSubmitting.value = true;
  try {
    const patterns = blockedPatterns.value
      .split('\n')
      .map(value => value.trim())
      .filter(Boolean);
    const saved = await invoke<string[]>('save_assistant_command_rules', { patterns });
    blockedPatterns.value = saved.join('\n');
    rulesSaved.value = true;
  } catch (failure) {
    rulesError.value = String(failure).includes('ASSISTANT_RULES_INVALID')
      ? 'assistant.commandRulesInvalid'
      : 'assistant.commandRulesUnavailable';
  } finally {
    savingRules.value = false;
    rulesSubmitting.value = false;
  }
};
</script>

<style scoped>
.assistant-settings {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 20px;
}
.assistant-defaults > section {
  border-block-start: 1px solid hsl(var(--border));
  padding-block-start: 16px;
}
.assistant-settings section {
  min-width: 0;
  grid-template-columns: minmax(0, 1fr);
}
.provider-card > button {
  flex-basis: 168px;
}
.provider-actions {
  min-width: 0;
}

.provider-card {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px 14px;
  border-bottom: 1px solid hsl(var(--border));
  padding: 12px 14px;
}

.provider-card:last-child {
  border-bottom: 0;
}

.provider-card:hover {
  background: var(--list-hover-bg);
}

.provider-card--selected {
  background: hsl(var(--surface));
}

.model-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px 12px;
  border-bottom: 1px solid hsl(var(--border));
  padding: 8px 12px;
}

.model-row:last-child {
  border-bottom: 0;
}

.reasoning-trigger {
  display: inline-flex;
  height: 24px;
  align-items: center;
  gap: 4px;
  border-radius: 6px;
  border: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  padding-inline: 8px;
  font-size: 11.5px;
}

.reasoning-trigger:hover {
  background: hsl(var(--accent));
}

.reasoning-trigger:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: 1px;
}

.rules-textarea {
  width: 100%;
  resize: vertical;
  border-radius: 6px;
  border: 1px solid hsl(var(--border));
  background: hsl(var(--background));
  padding: 8px;
  font-size: 13px;
}

.retention-select {
  height: 30px;
  border-radius: 6px;
  border: 1px solid hsl(var(--border));
  background: hsl(var(--background));
  padding-inline: 8px;
  font-size: 12.5px;
}

.provider-notice {
  position: sticky;
  inset-block-start: 0;
  z-index: 1;
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 6px 10px;
}

.provider-notice a {
  color: hsl(var(--primary-text));
  text-decoration: underline;
  text-underline-offset: 2px;
}

.cleanup-notice {
  display: grid;
  justify-items: start;
  gap: 8px;
  padding: 10px 12px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--surface));
  color: hsl(var(--muted-foreground));
  font-size: 13px;
}
</style>
