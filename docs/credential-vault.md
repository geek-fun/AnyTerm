# Vault setup and recovery

You can set up a vault, choose a master password and use a Recovery Key without an account or subscription. AnyTerm currently stores vault data on this device. A Recovery Key can unlock an existing vault. It cannot restore missing data.

## Choose how to unlock this device

| Mode | When AnyTerm starts | After a screen lock or five minutes without credential use |
| --- | --- | --- |
| Standard | The system keychain unlocks the vault. Your operating system may ask you to authorize access. | The vault stays open by default. You can enable auto-lock in Settings. |
| Hardened | Enter your master password. | The vault locks automatically. Enter your master password to unlock it. |

Every new vault has a master password. Standard mode tries the system keychain once at startup. If automatic unlock fails, open **Settings → Credential vault** to retry or enter your master password. Once the vault locks during use, enter your master password to unlock it. Credential requests from connections, the Assistant and MCP cannot trigger an automatic unlock.

- To choose your own, enter and confirm a password of at least 12 characters and at most 1,024 UTF-8 bytes.
- To have AnyTerm generate one, leave the field blank and choose **Generate master password**. Save it in a password manager or write it down, including the hyphens. AnyTerm shows it only during setup. Confirm that you saved it and choose **Create vault**. Copying alone does not confirm that you saved it.

If you go back before creation, AnyTerm discards that password. Generating again gives you a different one. A failed creation attempt keeps the same password on screen for a retry. The Recovery Key in the next step is a separate file.

Open **Settings → Credential vault** to see the active mode, current lock state, master password status and auto-lock policy. Use **Change mode** to review a new choice. When moving to Hardened mode, confirm your existing password or create one. Switching to Standard mode keeps your password as a fallback and turns off auto-lock. You can turn it back on.

## Keep the Recovery Key safe

After setup, choose **Download Recovery Key** and store the resulting `.txt` file somewhere private, separate from your vault. You can also do this later while the vault is unlocked. Anyone with this file and the matching encrypted data can recover the credentials.

| Recovery Key status | What it means |
| --- | --- |
| Not downloaded | The vault has no Recovery Key. Download one while you still have access. |
| Downloaded | AnyTerm saved the current key on this device at the displayed time. It does not track subsequent moves or deletions. |
| Configured | The vault has a Recovery Key, but this device has no download record. Use **Verify file** to check your copy. |

**Verify file** checks whether the selected file matches the current vault. It leaves your password, mode and key unchanged. AnyTerm cannot download a second copy of the same key. If you lose the file while you still have access, choose **Replace key**. The new file must save successfully before the previous key is replaced. After replacement, the old key can no longer unlock this vault.

## Recover access on the same device

If the vault is locked, open **Settings → Credential vault → Use Recovery Key**. Set a new master password, confirm it and select the matching `.txt` file. Recovery puts this device in Hardened mode. You can switch back later.

This operation requires the existing encrypted vault and its metadata. The key alone contains no credentials. If all unlock methods and the Recovery Key are lost, signing in to an account cannot recover the vault.

## Local storage

AnyTerm manages these files together in its application data directory.

| File | Purpose |
| --- | --- |
| `anyterm.db` | SQLite workspace records, host settings and references to saved credentials |
| `vault.snap` | Encrypted Stronghold snapshot containing the saved secrets |
| `vault.meta.json` | Vault identity, protected key material for the available unlock methods and state for recovering interrupted changes |

AnyTerm reads the metadata before it can unlock the snapshot. Keep both vault files
private and together. The separate `vault.lock` guards against simultaneous writers.
None of these files needs manual editing.

## Moving to another device

**Export hosts** on Home writes connection settings to a JSON file. The file excludes saved passwords, private key material and OTP seeds. Importing it on another device requires you to provide credentials there. AnyTerm currently provides no cloud sync or vault backup. Keep access to your original credentials before replacing a device or removing its data.

## Compatibility

Existing vaults retain their unlock method. If an older Standard vault shows **Master password · Not set**, choose **Set master password** in Settings. Changing the mode, setting a master password or creating a Recovery Key upgrades older vault metadata and the encrypted snapshot. Use a version of AnyTerm with vault recovery support after the upgrade.

The versioned vault header keeps a stable vault ID and an optional copy of the vault key wrapped with the Recovery Key. Device unlock settings, the master password slot, auto-lock preferences and the download record stay outside this header. Changing the unlock mode or master password keeps the vault identity intact.
