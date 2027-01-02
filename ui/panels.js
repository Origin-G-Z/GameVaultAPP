'use strict'

// The hero, its image and its animation timeline stay mounted on favorite changes.
function changedFavorites(before, after) {
  if (!before) return []
  const flags = new Map(before.games.map((g) => [g.id, g.favorite]))
  return after.games.filter((g) => flags.has(g.id) && flags.get(g.id) !== g.favorite)
}
function syncFavorites(changes) {
  if (!changes.length || mini) return
  if (padMode) {
    const g = games()[focusIndex]
    if (g) $('#current').textContent = (cloudOnly(g) ? '未安装 · ' : '') + (g.favorite ? '★  ' : '') + g.name
    return
  }
  const next = new Map(changes.map((g) => [g.id, g.favorite]))
  for (const button of $$('[data-do="favorite"]')) {
    const id = button.dataset.val
    if (!next.has(id) || button.closest('.favPicks')) continue
    const on = next.get(id)
    button.classList.toggle('yes', on)
    button.setAttribute('aria-pressed', String(on))
    const hint = on ? '取消收藏' : '加入收藏'
    button.title = hint
    button.setAttribute('aria-label', hint)
    if (button.closest('.detail,#menu')) {
      const label = button.closest('.detail') ? (on ? '已收藏' : '收藏') : hint
      if (button.lastChild?.nodeType === 3) button.lastChild.textContent = label
      else button.append(label)
    }
  }
  if (tab !== 0) return
  const counter = $('.hero [data-do="filter"][data-val="1"]')
  if (counter) {
    const label = all().filter((g) => g.favorite).length + ' 已收藏'
    counter.lastChild.textContent = label
    counter.setAttribute('aria-label', label)
  }
  if (filter && $('#grid')) {
    const focus = document.activeElement?.closest('.card')
    const index = Number(focus?.dataset.idx || 0)
    grid(true)
    if (focus && !focus.isConnected) {
      const targets = $$('#grid .card,#grid .favPicks button,#grid .empty button')
      targets[Math.min(index, targets.length - 1)]?.focus({ preventScroll: true })
    }
  }
}

const preferenceSections = [
  ['general', 'gear', '常规设置', 'GENERAL'],
  ['steam', 'steam', 'Steam 账号', 'STEAM'],
  ['drive', 'onedrive', '云同步', 'ONEDRIVE'],
  ['controls', 'pad', '快捷操作', 'CONTROLS'],
  ['data', 'folder', '本地数据', 'STORAGE'],
  ['updates', 'download', '软件更新', 'UPDATES'],
]
let preferenceSection = 'general',
  editOrigin = false,
  confirmReturn = ''
