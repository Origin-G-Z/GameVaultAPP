'use strict'

let driveStatus = {},
  clientDraft = ''
const driveCmd = (op, data = {}) => send('drive', { op, ...data })

function drivePane() {
  const d = db.drive,
    linked = !!d.account
  const { busy, code, message, error } = driveStatus
  const files = Object.values(d.files).flat().length
  const stage = busy
    ? code
      ? '等待授权'
      : '正在连接'
    : linked
      ? d.enabled
        ? '同步已开启'
        : '同步未开启'
      : '未登录'
  let body = `<section class="driveBanner">
    <div class="driveLogo">${ico('onedrive', 44)}</div>
    <div><small>MICROSOFT　/　${stage}</small><h3>OneDrive</h3>
    <p>${linked ? '云端标识　' + esc(d.account.slice(0, 10).toUpperCase()) : '在不同电脑间接续你的游戏进度'}</p></div>
    ${linked ? '<div class="driveCount"><strong>' + files + '</strong> 份云端备份</div>' : ''}</section>`
  if (busy) {
    body += `<div class="driveBusy" role="status"><div class="loadTrack"></div><b>${esc(message)}</b>
      ${code ? `<p>在微软页面输入下方登录码，确认应用名称和权限。请勿分享登录码。</p><code>${esc(code)}</code><p>microsoft.com/devicelogin</p>` : ''}
      <div class="actions">${code ? btn('driveBrowser', 'external', '前往微软登录', '', 'primary') : ''}${btn('driveCancel', '', '取消')}</div></div>`
  } else {
    if (message && (error || !linked))
      body += `<p role="status" class="${error ? 'syncError' : 'prefBottom'}">${esc(message)}</p>`
    if (!linked) {
      body += `<div class="driveForm"><label for="driveId">应用程序（客户端）ID</label>
        <input type="text" id="driveId" value="${esc(clientDraft || d.client || window.driveClient || '')}" placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx" autocomplete="off" spellcheck="false" maxlength="36">
        <p>使用 GameVault 的公开应用 ID，同步设备需填写同一个 ID。请勿输入密码或密钥。</p>
        <div class="actions">${btn('driveLogin', 'right', '登录微软账号', '', 'primary')}<small>登录后再确认是否同步</small></div>
        <details class="driveHelp"><summary>在哪里获取应用 ID？</summary>
        <p>优先使用发布者提供的 GameVault 应用 ID。自行注册时，在 Microsoft Entra 的「应用注册」中开启公共客户端流，添加 Microsoft Graph 委托权限 Files.ReadWrite.AppFolder 和 offline_access，再复制概述中的应用程序 ID。</p>
        </details></div>`
    } else {
      body += `<div class="syncStatus"><div><b>${d.synced ? '上次同步　' + date(d.synced) : '尚未同步'}</b>
        <p>${d.enabled ? '启动时、数据变化后和每 5 分钟自动同步。' : '开启后将把本机已有的数据和备份同步到当前账号。'}</p></div>
        ${d.enabled ? btn('driveSync', 'scan', '立即同步', '', 'primary') : btn('driveEnable', 'onedrive', '开启并同步', '', 'primary')}</div>`
      if (d.skipped)
        body += `<p class="syncError">跳过 ${d.skipped} 项。${esc(d.upload_error || '请检查同平台重名游戏、备份文件和大小限制。')}</p>`
      body += `<div class="accountFoot">${d.enabled ? btn('drivePause', 'pause', '暂停同步') : ''}<div class="space"></div>${btn('driveDisconnect', '', '断开账号', '', 'danger')}</div>`
    }
  }
  body += `<h4 class="panelLabel">同步范围</h4><div class="prefGroup">
    ${prefRow('lib', '收藏、助手笔记与游玩记录', '按游戏合并，笔记保留被替换的本机旧稿。仅传输游玩时间和时长，不上传进程路径。', '')}
    ${prefRow('save', '存档备份 · 手动恢复', '上传已有和新增的备份，每份含索引最多 250 MB。在存档管理中下载，再确认恢复。', '')}</div>
    <div class="prefBottom">仅读写 OneDrive 应用文件夹。不会同步 Steam 密钥、截图或本机设置。</div>`
  if (d.previous.length)
    body += `<details class="driveOld"><summary>本机笔记旧稿　${d.previous.length}</summary>
    ${d.previous.map((n) => `<b>${esc(n.label)}　·　${date(n.at)}</b><textarea readonly>${esc(n.text)}</textarea>`).join('')}
    ${busy ? '' : btn('driveClear', '', '清除旧稿', '', 'danger')}</details>`
  return body
}
function driveArchive(g) {
  const d = db.drive
  if (!d?.account) return ''
  const list = (d.files[g.id] || []).filter(
    (f) => !g.backups.some((b) => b.cloud_file === f.name && b.source === g.save),
  )
  const busy = driveStatus.busy
  return `<div class="driveShelf"><div class="sectionTitle"><h3>${ico('onedrive', 19)} OneDrive</h3>
    <small>${busy ? esc(driveStatus.message) : !d.enabled ? '同步已暂停' : !g.save ? '关联存档目录后可下载' : list.length ? list.length + ' 份可下载 · 下载后需手动恢复' : '没有待下载的备份'}</small>
    <div class="space"></div>${d.enabled && !busy ? btn('driveSync', 'scan', '同步') : btn('driveSettings', 'gear', '云同步')}</div>
    ${list.map((f) => `<div class="driveItem"><span>${date(f.stamp / 1000)}</span><code>${bytesLabel(f.size)}</code><div class="space"></div>${!busy && g.save && d.enabled ? btn('driveDownload', 'download', '下载为本地备份', '', '', f.name) : ''}</div>`).join('')}</div>`
}
function refreshDrive() {
  if (mini) return
  if (modal === 'settings' && preferenceSection === 'drive' && $('.prefShell')) settings('drive')
  const shelf = $('#driveSnapshots')
  if (shelf && game(selected)) shelf.innerHTML = driveArchive(game(selected))
}
window.driveReport = (r) => {
  driveStatus = r
  if (!r.busy && (r.error || r.message.includes('下载到'))) toast(r.message)
  refreshDrive()
}
function driveAction(action, val) {
  if (!action.startsWith('drive')) return false
  switch (action) {
    case 'driveSettings':
      settings('drive')
      break
    case 'driveLogin': {
      clientDraft = $('#driveId').value.trim()
      if (!/^[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}$/i.test(clientDraft)) {
        toast('请填写 36 位应用程序 ID')
        $('#driveId').focus()
        break
      }
      driveCmd('login', { client: clientDraft })
      break
    }
    case 'driveBrowser':
      send('driveBrowser')
      break
    case 'driveDownload':
      driveCmd('download', { id: selected, name: val })
      break
    case 'driveDisconnect':
      askPanel(
        '断开 OneDrive',
        '将移除本机登录凭据并停止同步。已同步的数据会保留在本机和 OneDrive 中。',
        'driveUnlink',
        '断开账号',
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
      break
    case 'driveSync':
    case 'drivePause':
    case 'driveEnable':
    case 'driveCancel':
      driveCmd(action.slice(5).toLowerCase())
      break
  }
  return true
}
