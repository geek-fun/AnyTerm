import { HostBridge } from '../entryability/HostService'
import { DefaultXComponent } from '@ohos-rs/ability'
import { fileUri } from '@kit.CoreFileKit'
import { unifiedDataChannel, uniformDataStruct } from '@kit.ArkData'

@Entry
@Component
struct Index {
  private moduleName: string = AppStorage.get<string>('moduleName') ?? ''
  private ready: boolean = AppStorage.has('anytermBridge')

  aboutToAppear(): void {
    const handle = (event: DragEvent, phase: string): void => this.drag(event, phase)
    AppStorage.setOrCreate<Record<string, (e: DragEvent, phase: string) => void>>('anytermFiles', { drag: handle })
  }

  aboutToDisappear(): void {
    AppStorage.delete('anytermFiles')
  }

  private drag(event: DragEvent, action: string): void {
    const bridge = AppStorage.get<HostBridge>('anytermBridge')
    if (!bridge) return
    const paths: string[] = []
    try {
      if (action === 'drop') {
        const records = event.getData().getRecords()
        if (records.length > 128) throw new Error('Too many files')
        for (const record of records) {
          const value = record.getValue() as uniformDataStruct.FileUri
          const uri = value?.uniformDataType === 'general.file-uri' ? value.oriUri :
            (record as unifiedDataChannel.File).uri
          if (!uri || !uri.startsWith('file://docs/')) throw new Error('Expected a document grant')
          const path = new fileUri.FileUri(uri).path
          if (!path.startsWith('/storage/Users/') || path.split('/').includes('..')) {
            throw new Error('Expected a public document')
          }
          paths.push(path)
        }
      }
      bridge.onFileDrag(event.getWindowX(), event.getWindowY(), action, paths)
    } catch (_) {
      bridge.onFileDrag(0, 0, 'leave', [])
    }
  }

  onBackPress(): boolean {
    return AppStorage.get<HostBridge>('anytermBridge')?.handleBack() ?? false
  }

  build() {
    Column() {
      if (this.ready) {
        DefaultXComponent({ moduleName: this.moduleName })
      } else {
        Text($r('app.string.startup_failed'))
          .padding(24)
          .textAlign(TextAlign.Center)
      }
    }
    .width('100%')
    .height('100%')
    .justifyContent(FlexAlign.Center)
  }
}