const keycaps = (...keys) => keys.map((k) => `<kbd>${esc(k)}</kbd>`).join('')
function prefRow(icon, title, detail, control) {
  return `<div class="prefRow"><div class="prefGlyph">${ico(icon, 20)}</div><div class="prefWords"><b>${title}</b>${detail ? `<p>${detail}</p>` : ''}</div>${control}</div>`
}
function toggleOption(key, label, on) {
  return `<button data-do="${key}" class="prefSwitch" role="switch" aria-label="${label}" aria-checked="${on}" title="${on ? '关闭' : '开启'}${label}"><span>${on ? '已开启' : '已关闭'}</span><i></i></button>`
}
function generalPane() {
  const image = showcaseKey()
  return `<div class="prefScene" style="--pref-art:url(${photoURL(image)});--pref-pos:${photoPos(image)}">
 <div class="kicker"><i></i> 个人空间</div><strong title="${esc(db.player)}">${esc(db.player)}</strong>
 <div>${btn('profile', 'photos', '首页大图')}${btn('paper', 'brush', '游戏库壁纸')}</div></div>
 <h4 class="panelLabel">游戏与助手</h4>
 <div class="prefGroup">
 ${prefRow('clock', '进程与时长记录', '在本机记录游戏进程名和时长。云同步可单独开启。', toggleOption('tracking', '进程与时长记录', db.track))}
 ${prefRow('time', '关闭窗口后继续计时', '开启进程记录后，点 × 收到托盘。右键托盘图标可退出。', toggleOption('background', '后台计时', db.background))}
 ${prefRow('search', '启动时联网搜索攻略', '按游戏名查询游民星空和哔哩哔哩，在助手中查看。', toggleOption('autoGuides', '启动时联网搜索攻略', db.auto_guides))}
 </div>
 <div class="prefBottom">${ico('check', 15)} 开关更改后自动保存</div>`
}
function controlsPane() {
  const list = [
    ['随行助手', window.hotkeyFailed ? '快捷键已占用' : keycaps('Ctrl', 'Shift', 'G')],
    ['保存助手笔记', keycaps('Ctrl', 'S')],
    ['搜索游戏', keycaps('Ctrl', 'F')],
    ['全屏手柄模式', keycaps('F11')],
    ['提前揭晓 / 再抽一次', keycaps('Space')],
    ['返回或关闭窗口', keycaps('Esc')],
  ]
  return `<div class="padStrip"><div><div class="kicker"><i></i> XINPUT</div><h3>全屏手柄模式</h3><p>使用方向键或左摇杆选择游戏</p></div>${ico('pad', 104)}</div>
 <div class="padKeys">${[
   ['A', '启动'],
   ['Y', '收藏'],
   ['B', '返回'],
 ]
   .map(([k, name]) => `<span><b>${k}</b>${name}</span>`)
   .join('')}</div>
 <h4 class="panelLabel">键盘快捷键</h4><div class="keyList">${list.map(([name, combo]) => `<div><span>${name}</span><div>${combo}</div></div>`).join('')}</div>`
}
function dataPane() {
  const hidden = db.games.filter((g) => g.hidden)
  const backups = db.games.flatMap((g) => g.backups)
  return `<div class="dataStrip">${vaultDrawing()}<div><h3>本地游戏库</h3><p>${all().length} 款游戏　·　${backups.length} 份备份</p>${btn('root', 'folder', '打开数据目录')}</div></div>
 <div class="prefGroup">${prefRow('scan', '重新扫描', '识别本机已安装的游戏和存档目录，保留已有的关联设置。', btn('scan', 'scan', '扫描'))}</div>
 <div class="prefGroup">${prefRow('save', 'SQLite 游戏库', '启动时检查数据库，自动备份间隔 24 小时。手动备份会更新独立的 library.manual.sqlite3，不含存档文件。', btn('backupLibrary', 'save', '备份数据库'))}</div>
 <div class="prefGroup transferBox"><b>跨设备迁移</b><p>迁移资料、状态、收藏、笔记、游玩记录和存档备份。请妥善保管未加密的迁移文件。新电脑上先扫描游戏，导入后手动恢复存档。</p><div class="actions">${btn('exportLibrary', 'download', '导出迁移文件')}${btn('importLibrary', 'folder', '导入并匹配')}</div><p id="migrationStatus" role="status"></p></div>
 <h4 class="panelLabel">已隐藏的游戏 <small>${hidden.length}</small></h4>
 <div class="hiddenShelf">${hidden.map((g) => `<div>${art(g)}<b title="${esc(g.name)}">${esc(g.name)}</b>${btn('hide', 'time', '恢复', '', '', g.id)}</div>`).join('') || '<p>没有隐藏的游戏。在启动设置里隐藏的游戏可以在此恢复。</p>'}</div>
 <div class="prefBottom">${db.track && db.background ? '关闭主窗口后仍会在托盘监测。退出程序后计时停止。' : '关闭主窗口即退出 GameVault。'}</div>`
}
function accountPane() {
  const a = db.steam,
    linked = !!a.id
  const identity = linked ? esc(a.nickname || 'Steam 玩家') : '连接 Steam'
  const total = db.games.filter((g) => g.in_library).reduce((n, g) => n + (g.steam_minutes || 0), 0)
  const card = `<div class="accountStrip"><div class="accountMark">${ico('steam', 39)}</div>
 <div><small>${linked ? '●　已绑定' : '未绑定'}</small><h3>${identity}</h3><p>${linked ? esc(a.id) + '　·　' + (a.verified ? '网页已验证' : '本机客户端') : '同步你的游戏库和累计时长'}</p></div></div>`
  let body = ''
  if (steamTask) {
    body = `<div class="syncPending"><div class="loadTrack"></div><h3>${steamTask === 'browser' ? '请在浏览器完成 Steam 登录' : '正在同步游戏库…'}</h3>
    <p>关闭窗口后，任务会在后台继续。</p>${btn('cancelSteam', '', '取消')}</div>`
  } else if (!linked) {
    body = `<h4 class="panelLabel">选择绑定方式</h4><div class="prefGroup">
    ${prefRow('lib', '本机 Steam 客户端', '读取当前登录账号的本机缓存，无需密钥。部分未玩过的游戏可能不在缓存中。', btn('bindClient', '', '绑定客户端', '', 'primary'))}
    ${prefRow('steam', 'Steam 网页登录', '在系统浏览器验证身份，验证后匹配本机缓存。无需向 GameVault 提交密码。', btn('bindBrowser', 'right', '网页登录'))}</div>
    <div class="prefBottom">需要同步完整库时，可在绑定后填写个人 Web API Key。${btn('openSteam', '', '打开 Steam')}</div>`
  } else {
    body = `<div class="accountData"><div><small>同步游戏</small><b>${a.count} 款</b></div><div><small>Steam 累计</small><b>${(total / 60).toFixed(1)} 小时</b></div><div><small>来源</small><b>${a.web ? 'Web API' : '本机缓存'}</b></div></div>
   <div class="syncStatus"><div><b>${a.synced ? '上次同步　' + date(a.synced) : '尚无游戏记录'}</b><p>启动时、检测到游戏退出后及每 15 分钟自动同步。</p></div>${btn('steamSync', 'scan', '立即同步', '', 'primary')}</div>
   <details class="apiSettings" ${!a.count || steamError ? 'open' : ''}><summary>${a.web ? '更换 Web API Key' : '同步完整游戏库 · 可选'}</summary>
   <p>使用个人 Web API Key 同步该账号可见的游戏和时长。验证通过后由 Windows 加密保存在本机，解除绑定时移除。</p>
   <input type="password" id="steamKey" maxlength="32" autocomplete="off" spellcheck="false" placeholder="32 位 Steam Web API Key">
   <div class="actions">${btn('keySync', 'check', '验证并同步', '', 'primary')}${btn('steamKeyPage', '', 'Steam 密钥页面 ↗')}</div></details>
   <div class="accountFoot">${btn('showSteam', 'lib', '查看同步游戏')}<div class="space"></div>${btn('unlink', '', '解除绑定', '', 'danger')}</div>`
  }
  return card + body + (steamError ? `<p class="syncError" role="alert">${esc(steamError)}</p>` : '')
}
function steamPanel() {
  settings('steam')
}
function settings(route = 'general') {
  const tabRow = preferenceSections.find((x) => x[0] === route) || preferenceSections[0]
  const existing = $('.prefShell')
  const previous = preferenceSection
  preferenceSection = route
  modal = route === 'steam' ? 'steam' : 'settings'
  if (!existing) {
    dialog(
      '设置',
      `<div class="prefRail"><div class="prefBrand">${logo()}<b>设置</b></div>
   <div class="prefMenu" role="group" aria-label="设置分类">${preferenceSections.map(([key, k, name]) => btn('prefPage', k, name, '', '', key)).join('')}</div>
   ${btn('quit', 'close', '退出 GameVault', '完全退出并停止后台计时', 'quitApp')}
   <div class="prefVersion">GAMEVAULT <span>V${esc(updateStatus.current)}</span></div></div>
   <div class="prefPane"><div class="prefHeading"><h3></h3><small></small></div>
   <div class="prefScroll"></div></div>`,
      'prefShell',
    )
  }
  const area = $('.prefScroll')
  const same = !!existing && route === previous
  const pos = same ? area.scrollTop : 0
  for (const b of $$('.prefMenu button')) {
    b.classList.toggle('current', b.dataset.val === route)
    b.setAttribute('aria-pressed', String(b.dataset.val === route))
  }
  $('.prefHeading h3').textContent = tabRow[2]
  $('.prefHeading small').textContent = tabRow[3]
  area.innerHTML = {
    general: generalPane,
    steam: accountPane,
    drive: drivePane,
    controls: controlsPane,
    data: dataPane,
    updates: updatesPane,
  }[route]()
  area.scrollTop = pos
  if (route === 'drive' && !same) driveCmd('detect')
  if (route === 'updates') dismissUpdate()
  markUpdate()
  if (!same) {
    const dir =
      preferenceSections.indexOf(tabRow) > preferenceSections.findIndex((s) => s[0] === previous) ? 1 : -1
    animateIn(
      area,
      [
        { opacity: 0, transform: 'translateY(' + dir * 10 + 'px)' },
        { opacity: 1, transform: 'none' },
      ],
      285,
    )
  }
}
function patchSettings() {
  if (!$('.prefShell')) return
  if (preferenceSection === 'general') {
    for (const b of $$('.prefSwitch')) {
      const on = { tracking: db.track, background: db.background, autoGuides: db.auto_guides }[b.dataset.do]
      b.setAttribute('aria-checked', String(on))
      b.title = (on ? '关闭' : '开启') + b.getAttribute('aria-label')
      b.querySelector('span').textContent = on ? '已开启' : '已关闭'
    }
  } else if (preferenceSection === 'data') settings('data')
  else if (preferenceSection === 'updates') {
    const group = $('#updateOptions')
    if (group) group.innerHTML = updateOptions()
  }
}

