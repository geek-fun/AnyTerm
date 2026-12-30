import { asset } from '@kit.AssetStoreKit'
import { BusinessError } from '@kit.BasicServicesKit'
import { util } from '@kit.ArkTS'

export interface AssetOperation {
  op: string
  secret?: string
}

// A bridge timeout does not cancel an Asset Store write. Keep later clears behind it.
let pending: Promise<void> = Promise.resolve()
export function vaultAsset(operation: AssetOperation, name: string): Promise<string> {
  const task = pending.then(() => accessAsset(operation, name))
  pending = task.then(() => {}, () => {})
  return task
}

// Keep device wrapping keys out of the webview and workspace database.
async function accessAsset(operation: AssetOperation, name: string): Promise<string> {
  const attributes: asset.AssetMap = new Map()
  attributes.set(asset.Tag.ALIAS, new util.TextEncoder().encodeInto(name))
  try {
    if (operation.op === 'read') {
      attributes.set(asset.Tag.RETURN_TYPE, asset.ReturnType.ALL)
      const records = await asset.query(attributes)
      const value = records[0]?.get(asset.Tag.SECRET)
      if (value instanceof Uint8Array) {
        return util.TextDecoder.create('utf-8').decodeToString(value)
      }
      return ''
    }
    if (operation.op === 'clear') {
      await asset.remove(attributes)
    } else if (operation.op === 'write' && operation.secret) {
      attributes.set(asset.Tag.ACCESSIBILITY, asset.Accessibility.DEVICE_UNLOCKED)
      attributes.set(asset.Tag.CONFLICT_RESOLUTION, asset.ConflictResolution.OVERWRITE)
      attributes.set(asset.Tag.SECRET, new util.TextEncoder().encodeInto(operation.secret))
      await asset.add(attributes)
    } else {
      throw new Error('Invalid asset operation')
    }
    return ''
  } catch (error) {
    if ((operation.op === 'read' || operation.op === 'clear') &&
        (error as BusinessError).code === asset.ErrorCode.NOT_FOUND) {
      return ''
    }
    throw new Error('Vault storage unavailable')
  }
}
