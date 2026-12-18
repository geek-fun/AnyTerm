<template>
  <div class="grid gap-3">
    <div v-if="allowInherit" class="flex items-center justify-between gap-3">
      <div class="grid gap-0.5">
        <span class="text-sm font-medium">{{ $t('assistant.useSystemDefault') }}</span>
        <span class="text-xs text-muted-foreground">
          {{
            $t('assistant.inheritsDefault', {
              level: $t(levelLabelKey(inheritedPolicy?.accessLevel ?? 'read_modify')),
            })
          }}
        </span>
      </div>
      <Switch
        :checked="modelValue === null"
        :disabled="disabled"
        :aria-label="$t('assistant.useSystemDefault')"
        @update:checked="toggleInherit"
      />
    </div>

    <template v-if="effectivePolicy">
      <RadioGroup
        :model-value="effectivePolicy.accessLevel"
        class="grid gap-2"
        :disabled="disabled"
        @update:model-value="selectLevel"
      >
        <label
          v-for="option in levelOptions"
          :key="option.value"
          class="ui-pressable flex cursor-pointer items-start gap-2.5 rounded-md border border-border bg-surface/60 px-3 py-2 text-sm"
          :class="{
            'border-ring bg-selection/40': effectivePolicy.accessLevel === option.value,
            'pointer-events-none opacity-60': disabled,
          }"
        >
          <RadioGroupItem
            :value="option.value"
            class="mt-0.5 h-4 w-4 shrink-0 rounded-full border border-input bg-background focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            <RadioGroupIndicator class="flex h-full w-full items-center justify-center">
              <span class="h-2 w-2 rounded-full bg-ring" />
            </RadioGroupIndicator>
          </RadioGroupItem>
          <div class="grid gap-0.5">
            <span class="font-medium leading-tight">{{ $t(option.labelKey) }}</span>
            <span class="text-xs text-muted-foreground">{{ $t(option.descKey) }}</span>
          </div>
        </label>
      </RadioGroup>

      <div
        v-if="effectivePolicy.accessLevel === 'custom'"
        class="grid gap-2.5 rounded-md border border-border bg-surface p-3"
      >
        <p class="text-xs font-medium text-muted-foreground">
          {{ $t('assistant.customAssistantTiers') }}
        </p>
        <div class="flex items-center justify-between gap-2">
          <span class="text-sm">{{ $t('assistant.riskSafe') }}</span>
          <Switch
            :checked="effectivePolicy.allowSafe"
            :disabled="disabled"
            :aria-label="$t('assistant.riskSafe')"
            @update:checked="v => updateCustom({ allowSafe: v })"
          />
        </div>
        <div class="flex items-center justify-between gap-2">
          <span class="text-sm">{{ $t('assistant.riskElevated') }}</span>
          <Switch
            :checked="effectivePolicy.allowElevated"
            :disabled="disabled"
            :aria-label="$t('assistant.riskElevated')"
            @update:checked="v => updateCustom({ allowElevated: v })"
          />
        </div>
        <div class="flex items-center justify-between gap-2">
          <span class="text-sm">{{ $t('assistant.riskDestructive') }}</span>
          <Switch
            :checked="effectivePolicy.allowDestructive"
            :disabled="disabled"
            :aria-label="$t('assistant.riskDestructive')"
            @update:checked="v => updateCustom({ allowDestructive: v })"
          />
        </div>
        <p class="mt-1 border-t border-border pt-2.5 text-xs font-medium text-muted-foreground">
          {{ $t('assistant.customMcpCapabilities') }}
        </p>
        <div class="flex items-center justify-between gap-2">
          <span class="text-sm">{{ $t('mcp.readOutput') }}</span>
          <Switch
            :checked="effectivePolicy.mcpReadOutput"
            :disabled="disabled"
            :aria-label="$t('mcp.readOutput')"
            @update:checked="v => updateCustom({ mcpReadOutput: v })"
          />
        </div>
        <div class="flex items-center justify-between gap-2">
          <span class="text-sm">{{ $t('mcp.openSession') }}</span>
          <Switch
            :checked="effectivePolicy.mcpOpenSession"
            :disabled="disabled"
            :aria-label="$t('mcp.openSession')"
            @update:checked="v => updateCustom({ mcpOpenSession: v })"
          />
        </div>
        <div class="flex items-center justify-between gap-2">
          <span class="text-sm">{{ $t('mcp.runCommand') }}</span>
          <Switch
            :checked="effectivePolicy.mcpRunCommand"
            :disabled="disabled"
            :aria-label="$t('mcp.runCommand')"
            @update:checked="v => updateCustom({ mcpRunCommand: v })"
          />
        </div>
        <div
          v-for="tool in mcpToolGrants"
          :key="tool.id"
          class="flex items-center justify-between gap-2"
        >
          <span class="text-sm">{{ $t(tool.label) }}</span>
          <Switch
            :checked="effectivePolicy.mcpTools?.[tool.id] ?? false"
            :disabled="disabled"
            :aria-label="$t(tool.label)"
            @update:checked="
              v => updateCustom({ mcpTools: { ...effectivePolicy?.mcpTools, [tool.id]: v } })
            "
          />
        </div>
      </div>
    </template>

    <p class="text-xs text-muted-foreground">
      {{ $t('assistant.hardProtectionsNote') }}
    </p>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import { mcpToolGrants } from '@/common/mcp';