function edit() {
  const g = game(selected)
  if (modal !== 'edit') editOrigin = modal === 'details'
  modal = 'edit'
  dialog(
    '启动设置',
    `<div class="launchArt" style="--launch-art:url(${backdrop(g)})">
 <div class="kicker"><i></i>${esc(g.platform.toUpperCase())}　/　LAUNCH</div><h3>${esc(g.name)}</h3></div>
 <div class="launchForm">
 <div class="formField"><label for="name">游戏名称</label><input id="name" maxlength="100" value="${esc(g.name)}"></div>
 <div class="formField"><label for="args">启动参数</label><input id="args" maxlength="2000" spellcheck="false" placeholder="例如 -windowed -novid" value="${esc(g.args)}"></div>
 <p>${g.platform === 'Steam' ? '由 Steam 客户端启动，部分游戏可能忽略外部参数。' : esc(g.exe)}</p>
 <div class="processBox"><div><b>${ico('clock', 16)}计时进程</b>${g.watch ? btn('resetWatch', '', '重置') : ''}${btn('watch', 'folder', '指定 EXE')}</div>
 <p>${esc(g.watch || (g.platform === '本地' ? '仅匹配启动文件' : '自动匹配游戏安装目录内的程序，排除常见启动器。'))}</p></div>
 <div class="launchFoot">${btn('hide', '', '从库中隐藏', '保留游戏和本地文件', 'danger', g.id)}<div class="space"></div>${btn('backPanel', '', '取消')}${btn('saveEdit', 'check', '保存设置', '', 'primary')}</div></div>`,
    'launchPanel',
  )
}
function askPanel(title, copy, action, label, val = '', extra = '', back = '', danger = false) {
  confirmReturn = back
  modal = 'confirm'
  dialog(
    title,
    `<div class="askInfo"><div class="warnMark">${ico(danger ? 'close' : 'time', 24)}</div><div><p>${copy}</p>${extra}</div></div>
 <div class="askFoot">${btn('backPanel', '', '取消')}${btn(action, '', label, '', danger ? 'warnConfirm' : 'primary', val)}</div>`,
    'askPanel' + (danger ? ' caution' : ''),
  )
  $('.askFoot button').focus({ preventScroll: true })
}
function confirmAction(what, val) {
  if (what === 'restore') {
    const g = game(selected)
    const b = g.backups.find((item) => item.stamp === Number(val))
    if (!b) return toast('备份已变化，请重新选择')
    askPanel(
      '恢复存档',
      (b.portable
        ? '请确认迁移备份来源和目标存档目录。'
        : b.downloaded
          ? '请确认此 OneDrive 备份来自可信设备。'
          : '') + '请先退出游戏。恢复前会自动备份当前存档，随后覆盖同名文件，保留其他文件。',
      'doRestore',
      '恢复这份备份',
      val,
      `<div class="askMeta"><b>${esc(g.name)}</b><small>${date(b.stamp / 1000)}　·　${bytesLabel(b.size)}</small><code>${esc(g.save)}</code></div>`,
    )
  } else {
    askPanel(
      '清空本地记录',
      '将清空本机记录与计时，保留 Steam 历史时长和存档。下次同步将更新本设备的云端记录，其他设备的历史不会被清除或重新导入本机。此操作无法撤销。',
      'clearHistory',
      '清空本地记录',
      '',
      `<div class="askMeta"><b>${db.sessions.length} 次游玩　·　${dur(db.sessions.reduce((n, s) => n + s.seconds, 0))}</b></div>`,
      '',
      true,
    )
  }
}
function backPanel() {
  if (modal === 'translate') {
    lensSerial++
    if (game(selected)?.shots?.length) photo(albumIndex)
    else hide()
    return
  }
  if (modal === 'catalog') {
    if (game(selected)) details(selected)
    else hide()
    return
  }
  if (modal === 'profile' && studio?.back) {
    endReview()
    studio = null
    settings('general')
    return
  }
  if (modal === 'edit' && editOrigin && game(selected)) {
    details(selected)
    return
  }
  if (modal === 'confirm' && confirmReturn === 'drive') {
    confirmReturn = ''
    settings('drive')
    return
  }
  if (modal === 'confirm' && confirmReturn === 'steam') {
    confirmReturn = ''
    steamPanel()
    return
  }
  dismissPanel()
}

