'use strict'

let driveStatus = {},
  driveFolders = null
const driveCmd = (op, data = {}) => send('drive', { op, ...data })

function drivePane() {
  const d = db.drive,
    folder = d.folder
  const { busy, message, error } = driveStatus
  const missing = folder && driveFolders && !driveFolders.some((f) => f.id === folder.id)
  const stage = busy
    ? '处理中'
    : missing
      ? '目录不可用'
      : d.enabled
        ? '自动同步已开启'
        : folder
          ? '同步已暂停'
          : '未开启'
  const count = Object.values(d.files).flat().length
  let body = `<section class="driveBanner">
    <div class="driveLogo">${ico('onedrive', 44)}</div>
    <div><small>ONEDRIVE　/　${stage}</small><h3>OneDrive 文件夹</h3>
    <p>由本机 OneDrive 客户端在不同电脑间同步</p></div>
    ${folder ? '<div class="driveCount"><strong>' + count + '</strong> 份备份</div>' : ''}</section>`
  if (busy) {
    body += `<div class="driveBusy" role="status"><div class="loadTrack"></div><b>${esc(message)}</b>
    <div class="actions">${btn('driveCancel', '', '取消')}</div></div>`
  } else {
    if (message && (error || !folder))
      body += `<p role="status" class="${error ? 'syncError' : 'prefBottom'}">${esc(message)}</p>`
    if (!folder) {
      body += `<div class="driveForm"><div class="driveHead"><b>选择同步位置</b>${btn('driveDetect', 'scan', '重新检测')}</div>`
      if (driveFolders === null) body += '<p>正在检测本机 OneDrive…</p>'
      else if (!driveFolders.length)
        body +=
          '<p>未检测到可用目录。请先在 Windows 中登录 OneDrive 客户端并完成文件夹设置，再点击「重新检测」。</p>'
      else {
        body +=
          '<p>开启后，GameVault 会将已有和新增的记录与备份写入所选目录。请在其他电脑上登录相同的 OneDrive 账号。</p>'
        for (const f of driveFolders)
          body += `<div class="drivePath"><div><b>${esc(f.label)}</b><code>${esc(f.path)}</code></div>${btn('driveEnable', 'onedrive', '开启并同步', '', 'primary', f.id)}</div>`
      }
      body += '</div>'
    } else {
      body += `<div class="drivePath"><div><b>${esc(folder.label)}</b><code>${esc(folder.path)}</code></div>${missing ? btn('driveDetect', 'scan', '重新检测') : btn('driveOpen', 'folder', '打开目录')}</div>`
      if (missing)
        body +=
          '<p class="syncError">原目录或账号不可用，已停止写入。请检查 OneDrive，换号或迁移后请解除关联再选择。</p>'
      else
        body += `<div class="syncStatus"><div><b>${d.synced ? '本机目录更新于　' + date(d.synced) : '尚未更新本机目录'}</b>
        <p>${d.enabled ? '启动时、数据变化后和每 5 分钟自动更新。' : '暂停期间 GameVault 不再读写该目录。'}</p></div>
        ${d.enabled ? btn('driveSync', 'scan', '立即同步', '', 'primary') : btn('driveEnable', 'onedrive', '继续同步', '', 'primary', folder.id)}</div>`
      if (d.skipped)
        body += `<p class="syncError">跳过 ${d.skipped} 项。${esc(d.upload_error || '请检查同平台重名游戏、备份文件和大小限制。')}</p>`
      body += `<div class="accountFoot">${d.enabled ? btn('drivePause', 'pause', '暂停同步') : ''}<div class="space"></div>${btn('driveDisconnect', '', '解除关联', '', 'danger')}</div>`
    }
  }
  body += `<div class="prefBottom">切换设备前，请在 OneDrive 客户端确认文件已同步。</div>
    <h4 class="panelLabel">同步范围</h4><div class="prefGroup">
    ${prefRow('lib', '收藏、助手笔记与游玩记录', '按游戏合并记录，保留被替换的本机笔记旧稿。进程名、密钥和本机设置不会同步。', '')}
    ${prefRow('save', '存档备份 · 手动恢复', '每份含索引最多 250 MB。先在存档管理中导入，再确认恢复。', '')}</div>`
  if (d.previous.length)
    body += `<details class="driveOld"><summary>本机笔记旧稿　${d.previous.length}</summary>
    ${d.previous.map((n) => `<b>${esc(n.label)}　·　${date(n.at)}</b><textarea readonly>${esc(n.text)}</textarea>`).join('')}
    ${busy ? '' : btn('driveClear', '', '清除旧稿', '', 'danger')}</details>`
  return body
}
function driveArchive(g) {
  const d = db.drive
  if (!d?.folder) return ''
  const list = (d.files[g.id] || []).filter(
    (f) => !g.backups.some((b) => b.cloud_file === f.name && b.source === g.save),
  )
  const busy = driveStatus.busy
  return `<div class="driveShelf"><div class="sectionTitle"><h3>${ico('onedrive', 19)} OneDrive</h3>
    <small>${busy ? esc(driveStatus.message) : !d.enabled ? '同步已暂停' : !g.save ? '关联存档目录后可导入' : list.length ? list.length + ' 份可导入 · 恢复需确认' : '没有待导入的备份'}</small>
    <div class="space"></div>${d.enabled && !busy ? btn('driveSync', 'scan', '同步') : btn('driveSettings', 'gear', '云同步')}</div>
    ${list.map((f) => `<div class="driveItem"><span>${date(f.stamp / 1000)}</span><code>${bytesLabel(f.size)}</code><div class="space"></div>${!busy && g.save && d.enabled ? btn('driveDownload', 'download', '导入为本地备份', '', '', f.name) : ''}</div>`).join('')}</div>`
}
function refreshDrive() {
  if (mini) return
  if (modal === 'settings' && preferenceSection === 'drive' && $('.prefShell')) settings('drive')
  const shelf = $('#driveSnapshots')
  if (shelf && game(selected)) shelf.innerHTML = driveArchive(game(selected))
}
window.driveReport = (r) => {
  if (r.folders) {
    driveFolders = r.folders
    if (!driveStatus.busy && !driveStatus.error) driveStatus = {}
    refreshDrive()
    return
  }
  driveStatus = r
  if (!r.busy && (r.error || r.message.includes('导入到'))) toast(r.message)
  refreshDrive()
}
function driveAction(action, val) {
  if (!action.startsWith('drive')) return false
  switch (action) {
    case 'driveSettings':
      settings('drive')
      break
    case 'driveEnable':
      driveCmd('enable', { folder: val })
      break
    case 'driveDetect':
      driveCmd('detect')
      break
    case 'driveOpen':
      driveCmd('open')
      break
    case 'driveDownload':
      driveCmd('download', { id: selected, name: val })
      break
    case 'driveDisconnect':
      askPanel(
        '解除同步目录关联',
        'GameVault 将停止读写此目录。本机与 OneDrive 中的文件都会保留，不会退出 Windows 上的 OneDrive 账号。',
        'driveUnlink',
        '解除关联',
        '',
        '',
        'drive',
        true,
      )
      break
    case 'driveClear':
      askPanel(
        '清除本机旧稿',
        '只移除本机保存的笔记旧版本，保留当前笔记。此操作无法撤销。',
        'driveForget',
        '清除旧稿',
        '',
        '',
        'drive',
        true,
      )
      break
    case 'driveUnlink':
    case 'driveForget':
      settings('drive')
      driveCmd(action === 'driveUnlink' ? 'disconnect' : 'forgetNotes')
      if (action === 'driveUnlink') driveCmd('detect')
      break
    case 'driveSync':
    case 'drivePause':
    case 'driveCancel':
      driveCmd(action.slice(5).toLowerCase())
      break
  }
  return true
}
