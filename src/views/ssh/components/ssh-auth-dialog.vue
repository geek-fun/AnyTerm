<template>
  <Dialog :open="!!challenge" @update:open="open => !open && cancel()">
    <DialogContent
      v-if="challenge"
      :mobile="challenge.kind === 'hostKey' ? 'dialog' : 'sheet'"
      :show-close="!submitting"
      @interact-outside.prevent
      @open-auto-focus.prevent="focusPrompt"
      @close-auto-focus.prevent="restoreFocus"
    >
      <DialogHeader>
        <DialogTitle>
          {{ $t(promptTitle) }}
        </DialogTitle>
        <DialogDescription class="break-all">{{ challenge.target }}</DialogDescription>
      </DialogHeader>
      <form :key="challenge.id" ref="form" class="grid gap-4" @submit.prevent="submit">
        <p
          v-if="challenge.kind === 'passphrase' && challenge.retry"
          role="alert"
          class="text-sm text-destructive-text"
        >
          {{ $t('sshAuth.wrongPassphrase') }}
        </p>
        <div v-if="challenge.kind === 'hostKey'" class="grid gap-3">
          <code class="select-text break-all">{{ challenge.fingerprint }}</code>
          <p>{{ $t('sshAuth.confirmFingerprint') }}</p>
        </div>
        <template v-if="challenge.kind === 'keyboardInteractive'">
          <p v-if="challenge.name" class="whitespace-pre-wrap break-words text-sm font-medium">
            {{ challenge.name }}
          </p>
          <p v-if="challenge.instructions" class="whitespace-pre-wrap break-words text-sm">
            {{ challenge.instructions }}
          </p>
        </template>
        <div v-for="(prompt, index) in fields" :key="index" class="grid gap-1.5">
          <Label :for="`ssh-answer-${index}`" class="whitespace-pre-wrap break-words">
            {{ prompt.label || $t('sshAuth.response', { number: index + 1 }) }}
          </Label>
          <div class="flex flex-wrap items-center gap-2">
            <input
              :id="`ssh-answer-${index}`"
              :name="`answer-${index}`"
              :type="prompt.echo ? 'text' : 'password'"
              :placeholder="otpIndex === index ? $t('sshAuth.savedCodeSelected') : undefined"
              :disabled="submitting"
              :required="challenge.kind !== 'keyboardInteractive'"
              autocomplete="off"
              spellcheck="false"
              class="ui-field h-8 min-w-30 flex-1 rounded-md border border-input bg-background px-3 text-sm"
              @input="otpIndex === index && (otpIndex = undefined)"
            />
            <Button
              v-if="
                challenge.kind === 'keyboardInteractive' && challenge.otpAvailable && !prompt.echo
              "
              type="button"
              variant="outline"
              :aria-pressed="otpIndex === index"
              :disabled="submitting"
              @click="selectOtp(index)"
            >
              {{ $t('sshAuth.useSavedCode') }}
            </Button>
          </div>
        </div>
        <p v-if="error" role="alert" class="text-sm text-destructive-text">{{ error }}</p>
        <p class="sr-only" role="status">{{ submitting ? $t('sshAuth.sending') : '' }}</p>
        <DialogFooter>
          <Button type="button" variant="outline" :disabled="submitting" @click="cancel">
            {{ $t('dialogOps.cancel') }}
          </Button>
          <Button
            type="submit"
            :disabled="submitting"
            :pending="submitting"
            :pending-label="$t('sshAuth.sending')"
          >
            {{ $t(challenge.kind === 'hostKey' ? 'sshAuth.trust' : 'sshAuth.continue') }}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Label } from '@/components/ui/label';
import { answerSshChallenge, sshChallenges, sshErrorText } from '@/common/ssh';
import { useLang } from '@/lang';
import { useVaultStore } from '@/store/vaultStore';

const { t } = useLang();
const vault = useVaultStore();
const challenge = computed(() => sshChallenges.value[0]);
const promptTitle = computed(() => {
  switch (challenge.value?.kind) {
    case 'hostKey':
      return 'sshRoute.hostKey';
    case 'password':
      return 'sshAuth.passwordPrompt';
    case 'passphrase':
      return 'sshAuth.passphrase';
    default:
      return 'sshAuth.verifyIdentity';
  }
});
const fields = computed(() =>
  challenge.value?.kind === 'hostKey'
    ? []
    : challenge.value?.kind === 'keyboardInteractive'
      ? challenge.value.prompts
      : [
          {
            label: t(
              challenge.value?.kind === 'password' ? 'sshAuth.password' : 'sshAuth.passphrase',
            ),
            echo: false,
          },
        ],
);
const form = ref<HTMLFormElement>();
const otpIndex = ref<number>();
const submitting = ref(false);
const error = ref('');
let previousFocus: HTMLElement | null;

const focusPrompt = () =>
  form.value
    ?.querySelector<HTMLElement>(
      challenge.value?.kind === 'hostKey'
        ? 'button[type="button"]'
        : 'input, button[type="submit"]',
    )
    ?.focus();
const restoreFocus = () => {
  if (challenge.value) return;
  previousFocus?.focus();
  previousFocus = null;
};

watch(challenge, (current, previous) => {
  if (current && !previous) {
    previousFocus = current.returnFocus ?? (document.activeElement as HTMLElement | null);
  }
  otpIndex.value = undefined;
  submitting.value = false;
  error.value = '';
  if (current) {
    if (vault.status?.locked) void cancel();
    else void nextTick(focusPrompt);
  }
});

const selectOtp = (index: number) => {
  if (otpIndex.value === index) {
    otpIndex.value = undefined;
    return;
  }
  otpIndex.value = index;
  const input = form.value?.elements.namedItem(`answer-${index}`) as HTMLInputElement | null;
  if (input) input.value = '';
};

const cancel = async () => {
  const current = challenge.value;
  if (!current || submitting.value) return;
  form.value?.reset();
  await send(current.id, null);
};

const send = async (id: string, answer: Parameters<typeof answerSshChallenge>[1]) => {
  submitting.value = true;
  error.value = '';
  try {
    await answerSshChallenge(id, answer);
  } catch (failure) {
    if (challenge.value?.id !== id) return;
    error.value = sshErrorText(failure, (key, values) => t(key, values ?? {}));
  } finally {
    if (challenge.value?.id === id) submitting.value = false;
  }
};

const submit = async () => {
  if (!challenge.value || !form.value || submitting.value) return;
  if (challenge.value.kind === 'hostKey') {
    await send(challenge.value.id, { values: [challenge.value.fingerprint] });
    return;
  }
  const data = new FormData(form.value);
  const values = fields.value.map((_, index) => String(data.get(`answer-${index}`) ?? ''));
  await send(challenge.value.id, { values, otpIndex: otpIndex.value });
};

watch(
  () => vault.status?.locked,
  locked => {
    if (locked) void cancel();
  },
);
</script>