let updateStatus = { current: '…', phase: 'idle' },
  dismissedVersion = ''
function updateAvailable() {
  return !!updateStatus.release && ['available', 'downloading', 'ready'].includes(updateStatus.phase)
}
function markUpdate() {
  if (mini) return
  for (const node of [$('header [data-do="settings"]'), $('[data-do="prefPage"][data-val="updates"]')]) {
    node?.classList.toggle('updateDot', updateAvailable())
  }
}
function dismissUpdate() {
  dismissedVersion = updateStatus.release?.version || ''
  $('#updateNotice').hidden = true
}
function updateActions() {
  const s = updateStatus,
    release = s.release
  if (s.phase === 'checking') return btn('cancelUpdate', '', '取消')
  if (s.phase === 'downloading') return btn('cancelUpdate', '', '取消下载')
  if (s.resumable)
    return btn('cancelUpdate', '', '丢弃进度') + btn('downloadUpdate', 'download', '继续下载', '', 'primary')
  if (s.phase === 'ready')
    return btn('cancelUpdate', '', '丢弃下载') + btn('restartUpdate', 'check', '安装并重启', '', 'primary')
  const check = btn(
    'checkUpdate',
    'scan',
    s.phase === 'failed' ? '重试' : '检查更新',
    '',
    release ? '' : 'primary',
  )
  return (
    check +
    (release?.compatible
      ? btn('downloadUpdate', 'download', s.error ? '重新下载' : '下载更新', '', 'primary')
      : '')
  )
}
function transferSize(bytes) {
  const n = Number(bytes) || 0
  if (n < 1024) return n + ' B'
  if (n < 1048576) return (n / 1024).toFixed(1) + ' KB'
  return (n / 1048576).toFixed(2) + ' MB'
}
function transferHint(s) {
  if (s.phase === 'checking') return '已等待 ' + (s.elapsed || 0) + ' 秒 · 最多约 16 秒'
  if (s.resumable) return '已保留 ' + transferSize(s.received) + '，退出程序后清除'
  const attempt = s.attempt === 2 ? '已重连一次 · ' : ''
  if (s.idle >= 3)
    return (
      attempt + '已 ' + s.idle + ' 秒未收到数据，' + (s.attempt === 2 ? '超时后可手动重试' : '超时后自动重连')
    )
  if (s.received === s.release?.size && s.received) return '下载完成，正在校验文件…'
  if (s.speed > 0) return attempt + transferSize(s.speed) + '/s'
  if (s.attempt === 2) return '正在重新连接，尝试 2 / 2'
  return s.received ? '正在接收数据…' : '正在连接 GitHub…'
}
function transferLabel(s) {
  return transferSize(s.received) + ' / ' + transferSize(s.release?.size) + ' · ' + (s.percent || 0) + '%'
}
function updateResult() {
  const s = updateStatus,
    r = s.release
  const labels = {
    idle: '尚未检查更新',
    checking: '正在检查更新…',
    available: s.resumable ? '下载中断' : s.error ? '下载失败' : '发现新版本',
    ready: '已校验下载文件',
    downloading: '正在下载更新',
    failed: '检查失败',
    current: '没有可用的新版本',
    empty: '暂未发布正式版本',
  }
  const hint =
    s.phase === 'downloading' || s.phase === 'checking' || s.resumable
      ? transferHint(s)
      : s.phase === 'ready'
        ? s.automatic && db.auto_install
          ? '完全退出且没有游戏计时或同步任务时自动安装。也可以立即重启安装。'
          : '安装将重启 GameVault。原程序会备份到同一目录，游戏数据和设置将保留。'
        : r && !r.compatible
          ? '发布页暂无带校验信息的 x64 独立 EXE，可前往 GitHub 查看。'
          : s.checked
            ? '上次检查　' + date(s.checked)
            : '更新来源　GitHub Releases'
  return `<div class="updateLine"><div><b>${labels[s.phase] || labels.idle} ${r ? ' v' + esc(r.version) : ''}</b><p>${esc(hint)}</p></div><div class="updateButtons">${updateActions()}</div></div>
 ${s.phase === 'downloading' || s.resumable ? '<div class="downloadProgress"><progress aria-label="下载更新" max="100" value="' + s.percent + '"></progress><span>' + esc(transferLabel(s)) + '</span></div>' : ''}
 ${s.error ? '<p class="updateError" role="alert">' + esc(s.error) + '</p>' : ''}
 ${r ? '<div class="releaseNotes"><b>更新说明' + (r.size ? '　·　' + (r.size / 1048576).toFixed(1) + ' MB' : '') + '</b><p>' + esc(r.notes || '发布者未填写更新说明。') + '</p></div>' : ''}`
}
function updateOptions() {
  return (
    prefRow(
      'download',
      '自动检查更新',
      '启动时和运行期间每 6 小时检查正式版。',
      toggleOption('autoUpdate', '自动检查更新', db.auto_update),
    ) +
    (db.auto_update
      ? prefRow(
          'time',
          '自动下载并在退出时安装',
          '仅自动检查发现的兼容版本。收至托盘不会安装，旧版程序会保留。',
          toggleOption('autoInstall', '退出时自动安装', db.auto_install),
        )
      : '')
  )
}
function updatesPane() {
  return `<div class="updateBanner">${logo()}<div><div class="kicker">GAMEVAULT</div><h3>当前版本　v${esc(updateStatus.current)}</h3></div><div class="space"></div><small>Windows x64</small></div>
 <div id="updateOptions" class="prefGroup">${updateOptions()}</div>
 <div id="updateResult" aria-live="polite">${updateResult()}</div>
 <div class="updateSource"><span>Origin-G-Z / GameVaultAPP</span>${btn('releasePage', 'right', '打开发布页')}</div>`
}
window.updateReport = (status) => {
  if (mini) return
  const previous = updateStatus
  updateStatus = status
  markUpdate()
  const version = $('.prefVersion span')
  if (version) version.textContent = 'V' + status.current
  const panel = $('#updateResult')
  if (panel) {
    if (
      previous.phase === status.phase &&
      ['checking', 'downloading'].includes(status.phase) &&
      panel.querySelector('.updateLine p')
    ) {
      panel.querySelector('.updateLine p').textContent = transferHint(status)
      if (status.phase === 'downloading') {
        panel.querySelector('progress').value = status.percent
        panel.querySelector('.downloadProgress span').textContent = transferLabel(status)
      }
    } else panel.innerHTML = updateResult()
  }
  const notice = $('#updateNotice')
  const shouldNotify =
    updateAvailable() &&
    (status.phase === 'available' || status.phase === 'ready') &&
    status.automatic &&
    db?.auto_update &&
    !panel &&
    dismissedVersion !== status.release.version
  if (shouldNotify) {
    notice.innerHTML = `<div>${ico('download', 21)}<span><b>${status.phase === 'ready' ? '更新已就绪' : status.error ? '更新下载中断' : '发现新版本'} v${esc(status.release.version)}</b><small>${status.phase === 'ready' ? '空闲时完全退出即可安装' : status.resumable ? '已保留进度，可继续下载' : status.error ? '请检查网络后重试' : 'GameVault　·　正式版'}</small></span></div>
   ${btn('laterUpdate', '', '稍后')}${btn('viewUpdate', '', '查看更新', '', 'primary')}`
  }
  notice.hidden = !shouldNotify
}
