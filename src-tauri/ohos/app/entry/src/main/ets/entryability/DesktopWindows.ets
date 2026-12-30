import { display, window } from '@kit.ArkUI'
import { deviceInfo } from '@kit.BasicServicesKit'
import { webview } from '@kit.ArkWeb'

let serial = 0
const children = new Map<string, DesktopWindow>()

export async function displayLayout(): Promise<number[][]> {
  const screens = await display.getAllDisplays()
  const primary = screens.find((item: display.Display) => item.sourceMode === display.DisplaySourceMode.MAIN)
  if (!primary) return []
  const rects: number[][] = []
  for (const item of screens) {
    if (item.id === primary.id || item.sourceMode === display.DisplaySourceMode.EXTEND) {
      rects.push([(item.x ?? 0) - (primary.x ?? 0), (item.y ?? 0) - (primary.y ?? 0),
        item.width, item.height])
    }
  }
  return rects
}

// A tab can close or lock while the window manager is resizing the workspace.
// Serialize transitions so a late restore cannot resize the next desktop.
export class DesktopPresentation {
  private pending: Promise<void> = Promise.resolve()
  private restore?: () => Promise<void>

  private stage: window.WindowStage

  constructor(stage: window.WindowStage) {
    this.stage = stage
  }

  async change(mode: string): Promise<string> {
    const task = this.pending.then(() => this.apply(mode))
    this.pending = task.catch(() => {})
    await task
    return ''
  }

  private async apply(mode: string): Promise<void> {
    const undo = this.restore
    if (undo) {
      await undo()
      this.restore = undefined
    }
    if (mode === 'restore') return
    const win = this.stage.getMainWindowSync()
    const status = win.getWindowStatus()
    const maximized = status === window.WindowStatusType.MAXIMIZE
    const full = status === window.WindowStatusType.FULL_SCREEN
    if (mode !== 'span') {
      if (full || (status !== window.WindowStatusType.FLOATING && !maximized)) return
      await win.maximize(window.MaximizePresentation.ENTER_IMMERSIVE)
      this.restore = async (): Promise<void> => {
        if (maximized) await win.maximize(window.MaximizePresentation.EXIT_IMMERSIVE)
        else await win.recover()
      }
      return
    }
    const screens = await displayLayout()
    if (screens.length < 2) throw new Error('Extended display unavailable')
    const left = Math.min(...screens.map(item => item[0]))
    const top = Math.min(...screens.map(item => item[1]))
    const width = Math.max(...screens.map(item => item[0] + item[2])) - left
    const height = Math.max(...screens.map(item => item[1] + item[3])) - top
    let before: window.WindowProperties | undefined = undefined
    const restore = async (): Promise<void> => {
      try {
        if (before) {
          const rect = before.windowRect
          const global = before.globalDisplayRect
          await win.resizeAsync(rect.width, rect.height)
          // Pair each saved position with the API for its coordinate system.
          if (global && global.width > 0 && global.height > 0) {
            await win.moveWindowToGlobalDisplay(global.left, global.top)
          } else {
            await win.moveWindowToAsync(rect.left, rect.top, { displayId: before.displayId })
          }
        }
      } finally {
        if (maximized) await win.maximize(window.MaximizePresentation.EXIT_IMMERSIVE)
        if (full) await win.maximize(window.MaximizePresentation.ENTER_IMMERSIVE)
      }
    }
    try {
      if (maximized || full) await win.recover()
      before = win.getWindowProperties()
      await win.resizeAsync(width, height)
      await win.moveWindowToGlobalDisplay(left, top)
      const actual = win.getWindowProperties().windowRect
      if (actual.width !== width || actual.height !== height) throw new Error('Window size constrained')
      this.restore = restore
    } catch (_) {
      try {
        await restore()
      } catch (_) {
        // Preserve the original span failure even if the display disappeared during rollback.
      }
      throw new Error('Cannot span displays')
    }
  }
}

export function findDesktop(id: string): DesktopWindow | undefined {
  return children.get(id)
}

export class DesktopWindow {
  private child?: window.Window
  private handler?: ControllerHandler
  private id: string = 'AnyTermDesktop' + (++serial).toString()
  private timer: number = -1

  constructor(handler: ControllerHandler) {
    this.handler = handler
  }

  attach(controller: webview.WebviewController): void {
    clearTimeout(this.timer)
    this.handler?.setWebController(controller)
    this.handler = undefined
  }

  close(): void {
    clearTimeout(this.timer)
    children.delete(this.id)
    // ArkWeb requires a response even if the system refused to create a window.
    this.handler?.setWebController(null)
    this.handler = undefined
    const child = this.child
    this.child = undefined
    if (child) child.destroyWindow().catch(() => {})
  }

  async open(stage: window.WindowStage, mini: boolean): Promise<void> {
    children.set(this.id, this)
    this.timer = setTimeout(() => this.close(), 6000)
    try {
      const child = await stage.createSubWindowWithOptions(this.id, {
        title: 'AnyTerm', decorEnabled: true, isModal: false
      })
      this.child = child
      if (!this.handler) {
        this.close()
        return
      }
      child.on('windowEvent', (event: window.WindowEventType) => {
        if (event === window.WindowEventType.WINDOW_DESTROYED) {
          this.child = undefined
          this.close()
        }
      })
      const parent = stage.getMainWindowSync()
      const bounds = parent.getWindowProperties().windowRect
      const scale = mini ? 0.5 : 0.9
      if (deviceInfo.deviceType === 'tablet') {
        // Tablet child windows default to the display origin, underneath the status bar.
        const system = parent.getWindowAvoidArea(window.AvoidAreaType.TYPE_SYSTEM)
        const indicator = parent.getWindowAvoidArea(window.AvoidAreaType.TYPE_NAVIGATION_INDICATOR)
        const top = system.topRect.height
        const bottom = Math.max(system.bottomRect.height, indicator.bottomRect.height)
        const available = bounds.height - top - bottom
        const width = Math.round(bounds.width * scale)
        const height = Math.round(available * scale)
        await child.resize(width, height)
        await child.moveWindowTo(bounds.left + Math.round((bounds.width - width) / 2),
          bounds.top + top + Math.round((available - height) / 2))
      } else {
        await child.resize(Math.round(bounds.width * scale), Math.round(bounds.height * scale))
      }
      const storage = new LocalStorage()
      storage.setOrCreate('desktopId', this.id)
      await child.loadContent('pages/Desktop', storage)
      await child.showWindow()
    } catch (_) {
      this.close()
    }
  }
}

export function registerDesktops(stage: window.WindowStage): void {
  const open = (event: OnWindowNewEvent): void => {
    if (!event.isUserTrigger || (event.targetUrl !== 'about:blank#anyterm-mini' &&
        event.targetUrl !== 'about:blank#anyterm-window')) {
      event.handler.setWebController(null)
      return
    }
    new DesktopWindow(event.handler).open(stage, event.targetUrl.endsWith('-mini'))
  }
  AppStorage.setOrCreate<Record<string, (event: OnWindowNewEvent) => void>>('anytermDesktop', { open: open })
}

export function closeDesktops(): void {
  AppStorage.delete('anytermDesktop')
  children.forEach((child: DesktopWindow) => child.close())
}
