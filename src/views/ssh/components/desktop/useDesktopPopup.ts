import { nextTick, onBeforeUnmount, ref, shallowRef, watch } from 'vue';

// ArkWeb creates a same-origin blank child. Move the existing viewport so the
// transport, consent, frame decoder and input queue stay in the main workspace.
export const useDesktopPopup = (enabled: () => boolean, focus: () => void, release: () => void) => {
  const target = shallowRef<HTMLElement>();
  const focused = ref(false);
  const pending = ref(false);
  const failed = ref(false);
  let child: Window | null;
  let timer: number | undefined;
  let observer: MutationObserver | undefined;

  const close = () => {
    if (!child) return;
    const previous = child;
    child = null;
    clearInterval(timer);
    observer?.disconnect();
    pending.value = focused.value = false;
    release();
    target.value = undefined;
    void nextTick(() => {
      previous.close();
      if (enabled()) focus();
    });
  };

  const open = (mode: 'mini' | 'window') => {
    if (!enabled() || child) return;
    failed.value = false;
    const popup = window.open(
      'about:blank#anyterm-' + mode,
      '_blank',
      mode === 'mini' ? 'popup,width=550,height=360' : 'popup,width=1100,height=740',
    );
    if (!popup) {
      failed.value = true;
      return;
    }
    child = popup;
    pending.value = true;
    const deadline = Date.now() + 6500;
    const attach = () => {
      const doc = popup.document;
      doc.title = 'AnyTerm';
      const styles = doc.createElement('style');
      styles.textContent = Array.from(document.styleSheets)
        .flatMap(sheet => {
          try {
            return Array.from(sheet.cssRules, rule => rule.cssText);
          } catch {
            return [];
          }
        })
        .join('\n');
      doc.head.append(styles);
      const sync = () => {
        doc.documentElement.className = document.documentElement.className;
        doc.documentElement.style.cssText = document.documentElement.style.cssText;
      };
      sync();
      observer = new MutationObserver(sync);
      observer.observe(document.documentElement, { attributes: true });
      doc.body.style.cssText =
        'margin:0;display:flex;flex-direction:column;height:100dvh;overflow:hidden';
      popup.addEventListener('blur', () => {
        focused.value = false;
        release();
      });
      popup.addEventListener('focus', () => (focused.value = true));
      popup.addEventListener('pagehide', close, { once: true });
      pending.value = false;
      target.value = doc.body;
      focused.value = doc.hasFocus();
      void nextTick(focus);
    };
    timer = window.setInterval(() => {
      if (popup.closed || (pending.value && Date.now() > deadline)) {
        failed.value = pending.value;
        close();
        return;
      }
      if (!pending.value) return;
      try {
        if (popup.location.hash === '#anyterm-' + mode && popup.document.readyState === 'complete')
          attach();
      } catch {
        failed.value = true;
        close();
      }
    }, 100);
  };
  watch(
    enabled,
    allowed => {
      if (!allowed) close();
    },
    { flush: 'sync' },
  );
  onBeforeUnmount(close);
  return { target, focused, pending, failed, open, close };
};