import { RadioGroupIndicator, RadioGroupItem } from 'radix-vue';
import { RadioGroup } from '@/components/ui/radio-group';
import { Switch } from '@/components/ui/switch';
import {
  permissionPolicyForLevel,
  type AiAccessLevel,
  type AiPermissionPolicy,
} from '@/common/assistant';

const props = withDefaults(
  defineProps<{
    modelValue: AiPermissionPolicy | null;
    allowInherit?: boolean;
    inheritedPolicy?: AiPermissionPolicy;
    disabled?: boolean;
  }>(),
  {
    allowInherit: false,
    inheritedPolicy: undefined,
    disabled: false,
  },
);

const emit = defineEmits<{
  'update:modelValue': [value: AiPermissionPolicy | null];
}>();

const levelOptions: readonly {
  value: AiAccessLevel;
  labelKey: string;
  descKey: string;
}[] = [
  {
    value: 'no_access',
    labelKey: 'assistant.accessNoAccess',
    descKey: 'assistant.accessNoAccessDesc',
  },
  {
    value: 'read_only',
    labelKey: 'assistant.accessReadOnly',
    descKey: 'assistant.accessReadOnlyDesc',
  },
  {
    value: 'read_modify',
    labelKey: 'assistant.accessReadModify',
    descKey: 'assistant.accessReadModifyDesc',
  },
  {
    value: 'full_access',
    labelKey: 'assistant.accessFullAccess',
    descKey: 'assistant.accessFullAccessDesc',
  },
  {
    value: 'custom',
    labelKey: 'assistant.accessCustom',
    descKey: 'assistant.accessCustomDesc',
  },
];

const levelLabelKey = (level: AiAccessLevel) =>
  levelOptions.find(option => option.value === level)?.labelKey ?? 'assistant.accessReadModify';

const effectivePolicy = computed(() =>
  props.allowInherit
    ? props.modelValue
    : (props.modelValue ?? permissionPolicyForLevel('read_modify')),
);

const toggleInherit = (inherit: boolean) => {
  if (inherit) {
    emit('update:modelValue', null);
  } else {
    emit('update:modelValue', props.inheritedPolicy ?? permissionPolicyForLevel('read_modify'));
  }
};

const selectLevel = (value: unknown) => {
  if (
    value !== 'no_access' &&
    value !== 'read_only' &&
    value !== 'read_modify' &&
    value !== 'full_access' &&
    value !== 'custom'
  ) {
    return;
  }
  if (value === 'custom') {
    const base = effectivePolicy.value ?? permissionPolicyForLevel('read_modify');
    const inherited = !props.allowInherit && base.accessLevel !== 'custom';
    emit('update:modelValue', {
      ...base,
      accessLevel: 'custom',
      ...(inherited ? { mcpReadOutput: false, mcpRunCommand: false, mcpOpenSession: false } : {}),
    });
    return;
  }
  emit('update:modelValue', permissionPolicyForLevel(value));
};

const updateCustom = (patch: Partial<AiPermissionPolicy>) => {
  const base = effectivePolicy.value ?? permissionPolicyForLevel('custom');
  emit('update:modelValue', { ...base, ...patch, accessLevel: 'custom' });
};
</script>
