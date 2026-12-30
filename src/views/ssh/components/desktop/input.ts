import { invoke } from '@tauri-apps/api/core';
import type { InputEvent } from './protocol';

export const sendDesktopInputBatch = async (id: string, queue: InputEvent[]) => {
  try {
    await invoke('desktop_input', { id, events: queue.splice(0, 128) });
  } catch (error) {
    if ((error instanceof Error ? error.message : String(error)) !== 'DESKTOP_VIEW_ONLY')
      throw error;
    // A lock may overtake this batch. Only discard input from its original control period.
    queue.length = 0;
  }
};
