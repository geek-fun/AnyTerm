import { deviceInfo } from '@kit.BasicServicesKit'
import { hilog } from '@kit.PerformanceAnalysisKit'
import { AbilityConstant, ConfigurationConstant, Want } from '@kit.AbilityKit'
import { window } from '@kit.ArkUI'
import { NativeAbility } from '@ohos-rs/ability'
import { closeDesktops, DesktopPresentation, registerDesktops } from './DesktopWindows'
import { HostBridge, service } from './HostService'

export default class EntryAbility extends NativeAbility {
  public moduleName: string = 'anyterm_lib'
  public defaultPage: boolean = false
  public mode: 'xcomponent' | 'webview' = 'webview'
  private initialized: Promise<void> = Promise.resolve()
  private startupFailed: boolean = false
  private bridge?: HostBridge
  private mainWindow?: window.Window
  private readonly updateTheme = (dark: boolean): void => {
    try {
      this.mainWindow?.setDecorButtonStyle({
        colorMode: dark ? ConfigurationConstant.ColorMode.COLOR_MODE_DARK : ConfigurationConstant.ColorMode.COLOR_MODE_LIGHT
      })
    } catch {
      hilog.warn(0, 'AnyTerm', 'Using the default window button colors')
    }
  }
  private readonly updateButtons = (rect: window.TitleButtonRect): void => {
    // A hidden button group can still report the previous window width as its right offset.
    if (rect.width <= 0 || rect.height <= 0) {
      this.bridge?.setTitleButtonArea(0, 0)
      return
    }
    this.bridge?.setTitleButtonArea(Math.ceil(rect.width + rect.right), Math.ceil(rect.height + rect.top))
  }

  onCreate(want: Want, launchParam: AbilityConstant.LaunchParam): Promise<void> {
    this.initialized = super.onCreate(want, launchParam).catch(() => {
      this.startupFailed = true
    })
    return this.initialized
  }

  async onWindowStageCreate(stage: window.WindowStage): Promise<void> {
    await this.initialized
    try {
      if (this.startupFailed) throw new Error('Native initialization failed')
      await stage.getMainWindowSync().setWindowLayoutFullScreen(false)
      await super.onWindowStageCreate(stage)
      const libraryName = `lib${this.moduleName}.so`
      const library: ESObject = await import(libraryName)
      this.bridge = (library.default ?? library) as HostBridge
      const presentation = new DesktopPresentation(stage)
      this.bridge.setServiceCallback((request: string): Promise<string> => service(this.context, request, presentation))
      AppStorage.setOrCreate<HostBridge>('anytermBridge', this.bridge)
    } catch (_) {
      this.detachBridge()
    }
    try {
      registerDesktops(stage)
      await stage.loadContent('pages/Index')
    } catch (_) {
      this.detachBridge()
      throw new Error('Cannot load the AnyTerm workspace')
    }
    if (deviceInfo.deviceType === 'pc' || deviceInfo.deviceType === '2in1') this.configureWindow(stage)
  }

  private configureWindow(stage: window.WindowStage): void {
    try {
      const win = stage.getMainWindowSync()
      if (!this.bridge) return
      this.mainWindow = win
      win.on('windowTitleButtonRectChange', this.updateButtons)
      this.bridge.setTitleThemeCallback(this.updateTheme)
      win.setWindowDecorHeight(40)
      this.updateButtons(win.getTitleButtonRect())
      win.setWindowDecorVisible(false)
    } catch {
      this.stopTrackingButtons()
      this.bridge?.setTitleButtonArea?.(0, 0)
      hilog.warn(0, 'AnyTerm', 'Using the system window title bar')
    }
  }

  private stopTrackingButtons(): void {
    this.bridge?.setTitleThemeCallback?.(null)
    try {
      this.mainWindow?.off('windowTitleButtonRectChange', this.updateButtons)
    } catch {
      hilog.debug(0, 'AnyTerm', 'Window already closed')
    }
    this.mainWindow = undefined
  }

  onNewWant(want: Want): void {
    if (want.uri?.startsWith('anyterm://auth')) this.bridge?.onAccountLink(want.uri)
  }

  onBackground(): void {
    this.bridge?.onBackground()
  }

  onForeground(): void {
    this.bridge?.onForeground()
  }

  onWindowStageDestroy(): void {
    this.detachBridge()
  }

  private detachBridge(): void {
    this.stopTrackingButtons()
    this.bridge?.setTitleButtonArea(0, 0)
    closeDesktops()
    this.bridge?.setServiceCallback(null)
    AppStorage.delete('anytermBridge')
    this.bridge = undefined
  }
}
