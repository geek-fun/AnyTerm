import { abilityAccessCtrl, common } from '@kit.AbilityKit'
import { fileUri, picker } from '@kit.CoreFileKit'
import { DesktopPresentation, displayLayout } from './DesktopWindows'
import { notificationManager } from '@kit.NotificationKit'
import { deviceInfo, pasteboard } from '@kit.BasicServicesKit'
import { AssetOperation, vaultAsset } from './VaultAsset'

export interface HostBridge {
  setServiceCallback(callback: ((request: string) => Promise<string>) | null): void
  setTitleButtonArea(width: number, height: number): void
  setTitleThemeCallback(callback: ((dark: boolean) => void) | null): void
  handleBack(): boolean
  onAccountLink(value: string): void
  onBackground(): void
  onForeground(): void
  onFileDrag(x: number, y: number, action: string, paths: string[]): void
}

interface Operation {
  action: string
  operation?: AssetOperation
  name?: string
  value?: string
  suffixes?: string[]
  multiple?: boolean
}

async function pick(context: common.UIAbilityContext, op: Operation): Promise<string> {
  const dialog = new picker.DocumentViewPicker(context)
  let uris: string[] = []
  if (op.action === 'save') {
    const options = new picker.DocumentSaveOptions()
    // Leave no empty file when a transfer fails before the staged write.
    if (deviceInfo.sdkApiVersion >= 23) {
      if (canIUse('SystemCapability.FileManagement.UserFileService.FolderSelection')) {
        options.autoCreateEmptyFile = false
      }
    }
    options.newFileNames = [op.name ?? 'download']
    uris = await dialog.save(options)
  } else {
    const options = new picker.DocumentSelectOptions()
    if (op.action === 'folder') {
      if (!canIUse('SystemCapability.FileManagement.UserFileService.FolderSelection')) {
        throw new Error('Folder selection unavailable')
      }
      options.selectMode = picker.DocumentSelectMode.FOLDER
    }
    options.maxSelectNumber = op.multiple ? 100 : 1
    if (op.suffixes?.length) options.fileSuffixFilters = op.suffixes
    uris = await dialog.select(options)
  }
  return JSON.stringify(uris.map((uri: string) => new fileUri.FileUri(uri).path))
}

let notificationId = Date.now() % 0x7fffffff

export async function service(context: common.UIAbilityContext, request: string, presentation: DesktopPresentation): Promise<string> {
  try {
    const op = JSON.parse(request) as Operation
    switch (op.action) {
      case 'displays':
        return JSON.stringify(await displayLayout())
      case 'presentation':
        return await presentation.change(op.value ?? 'restore')
      case 'foldersAvailable':
        return canIUse('SystemCapability.FileManagement.UserFileService.FolderSelection') ? 'true' : 'false'
      case 'asset':
        if (!op.operation || !op.name) throw new Error('Missing vault operation')
        return await vaultAsset(op.operation, op.name)
      case 'microphone': {
        const permission = await abilityAccessCtrl.createAtManager().requestPermissionsFromUser(
          context, ['ohos.permission.MICROPHONE'])
        if (permission.authResults[0] !== 0) throw new Error('Microphone permission denied')
        return ''
      }
      case 'folder':
      case 'select':
      case 'save':
        return await pick(context, op)
      case 'copyToken': {
        if (!op.value) throw new Error('Missing token')
        const data = pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, op.value)
        const property = data.getProperty()
        property.shareOption = pasteboard.ShareOption.LOCALDEVICE
        data.setProperty(property)
        await pasteboard.getSystemPasteboard().setData(data)
        return ''
      }
      case 'copy':
        await pasteboard.getSystemPasteboard().setData(
          pasteboard.createData(pasteboard.MIMETYPE_TEXT_PLAIN, op.value ?? ''))
        return ''
      case 'link':
        if (!op.value) throw new Error('Missing URL')
        await context.openLink(op.value)
        return ''
      case 'notifications':
        await notificationManager.requestEnableNotification(context)
        return ''
      case 'notify':
        notificationId = notificationId % 0x7fffffff + 1
        await notificationManager.publish({
          id: notificationId,
          content: {
            notificationContentType: notificationManager.ContentType.NOTIFICATION_CONTENT_BASIC_TEXT,
            normal: { title: 'AnyTerm', text: op.value ?? '' }
          }
        })
        return ''
      default:
        throw new Error('Unsupported host operation')
    }
  } catch (_) {
    // System errors can contain document names or vault data.
    throw new Error('Host service unavailable')
  }
}
