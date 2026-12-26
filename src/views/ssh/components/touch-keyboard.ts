// Keep xterm's cursor-positioned textarea, clipboard and hardware shortcut handling.
// Intercept text before xterm sees keyCode 229. Only committed DOM edits own text input.
export const bindTouchKeyboard = (
  container: HTMLElement,
  field: HTMLTextAreaElement,
  enabled: () => boolean,
  send: (text: string) => void,
) => {
  const listeners = new AbortController();
  const options = { capture: true, signal: listeners.signal };
  let composing = false;
  let commit: ReturnType<typeof setTimeout> | undefined;
  const reset = () => {
    composing = false;
    clearTimeout(commit);
    commit = undefined;
    field.value = '';
  };
  const flush = () => {
    // WebKit encodes a space typed into an empty field as NBSP. Never rewrite
    // pasted text (handled by the pane) or an IME commit.
    const text = !commit && field.value === '\u00a0' ? ' ' : field.value;
    reset();
    if (text && enabled()) send(text.replace(/\r?\n/g, '\r'));
  };
  const handle = (event: Event) => {
    if (event.target !== field) return;
    if (event instanceof KeyboardEvent) {
      if (
        !composing &&
        !event.isComposing &&
        event.keyCode !== 229 &&
        (event.ctrlKey || event.metaKey || event.altKey || event.key.length !== 1)
      )
        return;
    }
    event.stopImmediatePropagation();
    // Late IME edits can arrive after a tab switch or lock. Never prepend them to the next key.
    if (!enabled()) {
      if (event.cancelable) event.preventDefault();
      reset();
      return;
    }
    switch (event.type) {
      case 'compositionstart':
        composing = true;
        break;
      case 'compositionend':
        composing = false;
        // WebKit can deliver the final input on either side of compositionend.
        commit = setTimeout(flush);
        break;
      case 'beforeinput': {
        const input = event as InputEvent;
        if (composing || input.isComposing) return;
        if (input.inputType === 'deleteContentBackward' && !field.value) {
          event.preventDefault();
          send('\x7f');
        }
        break;
      }
      case 'input':
        if (!composing && !(event as InputEvent).isComposing) flush();
    }
  };
  field.autocapitalize = 'off';
  field.setAttribute('autocorrect', 'off');
  field.setAttribute('autocomplete', 'off');
  for (const name of [
    'keydown',
    'keypress',
    'beforeinput',
    'input',
    'compositionstart',
    'compositionupdate',
    'compositionend',
  ])
    container.addEventListener(name, handle, options);
  field.addEventListener('blur', reset, options);
  return {
    reset,
    dispose: () => {
      listeners.abort();
      reset();
    },
  };
};
