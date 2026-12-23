<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue';
import { useI18n } from 'vue-i18n';

const props = defineProps<{ register: boolean }>();
const emit = defineEmits<{ verified: [token: string]; failed: [] }>();
const { t } = useI18n();
const frame = ref<HTMLIFrameElement>();
const origin = 'https://console.geekfun.club';
let channel: MessageChannel | undefined;
let complete = false;
const finish = (token?: string) => {
  if (complete) return;
  complete = true;
  window.clearTimeout(timeout);
  channel?.port1.close();
  if (token) emit('verified', token);
  else emit('failed');
};
const timeout = window.setTimeout(finish, 60000);
const start = () => {
  if (complete) return;
  channel?.port1.close();
  const active = new MessageChannel();
  channel = active;
  active.port1.onmessage = ({ data }) => {
    if (channel !== active) return;
    if (data?.status === 'verified' && typeof data.token === 'string' && data.token.length <= 2048)
      finish(data.token);
    else finish();
  };
  try {
    frame.value?.contentWindow?.postMessage(
      {
        action: props.register ? 'register' : 'login',
      },
      origin,
      [active.port2],
    );
  } catch {
    finish();
  }
};
onBeforeUnmount(() => {
  complete = true;
  window.clearTimeout(timeout);
  channel?.port1.close();
});
</script>

<template>
  <iframe
    ref="frame"
    :src="`${origin}/mobile-verification.html`"
    :title="t('mobileAccount.verify')"
    sandbox="allow-scripts allow-same-origin"
    referrerpolicy="no-referrer"
    class="border-0 h-20 w-full"
    @load="start"
    @error="finish()"
  />
</template>
