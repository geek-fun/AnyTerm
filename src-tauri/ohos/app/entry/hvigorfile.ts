import { existsSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { hapTasks } from '@ohos/hvigor-ohos-plugin'

// The pinned ability creates ArkWeb internally. Drop handlers must be on the
// Web node itself because ArkWeb consumes them before the enclosing Column.
const configureWorkspace = () => {
  const source = join(__dirname, 'oh_modules/@ohos-rs/ability/src/main/ets/webview/DefaultWebview.ets')
  if (!existsSync(source))
    return

  const contents = readFileSync(source, 'utf8')
  const anchor = '\n    .javaScriptAccess(data?.javascriptEnable)'
  const storage = `${anchor}\n    .domStorageAccess(true)`
  const windows = `${storage}
    .multiWindowAccess(true)
    .onWindowNew((event: OnWindowNewEvent) => {
      const open = AppStorage.get<Record<string, (event: OnWindowNewEvent) => void>>('anytermDesktop')?.['open']
      if (open) {
        open(event)
      } else {
        event.handler.setWebController(null)
      }
    })`
  const enabled = `${windows}
    .allowDrop(['general.file', 'general.file-uri'])
    .onDragMove((event: DragEvent) => {
      AppStorage.get<Record<string, (e: DragEvent, phase: string) => void>>('anytermFiles')?.['drag'](event, 'move')
    })
    .onDragLeave((event: DragEvent) => {
      AppStorage.get<Record<string, (e: DragEvent, phase: string) => void>>('anytermFiles')?.['drag'](event, 'leave')
    })
    .onDrop((event: DragEvent) => {
      AppStorage.get<Record<string, (e: DragEvent, phase: string) => void>>('anytermFiles')?.['drag'](event, 'drop')
    })`
  if (contents.includes(enabled))
    return
  if (!contents.includes(anchor))
    throw new Error('Check DOM storage support in the installed @ohos-rs/ability WebBuilder')

  // Replace the local file without writing through an OHPM cache hard link.
  const temporary = `${source}.tmp`
  const previous = [windows, storage, anchor].find(block => contents.includes(block))!
  writeFileSync(temporary, contents.replace(previous, enabled))
  renameSync(temporary, source)
}

configureWorkspace()

export default { system: hapTasks, plugins: [] }
