import { createHash } from 'node:crypto'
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
  // Only transform the audited 0.4.0-beta.7 builder, including earlier local patch levels.
  const previous = [enabled, windows, storage, anchor].find(block => contents.includes(block))
  const original = previous ? contents.replace(previous, anchor) : contents
  const digest = createHash('sha256').update(original).digest('hex')
  if (!previous || digest !== 'e6775cb617ba9cc1840491888b5e44059e836e7f77852545acbc88f5cb2ef068')
    throw new Error('Review the installed @ohos-rs/ability WebBuilder before applying the AnyTerm patch')
  if (previous === enabled)
    return

  // Replace the local file without writing through an OHPM cache hard link.
  const temporary = `${source}.tmp`
  writeFileSync(temporary, original.replace(anchor, enabled))
  renameSync(temporary, source)
}

configureWorkspace()

export default { system: hapTasks, plugins: [] }
