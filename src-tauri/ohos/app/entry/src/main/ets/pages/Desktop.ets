import { webview } from '@kit.ArkWeb'
import { findDesktop } from '../entryability/DesktopWindows'

// A blank, same-origin child hosts the existing canvas. No second IPC bridge.
@Entry
@Component
struct Desktop {
  private desktopId: string = ''
  private controller: webview.WebviewController = new webview.WebviewController()

  aboutToAppear(): void {
    this.desktopId = this.getUIContext().getSharedLocalStorage()?.get<string>('desktopId') ?? ''
    findDesktop(this.desktopId)?.attach(this.controller)
  }

  build() {
    Column() {
      Web({ src: '', controller: this.controller })
        .javaScriptAccess(true)
        .fileAccess(false)
        .onLoadIntercept((event: OnLoadInterceptEvent) =>
        event.data.isMainFrame() && !event.data.getRequestUrl().startsWith('about:blank'))
        .onWindowExit(() => findDesktop(this.desktopId)?.close())
        .width('100%')
        .height('100%')
    }
    .width('100%')
    .height('100%')
  }
}
