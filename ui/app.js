'use strict'
const $ = (s) => document.querySelector(s),
  $$ = (s) => Array.from(document.querySelectorAll(s))
const main = $('#main'),
  layer = $('#layer'),
  header = $('#header'),
  mini = location.pathname === '/mini'
const icons = {
  dice: 'M5 3h14l2 2v14l-2 2H5l-2-2V5z M8 8h.4 M16 8h.4 M12 12h.4 M8 16h.4 M16 16h.4',
  pause: 'M8 5v14 M16 5v14',
  more: 'M5 12h.4 M12 12h.4 M19 12h.4',
  up: 'M5 15l7-7 7 7',
  lib: 'M3 4h4v16H3z M10 4h4v16h-4z M16 5l4-1 3 15-4 1z',
  time: 'M3 11a9 9 0 1 1 2 7 M3 5v6h6 M12 7v6l4 2',
  save: 'M3 5l2-2h13l3 3v15H3z M7 3v6h9V3 M7 21v-8h10v8',
  photos: 'M3 4h18v16H3z M3 17l5-5 4 4 4-6 5 7 M8 9h.1',
  pad: 'M9 6h6c4-1 6 1 7 12-1 4-5 0-7-2H9c-2 2-6 6-7 2C3 7 5 5 9 6Z M6 11h4 M8 9v4 M15 12h.2 M18 10h.2',
  gear: 'M10 3h4l1 3 2 1 3-.4 2 3.6-2 2v1.7l1.5 2.3-2.3 3.2-3-.7-1.6 1-.8 2.3h-4l-1-2.7-2-1-2.8.5-2-3.6 2-2.1V11L2 9l2-3.4 3 .6 2-1z M15.5 12.5a3.5 3.5 0 1 0-7 0 3.5 3.5 0 1 0 7 0',
  helper: 'M12 2l9 5v10l-9 5-9-5V7z M8 10v4 M16 10v4',
  min: 'M5 12h14',
  max: 'M5 5h14v14H5z',
  close: 'M5 5l14 14 M5 19L19 5',
  star: 'M12 2l3.1 6.4 7 1-5.05 4.96 1.2 7L12 18l-6.25 3.36 1.2-7L2 9.4l7-1z',
  edit: 'M4 16L17 3l4 4-13 13-5 1z M14 6l4 4',
  plus: 'M12 4v16M4 12h16',
  scan: 'M3 9V4h5 M16 4h5v5 M3 15v5h5 M16 20h5v-5 M2 12h20',
  search: 'M16 10a6.5 6.5 0 1 1-13 0 6.5 6.5 0 1 1 13 0 M15 15l6 6',
  sort: 'M3 6h10M3 12h8M3 18h5 M18 4v16m-4-4 4 4 4-4',
  grid: 'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
  list: 'M4 5h1 M4 12h1 M4 19h1 M9 5h12M9 12h12M9 19h12',
  play: 'M6 3l14 9-14 9z',
  folder: 'M2 6h8l2 2h10v12H2z',
  check: 'M4 12l5 5L20 6',
  left: 'M15 5l-7 7 7 7',
  right: 'M9 5l7 7-7 7',
  down: 'M5 9l7 7 7-7',
  clock: 'M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 M12 7v6l4 2',
  brush: 'M4 4h16v6H4z M20 7h2v6H12v3 M10 16h4v6h-4z',
  steam: 'M2 14l6 3a3 3 0 1 0 3-4l-3 2 M10 13l4-6a4 4 0 1 1 4 5l-5 4 M18 8h.1',
}
const ico = (key, size = 18) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="${key === 'play' ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${icons[key]}"/></svg>`
const esc = (s) =>
  String(s ?? '').replace(
    /[&<>"']/g,
    (x) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[x],
  )
const btn = (act, key, label = '', title = '', cls = '', val = '') =>
  `<button data-do="${act}" data-val="${esc(val)}" aria-label="${esc(label || title)}" title="${esc(title || label)}" class="${cls}">${key ? ico(key) : ''}${esc(label)}</button>`
const send = (action, extra = {}) => window.ipc.postMessage(JSON.stringify({ action, ...extra }))
const tabNames = ['游戏库', '游玩记录', '存档管理', '回忆相册'],
  tabIcons = ['lib', 'time', 'save', 'photos']
let steamTask = '',
  steamError = '',
  startupSync = false,
  steamMode = '',
  candidatesFor = '',
  lookupRequest = 0,
  knownFolders = []
const cloudOnly = (g) => g.platform === 'Steam' && !g.dir
const lastTime = (g) => Math.max(g.last, g.steam_last || 0)
// Old Steam history contributes only the portion not already recorded locally.
const playTime = (g) => Math.max((g.steam_minutes || 0) * 60, g.seconds + (g.steam_offset || 0))
const playTotal = () => all().reduce((sum, g) => sum + playTime(g), 0)
function totalLabel() {
  const total = playTotal()
  return total ? '累计 ' + dur(total) : db.track || db.steam.id ? '累计 0 分钟' : '计时未开启'
}
let backgroundSync = false,
  syncTimer
function refreshAfterExit() {
  clearTimeout(syncTimer)
  syncTimer = setTimeout(() => {
    if (db.steam.id && !steamTask && !pending) syncSteam('sync', '', true)
  }, 12000)
}
function launchAction(g, cls = '', text = '启动游戏') {
  if (cloudOnly(g)) return btn('install', 'down', '安装游戏', '在 Steam 中安装', cls, g.id)
  return btn('launch', 'play', launchId === g.id ? '启动中…' : text, '启动 ' + g.name, cls, g.id)
}
function steamPanel() {
  modal = 'steam'
  const a = db.steam
  let body = `<div class="steamHead">${ico('steam', 34)}<div><h3>${a.id ? esc(a.nickname || 'Steam 玩家') : '连接 Steam'}</h3><small>${a.id ? esc(a.id) + ' · ' + (a.verified ? '网页已验证' : '本机客户端') : '同步游戏库与 Steam 累计时长'}</small></div></div>`
  if (steamTask) {
    body += `<div class="subbar"><b>${steamTask === 'browser' ? '请在系统浏览器完成 Steam 登录' : '正在同步游戏库…'}</b><div class="space"></div>${btn('cancelSteam', '', '取消')}</div><p>可以关闭此面板，任务会在后台继续。</p>`
  } else if (!a.id) {
    body += `<div class="actions">${btn('bindClient', 'steam', '绑定已登录的客户端', '', 'primary')}${btn('openSteam', '', '打开 Steam')}</div>
 <p>读取本机当前 Steam 账号、缓存的游戏名称和时长，无需密钥。未玩过的游戏可能不在缓存中。</p>
 <div class="actions">${btn('bindBrowser', 'right', '通过 Steam 网页登录')}</div>
 <p>使用系统浏览器在 Steam 官网验证身份，不向 GameVault 提交账号密码。登录后会尝试匹配本机缓存。同步完整游戏库还需个人 Web API Key。</p>`
  } else {
    const total = db.games.filter((g) => g.in_library).reduce((n, g) => n + (g.steam_minutes || 0), 0)
    body += `<div class="subbar"><b>${a.count} 款游戏 · Steam ${(total / 60).toFixed(1)} 小时</b><div class="space"></div>${btn('steamSync', 'scan', '立即同步', '', 'primary')}</div>
 <p>${a.web ? 'Steam Web API' : '本机缓存'} · ${a.synced ? '上次同步 ' + date(a.synced) : '尚无游戏记录'}<br>在启动、检测到游戏退出及每 15 分钟自动同步。Steam 原始时长和本地记录分别保留。</p>
 <div class="actions">${btn('showSteam', '', '查看同步游戏')}${btn('unlink', '', '解除绑定', '', 'danger')}</div>
 <details ${!a.count || steamError ? 'open' : ''}><summary>${a.web ? '更换密钥' : '同步完整游戏库 · 可选'}</summary>
 <p>填写你自己的 Steam Web API Key，可获取该账号可见的已拥有游戏和时长。密钥验证通过后由 Windows 加密保存在本机，解除绑定时移除。</p>
 <input type="password" id="steamKey" maxlength="32" autocomplete="off" spellcheck="false" placeholder="32 位 Steam Web API Key">
 <div class="actions">${btn('keySync', 'check', '验证并同步', '', 'primary')}${btn('steamKeyPage', '', 'Steam 密钥页面 ↗')}</div></details>`
  }
  if (steamError) body += '<p class="syncError">' + esc(steamError) + '</p>'
  dialog('Steam 绑定', body, 'steamPanel')
}
function syncSteam(method, token = '', background = false) {
  if (steamTask) return
  steamTask = method
  steamError = ''
  backgroundSync = background
  if (!background || modal === 'steam') steamPanel()
  send('bindSteam', { method, token, silent: background })
}
window.steamDone = (msg) => {
  steamTask = ''
  steamError = msg
  if (modal === 'steam') steamPanel()
  else if (msg && !backgroundSync) toast(msg)
  backgroundSync = false
}
function lookup() {
  if (!$('#suggestions') || !selected) return
  candidatesFor = selected
  knownFolders = []
  $('#suggestions').innerHTML = '<p>正在检查 Steam 云存档规则和本机目录…</p>'
  send('findSaves', { id: selected, request: ++lookupRequest })
}
window.candidates = (id, request, items, error) => {
  if (id !== selected || id !== candidatesFor || request !== lookupRequest || !$('#suggestions')) return
  knownFolders = items
  const g = game(id)
  if (error) {
    $('#suggestions').innerHTML = `<p role="alert">${esc(error)}</p>${btn('findSaves', 'scan', '重新查找')}`
    return
  }
  if (items.length === 1 && !g.save) {
    // The worker persisted the directory and will publish the updated library next.
    $('#suggestions').hidden = true
    return
  }
  const multiple = items.length > 1
  const heading = multiple
    ? `找到 ${items.length} 个存档目录，请选择要使用的目录`
    : items.length
      ? '找到 1 个存档目录'
      : '未找到存档目录'
  const rows = items
    .map(
      (
        c,
      ) => `<div class="candidate"><div><b>${esc(c.source)}</b> <small>${c.count}${c.limited ? '+' : ''} 个文件 · ${date(c.modified)}</small><code>${esc(c.path)}</code></div>
 ${btn('showSave', 'folder', '', '打开目录', '', c.token)}
 ${g.save === c.path ? '<span class="lit">已关联</span>' : btn('adoptSave', 'check', '使用此目录', '', 'primary', c.token)}</div>`,
    )
    .join('')
  $('#suggestions').innerHTML =
    `<div class="subbar"><b role="status" class="${multiple ? 'lit' : ''}">${heading}</b><div class="space"></div>${btn('findSaves', 'scan', '重新查找')}</div>${rows || '<p>可先运行游戏并保存一次，或手动选择文件夹。</p>'}${multiple ? '<p>云同步目录也可能包含配置文件。请核对路径和修改时间后选择，关联不会写入存档。</p>' : ''}`
}
function adopt(token) {
  const candidate = knownFolders.find((c) => c.token === token)
  if (!candidate || candidatesFor !== selected) return
  if (game(selected).save) {
    modal = 'confirm'
    dialog(
      '更换存档目录',
      `<p>将关联以下目录，保留原有备份和文件。</p><p>${esc(candidate.path)}</p><div class="actions"><div class="space"></div>${btn('dismiss', '', '取消')}${btn('applySave', 'check', '确认更换', '', 'primary', token)}</div>`,
    )
  } else job('adoptSave', { id: selected, token })
}

const game = (id) => db.games.find((g) => g.id === id),
  all = () => db.games.filter((g) => !g.hidden && (!cloudOnly(g) || g.in_library))
const dur = (t) =>
  t >= 3600
    ? `${Math.floor(t / 3600)} 时 ${Math.floor((t % 3600) / 60)} 分`
    : t >= 60
      ? Math.floor(t / 60) + ' 分钟'
      : t + ' 秒'
const date = (t) =>
  t
    ? new Date(t * 1000).toLocaleString('zh-CN', {
        month: '2-digit',
        day: '2-digit',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
        hour12: false,
      })
    : '暂无记录'
const clip = (s, n) => String(s).padStart(n, '0')

let db,
  tab = 0,
  filter = 0,
  sort = 0,
  layout = 0,
  query = '',
  modal = '',
  selected = '',
  padMode = false,
  focusIndex = 0,
  alarm = false,
  pending = false,
  toastTimer,
  albumIndex = 0,
  revision = 0,
  dirty = false
function toast(msg) {
  if (!msg) return
  const el = $('#toast')
  el.textContent = msg
  el.hidden = false
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => (el.hidden = true), 3500)
}
window.toast = toast
window.done = (msg) => {
  pending = false
  finishStudio(msg)
  document.body.classList.remove('busy')
  if (msg?.includes('失败')) launchId = ''
  if (msg) toast(msg)
  if (refreshAfter && (!msg || msg.includes('失败'))) refreshAfter = ''
  if (msg && !msg.includes('失败') && modal === 'confirm') hide()
  if (mini && pendingNote !== null) {
    if (msg && !msg.includes('失败') && pendingNote === $('#memo')?.value) dirty = false
    pendingNote = null
  }
}
function job(action, extra = {}) {
  if (pending) return toast('上一项操作正在进行')
  if (action === 'launch' && game(extra.id) && cloudOnly(game(extra.id))) return job('steamInstall', extra)
  if (action === 'launch') {
    if (launchId === extra.id) return toast('已发送启动请求，请稍候')
    launchId = extra.id
    clearTimeout(launchTimer)
    launchTimer = setTimeout(() => {
      launchId = ''
      $$('[data-do="launch"]').forEach((b) => {
        if (b.textContent.includes('启动中')) b.innerHTML = ico('play') + '启动游戏'
      })
    }, 5000)
  }
  if (action === 'backup' || action === 'restore' || action === 'scan')
    toast({ backup: '正在创建备份…', restore: '正在备份并恢复存档…', scan: '正在扫描本地游戏…' }[action])
  pending = true
  document.body.classList.add('busy')
  send(action, extra)
}
function nav() {
  if (mini) {
    header.innerHTML = `<div class="brand">${logo()}随行助手</div><div class="space"></div>${btn('close', 'close', '', '隐藏助手')}`
    return
  }
  header.innerHTML = `<div class="brand">${logo()}<b>GAME<span>VAULT</span></b></div>
 <nav>${tabNames.map((s, i) => btn('tab', tabIcons[i], s, '', tab === i ? 'on' : '', i)).join('')}</nav><div class="space"></div>
 ${btn('steamPanel', 'steam', db?.steam?.id ? 'Steam' : '绑定 Steam', 'Steam 账号与同步', 'steamNav' + (db?.steam?.id ? ' connected' : ''))}${btn('assistant', 'helper', '', '随行助手 · Ctrl + Shift + G')}${btn('pad', 'pad', '', '全屏手柄模式 · F11')}${btn('settings', 'gear', '', '设置')}
 <div class="divider"></div>${btn('min', 'min', '', '最小化')}${btn('max', 'max', '', '最大化 / 还原')}${btn('close', 'close', '', '退出')}`
  updateSaveNotice()
  if (db) updateGuideView()
}
function needsChoice(g) {
  return !g.save && g.save_choices > 1
}
function updateSaveNotice() {
  const button = $('nav [data-val="2"]')
  if (!button || !db) return
  const count = all().filter(needsChoice).length
  if (count) button.dataset.waiting = count
  else delete button.dataset.waiting
  button.title = count ? `存档管理 · ${count} 款游戏需要选择存档目录` : '存档管理'
  button.setAttribute('aria-label', button.title)
}
function logo() {
  return '<svg class="logo" width="34" height="34" viewBox="0 0 32 32"><path fill="currentColor" d="M7 3h25l-1.6 6H11.8l-3.4 14h12.2l1-4H15l1.4-6h13L25 29H.5z"/></svg>'
}
const menu = $('#menu')
const saved = (key, fallback = 0) => {
  try {
    return Number(localStorage.getItem('gv.' + key) ?? fallback)
  } catch {
    return fallback
  }
}
function remember(key, value) {
  try {
    localStorage.setItem('gv.' + key, String(value))
  } catch {}
}
layout = saved('layout') === 1 ? 1 : 0
sort = Math.min(2, Math.max(0, saved('sort')))
let collapsed = !!saved('collapsed'),
  platform = '',
  managerQuery = '',
  linkedOnly = false,
  historyRange = 0,
  detailOrigin = null
let positions = [0, 0, 0, 0],
  lastPicked = '',
  launchId = '',
  launchTimer
const recent = () =>
  all()
    .filter((g) => !cloudOnly(g) && (lastTime(g) || g.running))
    .sort((a, b) => Number(!!b.running) - Number(!!a.running) || lastTime(b) - lastTime(a))
    .slice(0, 5)
const backdrop = (g) =>
  g.banner
    ? '/banner/' + g.id + '?v=' + revision
    : g.custom || g.cover
      ? '/cover/' + g.id + '?v=' + revision
      : '/ridge'
function relative(t) {
  if (!t) return '尚未启动'
  const today = new Date(),
    d = new Date(t * 1000)
  const days = Math.round(
    (new Date(today.getFullYear(), today.getMonth(), today.getDate()) -
      new Date(d.getFullYear(), d.getMonth(), d.getDate())) /
      86400000,
  )
  if (days === 0) return '今天 ' + clip(d.getHours(), 2) + ':' + clip(d.getMinutes(), 2)
  if (days === 1) return '昨天'
  if (days > 1 && days < 7) return days + ' 天前'
  return (
    (today.getFullYear() !== d.getFullYear() ? d.getFullYear() + '/' : '') +
    (d.getMonth() + 1) +
    ' 月 ' +
    d.getDate() +
    ' 日'
  )
}
function matches(g, term) {
  const name = [g.name, g.platform, g.dir.split(/[\\/]/).pop(), g.id.startsWith('steam') ? g.id.slice(5) : '']
    .join(' ')
    .normalize('NFKC')
    .toLowerCase()
  return term
    .toLowerCase()
    .normalize('NFKC')
    .trim()
    .split(/\s+/)
    .every((s) => name.includes(s))
}
function games() {
  const gs = all().filter(
    (g) =>
      padMode ||
      ((!steamMode ||
        (steamMode === 'synced' ? g.in_library : steamMode === 'installed' ? !cloudOnly(g) : cloudOnly(g))) &&
        (!filter || g.favorite) &&
        (!platform || g.platform === platform) &&
        matches(g, query)),
  )
  return gs.sort(
    (a, b) =>
      Number(!!b.running) - Number(!!a.running) ||
      (sort === 1
        ? a.name.localeCompare(b.name, 'zh-CN')
        : sort === 2
          ? playTime(b) - playTime(a)
          : lastTime(b) - lastTime(a)),
  )
}
function art(g) {
  return `<div class="art"><div class="fallback"><span>${esc(g.name)}</span></div>${g.custom || g.cover ? `<img draggable="false" loading="lazy" alt="" src="/cover/${g.id}?v=${revision}">` : ''}</div>`
}
function card(g, i) {
  return `<article class="card ${g.running ? 'active' : ''}" data-id="${g.id}" data-idx="${i}" tabindex="0" aria-label="${esc(g.name)}">
 <div class="poster">${art(g)}
 ${btn('favorite', 'star', '', g.favorite ? '取消收藏' : '加入收藏', g.favorite ? 'fav yes' : 'fav', g.id)}
 ${g.running ? btn('details', 'pad', '运行中', '', 'quick', g.id) : launchAction(g, 'quick')}</div>
 <div class="caption"><strong title="${esc(g.name)}">${esc(g.name)}</strong>
 <small title="${esc(lastTime(g) ? '上次启动 ' + date(lastTime(g)) : '尚未启动')}">${ico(g.platform === 'Steam' ? 'steam' : 'pad', 14)}${esc(g.platform)}<i></i><span>${g.running ? '运行中 · ' + dur(g.seconds) : g.steam_minutes != null ? (cloudOnly(g) ? '未安装 · ' : '') + (g.steam_minutes / 60).toFixed(1) + ' h' : cloudOnly(g) ? '未安装' : sort === 2 ? dur(g.seconds) : relative(lastTime(g))}</span></small></div>
 ${btn('more', 'more', '', '更多操作', 'more', g.id)}</article>`
}
function empty(k, title, hint, button = '') {
  return `<div class="empty">${ico(k, 36)}<h3>${title}</h3><p>${hint}</p>${button}</div>`
}
function grid() {
  const list = games()
  $('#grid').innerHTML =
    list.map(card).join('') ||
    empty(
      'lib',
      query || platform || steamMode ? '未找到匹配的游戏' : filter ? '还没有收藏' : '添加第一款游戏',
      query || platform
        ? '试试其他名称或平台'
        : filter
          ? '点击封面右上角的星标即可收藏'
          : '打开时自动扫描，也可以手动选择游戏程序。',
      query || filter || platform || steamMode
        ? btn('resetFilter', 'lib', '查看全部游戏')
        : btn('add', 'plus', '添加游戏', '', 'primary'),
    )
  $('#count').textContent = list.length
  $('#queryClear').hidden = !query
  $('#queryHint').hidden = !!query
}
function library() {
  const compact = collapsed ? btn('fold', 'down', '', '展开个人空间', 'tool') : ''
  main.innerHTML =
    hero() +
    `<section class="shelf"><div class="bar">
 ${compact}<h2>我的游戏 <small id="count"></small></h2>
 <div class="seg">${btn('filter', '', '全部', '', !filter ? 'on' : '', 0)}${btn('filter', 'star', '收藏', '', filter ? 'on' : '', 1)}</div>
 ${btn('shuffle', 'dice', '随机推荐', '从当前列表随机推荐一款已安装游戏', 'tool dice')}
 <div class="space"></div>
 <div class="search">${ico('search', 17)}<input id="query" value="${esc(query)}" placeholder="搜索游戏" aria-label="搜索游戏" maxlength="90"><kbd id="queryHint">Ctrl F</kbd><button id="queryClear" data-do="clearSearch" aria-label="清除搜索">${ico('close', 15)}</button></div>
 ${btn('filters', 'sort', { synced: '已同步', installed: '已安装', cloud: '未安装' }[steamMode] || platform || ['最近启动', '名称排序', '游玩时长'][sort], '排序与平台筛选', platform || steamMode ? 'tool filters lit' : 'tool filters')}
 ${btn('paper', 'brush', '', '游戏库壁纸', 'tool paint')}
 ${btn('layout', layout ? 'grid' : 'list', '', layout ? '网格视图' : '列表视图', 'tool')}
 <div class="divider"></div>${btn('scan', 'scan', '扫描', '重新扫描游戏', 'tool scan')}${btn('add', 'plus', '添加游戏', '', 'primary')}
 </div><div id="grid" class="${layout ? 'rows' : ''}"></div></section>`
  grid()
  paintShowcase()
  if (studio?.full) reviewHome()
  markScroll()
}
function markScroll() {
  const bar = $('.shelf .bar')
  if (bar)
    bar.classList.toggle(
      'pinned',
      main.scrollTop > 1 && bar.getBoundingClientRect().top <= main.getBoundingClientRect().top + 1,
    )
}
function findTop() {
  if (main.scrollTop > 0) main.scrollTop = Math.min(main.scrollTop, $('.hero')?.offsetHeight || 0)
}
function closeMenu(restore = false) {
  if (menu.hidden) return
  menu.hidden = true
  menu.innerHTML = ''
  if (restore) menuAnchor?.focus({ preventScroll: true })
}
let menuAnchor
function popup(markup, anchor, x, y) {
  menuAnchor = anchor
  menu.innerHTML = markup
  menu.hidden = false
  const r = anchor.getBoundingClientRect()
  menu.style.left =
    Math.max(6, Math.min(x ?? r.right - menu.offsetWidth, innerWidth - menu.offsetWidth - 8)) + 'px'
  const top = y ?? r.bottom + 6
  menu.style.top =
    Math.max(6, top + menu.offsetHeight > innerHeight - 6 ? (y ?? r.top) - menu.offsetHeight - 5 : top) + 'px'
  menu.querySelector('button')?.focus({ preventScroll: true })
}
function options(anchor) {
  const platforms = ['', ...new Set(all().map((g) => g.platform))]
  popup(
    `${
      db.steam.id
        ? '<small>显示范围</small>' +
          [
            ['', '全部游戏'],
            ['synced', 'Steam 已同步'],
            ['installed', '已安装'],
            ['cloud', '未安装'],
          ]
            .map(([v, t]) =>
              btn('steamMode', v === steamMode ? 'check' : '', t, '', v === steamMode ? 'lit' : '', v),
            )
            .join('') +
          '<hr>'
        : ''
    }<small>排序方式</small>${['最近启动', '名称排序', '游玩时长'].map((s, i) => btn('sortBy', sort === i ? 'check' : '', s, '', sort === i ? 'lit' : '', i)).join('')}<hr><small>游戏平台</small>${platforms.map((p) => btn('platform', platform === p ? 'check' : '', p || '全部平台', '', platform === p ? 'lit' : '', p)).join('')}`,
    anchor,
  )
}
function cardMenu(id, anchor, x, y) {
  const g = game(id)
  popup(
    `<small>${esc(g.name)}</small>${g.running ? '' : launchAction(g, 'lit')}${btn('favorite', 'star', g.favorite ? '取消收藏' : '加入收藏', '', g.favorite ? 'yes' : '', id)}<hr>${btn('saves', 'save', '管理存档', '', '', id)}${btn('shots', 'photos', '查看截图', '', '', id)}${cloudOnly(g) ? '' : btn('open', 'folder', '打开游戏目录', '', '', id)}${btn('edit', 'gear', '启动设置', '', '', id)}`,
    anchor,
    x,
    y,
  )
}
function picker(id, blank = '') {
  return `<select id="gamePicker">${blank ? `<option value="">${blank}</option>` : ''}${all()
    .map((g) => `<option value="${g.id}" ${g.id === id ? 'selected' : ''}>${esc(g.name)}</option>`)
    .join('')}</select>`
}
function page(body, actions = '') {
  main.innerHTML = `<section class="page"><div class="kicker"><i></i> GAMEVAULT &nbsp;/&nbsp; 0${tab + 1}</div><div class="bar"><h2>${tabNames[tab]}</h2><div class="space"></div>${actions}</div>${body}</section>`
}
function historyPage() {
  const start = new Date()
  start.setHours(0, 0, 0, 0)
  start.setDate(start.getDate() - 6)
  const history = db.sessions.filter((s) => historyRange !== 1 || s.start >= start.getTime() / 1000).reverse()
  const total = history.reduce((a, s) => a + s.seconds, 0)
  const synced = all().filter((g) => g.in_library && g.steam_minutes != null)
  const steamTotal = synced.reduce((a, g) => a + g.steam_minutes * 60, 0)
  const combined = playTotal()
  const overview =
    historyRange === 1
      ? ''
      : `<div class="totals playSummary">
  <div>${ico('clock', 20)}<div><small>累计游玩 · 去重后</small><strong>${dur(combined)}</strong></div></div>
  <div>${ico('steam', 20)}<div><small>Steam 有时长数据 · ${synced.length} 款</small><strong>${db.steam.id ? dur(steamTotal) : '未绑定'}</strong></div></div>
  <div>${ico('time', 20)}<div><small>本地记录 · ${history.length} 次</small><strong>${dur(total)}</strong></div></div></div>
  <div class="syncRow"><div><b>Steam 游戏时长</b><p>${db.steam.id ? '上次同步　' + date(db.steam.synced) + '　·　' + (db.steam.web ? 'Steam Web API' : 'Steam 客户端缓存') : '绑定 Steam 后可同步历史游玩时长。'}</p></div><div class="space"></div>
  ${btn(db.steam.id ? 'steamSync' : 'steamPanel', 'steam', db.steam.id ? '同步 Steam 时长' : '绑定 Steam')}</div>
  <p class="timeHint">累计时长按游戏去重。Steam 提供的是各游戏的历史总时长，本地记录保留每次游玩的明细。</p>`
  const tabs = `<div class="seg">${btn('range', '', '近 7 天', '', historyRange === 1 ? 'on' : '', 1)}${btn('range', '', '全部记录', '', !historyRange ? 'on' : '', 0)}${btn('range', 'steam', 'Steam 时长', '', historyRange === 2 ? 'on' : '', 2)}</div>`
  const ranking = (limit) =>
    synced
      .sort((a, b) => b.steam_minutes - a.steam_minutes)
      .slice(0, limit)
      .map(
        (g) => `
  <button class="steamEntry" data-do="details" data-val="${g.id}">${art(g)}<b>${esc(g.name)}</b><small>${cloudOnly(g) ? '未安装' : '已安装'}</small><strong>${dur(g.steam_minutes * 60)}</strong>${ico('right', 15)}</button>`,
      )
      .join('')
  if (historyRange === 2) {
    page(
      overview +
        (synced.length
          ? '<h4>按 Steam 总时长排序</h4>' + ranking(synced.length)
          : empty('steam', '暂无 Steam 时长', '绑定并同步账号后，可在这里查看每款游戏的时长。')),
      tabs,
    )
    return
  }
  const ranks = new Map()
  for (const s of history) ranks.set(s.id, (ranks.get(s.id) || 0) + s.seconds)
  const top = [...ranks].sort((a, b) => b[1] - a[1])[0]
  const info =
    historyRange && history.length
      ? `<div class="totals">${[
          ['clock', '累计游玩', dur(total)],
          ['time', '游玩次数', history.length + ' 次'],
          ['lib', '游玩最多', game(top[0])?.name || '—'],
        ]
          .map(
            ([k, label, value]) =>
              `<div>${ico(k, 22)}<div><small>${label}</small><strong>${esc(value)}</strong></div></div>`,
          )
          .join('')}</div>`
      : ''
  let day = '',
    rows = ''
  for (const s of history) {
    const g = game(s.id),
      when = new Date(s.start * 1000),
      current = when.toLocaleDateString('zh-CN', {
        year: 'numeric',
        month: 'long',
        day: 'numeric',
        weekday: 'short',
      })
    if (day !== current) {
      day = current
      rows += '<h4>' + day + '</h4>'
    }
    rows += `<div class="line record">${g ? art(g) : '<span></span>'}<b>${esc(g?.name || '已隐藏的游戏')}</b><code>${esc(s.process)}</code><span>${clip(when.getHours(), 2)}:${clip(when.getMinutes(), 2)} 开始</span><strong>${dur(s.seconds)}</strong></div>`
  }
  page(
    `${overview}<div class="block privacy"><div>${ico('clock', 26)}<div><h3>${db.track ? '正在记录游戏时长' : '开启游玩计时'}</h3><p>授权后，仅在 GameVault 运行时比对程序路径。匹配的游戏进程名和游玩时间只保存在本机。</p></div></div>
 ${btn('tracking', db.track ? 'close' : 'clock', db.track ? '停止记录' : '授权并开启', '', db.track ? '' : 'primary')}</div>
 ${info}${rows || (!historyRange && synced.length ? '<div class="subbar"><b>Steam 游玩最多</b><div class="space"></div>' + btn('range', 'right', '查看全部', '', '', 2) + '</div>' + ranking(5) : empty('time', '还没有本地游玩记录', historyRange ? '最近 7 天没有新的本地记录。' : db.track ? '启动游戏后，匹配的进程和时长会显示在这里。' : '授权后，实际游戏进程运行时才会开始计时。'))}
 ${db.sessions.length ? '<div class="actions"><div class="space"></div>' + btn('clear', '', '清空本地记录', '', 'danger') + '</div>' : ''}`,
    tabs,
  )
}
function managerList() {
  const save = tab === 2
  const gs = all().filter((g) => (!linkedOnly || (save ? g.save : g.album)) && matches(g, managerQuery))
  if (save) gs.sort((a, b) => Number(needsChoice(b)) - Number(needsChoice(a)))
  const list = $('#gameList')
  list.innerHTML =
    gs
      .map(
        (g) =>
          `<button data-do="selectGame" data-val="${g.id}" class="${g.id === selected ? 'chosen' : ''}" title="${esc(g.name)}">${art(g)}<span><b>${esc(g.name)}</b><small>${save ? saveStatus(g) : g.album ? g.shots.length + ' 张截图' : '未关联相册'}</small></span>${g.id === selected ? ico('right', 16) : ''}</button>`,
      )
      .join('') || '<p>没有匹配的游戏</p>'
}
function saveStatus(g) {
  if (g.save) return g.backups.length ? g.backups.length + ' 个备份' : g.save_auto ? '已自动关联' : '已关联'
  return g.save_choices > 1 ? `<span class="lit">${g.save_choices} 个目录 · 待选择</span>` : '未指定存档'
}
function manager() {
  const gs = all()
  if (!gs.length) {
    page(
      empty('lib', '游戏库为空', '请先在游戏库里添加游戏。', btn('add', 'plus', '添加游戏', '', 'primary')),
    )
    return
  }
  if (!gs.some((g) => g.id === selected)) selected = recent()[0]?.id || gs[0].id
  const scroll = $('#gameList')?.scrollTop,
    top = $('#workspace')?.scrollTop || 0
  main.innerHTML = `<div class="manager">
 <aside><h2>${tabNames[tab]}</h2>
 <div class="search">${ico('search', 16)}<input id="managerSearch" type="search" aria-label="选择游戏" placeholder="查找游戏" value="${esc(managerQuery)}"></div>
 <label class="linked"><input id="linkedOnly" type="checkbox" ${linkedOnly ? 'checked' : ''}>只看已关联目录的游戏</label>
 <div id="gameList"></div></aside><div id="workspace"></div></div>`
  managerList()
  if (scroll !== undefined) $('#gameList').scrollTop = scroll
  else $('#gameList .chosen')?.scrollIntoView({ block: 'nearest' })
  workspace()
  $('#workspace').scrollTop = top
}
function workspace() {
  lookupRequest++
  const g = game(selected),
    save = tab === 2,
    dir = save ? g.save : g.album
  const change = btn(
    save ? 'saveDir' : 'album',
    'folder',
    dir ? '更换目录' : save ? '指定存档目录' : '关联截图目录',
    '',
    dir ? '' : 'primary',
  )
  const action = save
    ? btn('backup', 'save', '立即备份', '', 'primary')
    : btn('refresh', 'scan', '刷新截图', '', 'primary')
  let content = `<div class="managerHead" style="--picture:url(${backdrop(g)})"><div class="kicker"><i></i>${esc(g.platform.toUpperCase())}</div><h2>${esc(g.name)}</h2>
 <div class="actions">${dir ? action + change : change}${save && dir ? btn('findSaves', 'scan', '自动查找') : ''}${btn('details', 'right', '游戏详情', '', '', g.id)}</div></div>`
  if (dir)
    content += `<div class="subbar path">${ico('folder', 18)}${save && g.save_auto ? '<small class="lit autoPath">已自动关联</small>' : ''}<code title="${esc(dir)}">${esc(dir)}</code><div class="space"></div>${save && g.backups.length ? btn('backupFolder', 'folder', '打开备份位置') : !save ? btn('albumFolder', 'folder', '打开目录') : ''}</div>`
  if (save) {
    content += '<section id="suggestions" ' + (dir ? 'hidden' : '') + '></section>'
    content += g.backups.length
      ? `<h4>备份历史 · ${g.backups.length}</h4>` +
        g.backups
          .map(
            (b, i) =>
              `<div class="line"><b>${b.safety ? '恢复前自动备份' : '手动备份'}${i === 0 ? '<em class="new">最新</em>' : ''}</b><span>${date(b.stamp / 1000)}</span><code title="${esc(b.source)}">${b.size > 1048576 ? (b.size / 1048576).toFixed(2) + ' MB' : Math.ceil(b.size / 1024) + ' KB'}</code>${b.source === g.save ? btn('restore', 'time', '恢复', '', '', b.stamp) : '<small>原目录已变更</small>'}</div>`,
          )
          .join('')
      : !dir
        ? ''
        : empty(
            'save',
            dir ? '尚无备份' : '选择存档所在的文件夹',
            dir
              ? '退出游戏后，点击上方的「立即备份」。'
              : '每次备份都会创建独立副本，恢复前也会自动备份当前存档。',
          )
  } else {
    content += g.shots.length
      ? `<h4>全部截图 · ${g.shots.length}</h4><div class="photos">${g.shots.map((p, i) => `<button data-do="photo" data-val="${i}" title="${esc(p)}"><img loading="lazy" src="/shot/${g.id}/${i}?v=${revision}" alt="${esc(p.split(/[\\/]/).pop())}"><span>${esc(p.split(/[\\/]/).pop())}</span></button>`).join('')}</div>`
      : empty(
          'photos',
          dir ? '还没有截图' : '选择保存截图的文件夹',
          dir ? '放入图片后，点击上方的「刷新截图」。' : '截图按修改时间从新到旧排列。原图保留在原处。',
        )
  }
  $('#workspace').innerHTML = content
  if (save && !dir) lookup()
}
function dialog(title, body, cls = '') {
  if (layer.hidden) detailOrigin = document.activeElement
  const oldFocus = layer.querySelector(':focus')?.dataset.do
  const oldScroll = layer.querySelector('.dialog')?.scrollTop || 0
  layer.hidden = false
  main.inert = true
  header.inert = true
  layer.innerHTML = `<section class="dialog ${cls}" role="dialog" aria-modal="true" aria-label="${esc(title)}" tabindex="-1"><div class="title"><h2>${esc(title)}</h2><div class="space"></div>${btn('dismiss', 'close', '', '关闭 · Esc')}</div>${body}</section>`
  const panel = layer.firstElementChild
  panel.scrollTop = oldScroll
  ;(panel.querySelector('[data-do="' + oldFocus + '"]') || panel).focus({ preventScroll: true })
}
function hide() {
  endReview()
  if (modal === 'profile') studio = null
  modal = ''
  layer.hidden = true
  layer.innerHTML = ''
  main.inert = false
  header.inert = false
  if (detailOrigin?.isConnected) detailOrigin.focus({ preventScroll: true })
  else if (lastPicked) $('#grid [data-id="' + lastPicked + '"]')?.focus({ preventScroll: true })
  detailOrigin = null
}
function details(id) {
  selected = id
  lastPicked = id
  modal = 'details'
  const g = game(id)
  const count = games().length
  dialog(
    '游戏详情',
    `<div class="gameScene" style="--picture:url(${backdrop(g)})">
 ${!tab && count > 1 ? `<div class="switcher">${btn('step', 'left', '', '上一款 · ←', '', -1)}${btn('step', 'right', '', '下一款 · →', '', 1)}</div>` : ''}
 <div class="gameHeading"><div class="kicker"><i></i>${esc(g.platform.toUpperCase())}</div><h3>${esc(g.name)}</h3></div></div>
 <div class="detail"><div class="actions">
 ${g.running ? '<b class="lit">● 游戏运行中</b>' : launchAction(g, 'primary')}
 ${btn('favorite', 'star', g.favorite ? '已收藏' : '收藏', '', g.favorite ? 'yes' : '', id)}
 <div class="space"></div>${btn('edit', 'gear', '启动设置')}${cloudOnly(g) ? '' : btn('open', 'folder', '', '打开游戏目录')}</div>
 ${g.in_library ? '<div class="steamClock">Steam 累计游玩　<b>' + (g.steam_minutes == null ? '不可见' : dur(g.steam_minutes * 60)) + '</b>　·　' + (cloudOnly(g) ? '尚未安装' : '已安装') + '</div>' : ''}
 <div class="miniStats"><div><small>上次启动</small><strong>${date(lastTime(g))}</strong></div><div><small>本地计时</small><strong id="detailTime">${db.track || g.seconds ? dur(g.seconds) : '计时未开启'}</strong></div><div><small>计时进程</small><strong>${esc(g.running || g.watch.split(/[\\/]/).pop() || '自动匹配')}</strong></div></div>
 <div class="links">${[
   ['saves', 'save', '存档管理', g.backups.length + ' 个备份'],
   ['shots', 'photos', '回忆相册', g.shots.length + ' 张截图'],
 ]
   .map(
     ([a, k, t, l]) =>
       `<button data-do="${a}" data-val="${id}">${ico(k, 22)}<span>${t}<small>${l}</small></span>${ico('right', 15)}</button>`,
   )
   .join('')}</div>
 <div class="actions">${btn('guideAssistant', 'search', '搜索攻略', '', '', id)}${btn('cover', 'photos', '更换封面')}${g.custom ? btn('resetCover', '', '还原封面') : ''}${g.banner || g.custom || g.cover ? btn('paper', 'brush', '用作壁纸', '', '', id) : ''}<div class="space"></div><small>Esc 返回</small></div>
 </div>`,
    'wide',
  )
}
function step(by) {
  const gs = games()
  if (!gs.length || tab !== 0) return
  const i = gs.findIndex((g) => g.id === selected)
  details(gs[(Math.max(i, 0) + by + gs.length) % gs.length].id)
}
function edit() {
  const g = game(selected)
  modal = 'edit'
  dialog(
    '启动设置',
    `<label>游戏名称<input id="name" maxlength="100" value="${esc(g.name)}"></label>
 <label>启动参数<input id="args" maxlength="2000" placeholder="例如 -windowed -novid" value="${esc(g.args)}"></label>
 <p>${g.platform === 'Steam' ? '通过 Steam 启动，部分游戏会忽略外部参数。' : esc(g.exe)}</p>
 <div class="subbar"><b>计时进程</b><div class="space"></div>${btn('watch', 'folder', '指定 EXE')}${g.watch ? btn('resetWatch', '', '重置') : ''}</div>
 <p>${esc(g.watch || (g.platform === '本地' ? '仅匹配启动文件' : '自动匹配安装目录中的游戏程序，排除常见启动器。'))}</p>
 <div class="actions">${btn('hide', '', '从库中隐藏', '', 'danger', g.id)}<div class="space"></div>${btn('saveEdit', 'check', '保存设置', '', 'primary')}</div>`,
  )
}
function settings() {
  modal = 'settings'
  const hidden = db.games.filter((g) => g.hidden)
  dialog(
    '设置',
    `<div class="subbar"><b>装扮空间</b><div class="space"></div>${btn('profile', 'photos', '首页大图')}${btn('paper', 'brush', '游戏库壁纸')}</div>
    <div class="subbar"><b>Steam 游戏库</b><div class="space"></div>${btn('steamPanel', 'steam', db.steam.id ? '管理绑定' : '绑定 Steam')}</div><div class="subbar"><b>进程与时长记录</b><div class="space"></div>${btn('tracking', db.track ? 'close' : 'clock', db.track ? '停止记录' : '授权并开启')}</div>
 <p>开启后仅在 GameVault 运行期间比对本机进程路径，记录匹配的游戏进程名、开始时间和时长，可随时关闭和清空。</p>
 <div class="subbar"><b>启动时联网搜索攻略</b><div class="space"></div>${btn('autoGuides', db.auto_guides ? 'close' : 'search', db.auto_guides ? '关闭自动搜索' : '开启自动搜索')}</div>
 <p>按游戏名查询游民星空和哔哩哔哩，Steam 游戏可通过商店 AppID 获取中文名称。有结果时显示在随行助手里。</p>
 <div class="subbar"><b>随行助手</b><div class="space"></div><kbd>${window.hotkeyFailed ? '快捷键被占用' : 'Ctrl + Shift + G'}</kbd></div>
 <div class="subbar"><b>全屏手柄模式</b><div class="space"></div><kbd>F11</kbd></div>
 <p>支持 XInput 手柄。用方向键或左摇杆选游戏，A 启动，Y 收藏，B 返回。</p>
 <div class="subbar"><b>本地数据</b><div class="space"></div>${btn('root', 'folder', '打开数据目录')}</div>
 <p>自动扫描 Steam、Epic 和部分 WeGame 游戏。其他游戏可手动添加。关闭主窗口将退出程序。</p>
 ${hidden.length ? '<h3>已隐藏的游戏</h3>' + hidden.map((g) => `<div class="subbar"><b>${esc(g.name)}</b><div class="space"></div>${btn('hide', '', '恢复', '', '', g.id)}</div>`).join('') : ''}
 <div class="version">GAMEVAULT　/　0.5.0　 PREVIEW</div>`,
  )
}
function confirmAction(what, val) {
  modal = 'confirm'
  dialog(
    what === 'restore' ? '恢复存档' : '清空游玩记录',
    `<p>${what === 'restore' ? '请先退出游戏。恢复会先备份当前存档，再覆盖同名文件，保留其他文件。<br><br>目标目录　' + esc(game(selected).save) : '将清空本应用记录的全部游戏时长与历史。不会影响游戏平台上的记录。'}</p><div class="actions"><div class="space"></div>${btn('dismiss', '', '取消')}${btn(what === 'restore' ? 'doRestore' : 'clearHistory', 'check', '确认', '', 'primary', val)}</div>`,
  )
}
function photo(index) {
  modal = 'photo'
  const g = game(selected)
  albumIndex = (index + g.shots.length) % g.shots.length
  dialog(
    `${albumIndex + 1}  /  ${g.shots.length}　${g.name}`,
    `<div class="photo">${btn('prev', 'left', '', '上一张')}<img src="/shot/${g.id}/${albumIndex}?v=${revision}" alt="无法显示此图片">${btn('next', 'right', '', '下一张')}</div><p>${esc(g.shots[albumIndex].split(/[\\/]/).pop())}</p>`,
    'lightbox',
  )
}
let pendingNote = null,
  guideGame = '',
  helperMode = 'tools',
  searchingGuide = '',
  helperMinutes = 25
const guideMap = new Map()
const defaultGame = () => all().find((g) => g.running)?.id || game(guideGame)?.id || recent()[0]?.id || ''
function updateGuideView() {
  const hits = guideMap.get(guideGame) || []
  const indicator = $('[data-do="assistant"]')
  if (indicator) {
    indicator.classList.toggle('hasGuide', hits.length > 0)
    indicator.title = hits.length
      ? '随行助手 · 已找到 ' + hits.length + ' 条攻略'
      : '随行助手 · Ctrl + Shift + G'
  }
  if (!mini || !$('#guideBody')) return
  const selectedHits = guideMap.get(selected) || []
  const title = $('[data-do="helperGuides"]')
  title.textContent = selectedHits.length ? '游戏攻略 · ' + selectedHits.length : '游戏攻略'
  title.classList.toggle('lit', !!selectedHits.length)
  const search = $('[data-do="guideLookup"]')
  search.disabled = !selected || searchingGuide === selected
  search.textContent = selected && searchingGuide === selected ? '搜索中…' : '联网搜索'
  const status = $('#guideBody')
  status.innerHTML =
    selectedHits
      .map(
        (r, index) =>
          `<button class="guideItem" data-do="openGuide" data-val="${index}"><span><small>${esc(r.source)}</small><b>${esc(r.title)}</b></span>${ico('right', 15)}</button>`,
      )
      .join('') ||
    `<div class="guideHint">${ico('search', 28)}<p>${selected ? '可手动搜索当前游戏的图文和视频攻略。' : '选择上方的游戏后可联网搜索攻略。'}</p></div>`
}
window.guideUpdate = (id, items, started) => {
  if (!db) return
  if (started) guideGame = id
  guideMap.set(id, items)
  if (!started && searchingGuide === id) searchingGuide = ''
  if (mini && started && game(id) && !dirty && document.activeElement !== $('#memo') && selected !== id) {
    selected = id
    helper(true)
  }
  updateGuideView()
}
window.clearGuides = () => {
  guideMap.clear()
  searchingGuide = ''
  updateGuideView()
}
window.lookupGame = (id) => {
  if (!db || !game(id) || !mini) return
  if (dirty && selected !== id) {
    toast('请先保存正在编辑的笔记')
    return
  }
  if (selected !== id) {
    selected = id
    helper(true)
  }
  helperTab('guides')
  if (!guideMap.get(id)?.length) act('guideLookup')
}
function helperTab(value) {
  helperMode = value
  const reading = value === 'guides'
  $('#toolPanel').hidden = reading
  $('#guidePanel').hidden = !reading
  $('[data-do="helperTools"]').classList.toggle('on', !reading)
  $('[data-do="helperGuides"]').classList.toggle('on', reading)
  updateGuideView()
}
function helper(force = false) {
  if (!db) return
  if (!force && $('#memo')) {
    updateClock()
    return
  }
  if (selected && (!game(selected) || game(selected).hidden)) selected = ''
  const g = game(selected)
  main.innerHTML = `<section class="helper">
 <div class="helperSelect">${ico('pad', 20)}${picker(selected, '通用笔记')}</div>
 <div class="helperTabs">${btn('helperTools', '', '笔记与计时')}${btn('helperGuides', '', '游戏攻略')}</div>
 <div id="toolPanel"><div class="subbar"><b>倒计时</b><div class="space"></div><strong id="remaining"></strong></div>
 <div class="actions"><input id="minutes" aria-label="倒计时分钟数" value="${helperMinutes}" type="number" min="1" max="720">分钟<div class="space"></div>${btn('timer', 'clock', '开始', '', 'primary')}${btn('stop', '', '停止')}</div>
 <div class="subbar"><b>随手记</b><div class="space"></div><small>Ctrl + S 保存</small></div>
 <textarea id="memo" maxlength="12000" placeholder="记下任务进度、坐标或下一步计划…">${esc(g ? g.note : db.global_note)}</textarea>
 <div class="actions"><small>${window.hotkeyFailed ? '快捷键已占用' : 'Ctrl + Shift + G　隐藏'}</small><div class="space"></div>${btn('note', 'check', '保存笔记', '', 'primary')}</div>
 <div class="shortcuts">${g ? (g.dir ? btn('open', 'folder', '游戏目录') : '') + (g.album ? btn('albumFolder', 'folder', '截图目录') : '') + (g.backups.length ? btn('backupFolder', 'save', '备份位置') : '') : '选择游戏后可快捷打开游戏、截图和备份目录'}</div></div>
 <div id="guidePanel" hidden><div class="subbar"><small>点击攻略在浏览器打开</small><div class="space"></div>${btn('guideLookup', '', '联网搜索', '', 'primary')}</div><div id="guideBody"></div></div>
 </section>`
  helperTab(helperMode)
  updateClock()
}
function updateClock() {
  if (!mini || !db || !$('#remaining')) return
  let n = Math.max(0, db.alarm - Math.floor(Date.now() / 1000))
  $('#remaining').textContent = alarm
    ? '时间到！'
    : n
      ? clip(Math.floor(n / 60), 2) + ':' + clip(n % 60, 2)
      : '--:--'
  $('#remaining').classList.toggle('lit', alarm)
}
window.ring = () => {
  alarm = true
  if ($('#toolPanel')) helperTab('tools')
  updateClock()
  toast('倒计时结束，休息一下吧')
}
window.wake = () => {
  if (mini && db && !dirty) {
    selected = defaultGame() || selected
    helper(true)
  }
}
function render() {
  if (mini) {
    helper()
    return
  }
  const top = main.scrollTop
  if (tab !== 0 || padMode) paintLibrary()
  if (padMode) {
    bigScreen()
    return
  }
  if (tab === 0) library()
  else if (tab === 1) historyPage()
  else manager()
  main.scrollTop = top
}
function go(t) {
  positions[tab] = main.scrollTop
  if (t === tab) positions[t] = 0
  if (tab !== t) {
    managerQuery = ''
    linkedOnly = false
  }
  hide()
  tab = t
  main.scrollTop = 0
  nav()
  render()
  main.scrollTop = positions[t]
  markScroll()
}
function bigScreen() {
  const gs = games()
  focusIndex = Math.max(0, Math.min(gs.length - 1, focusIndex))
  main.innerHTML = `<div class="console"><div class="bar">${logo()}<h2>全屏模式</h2><div class="space"></div>${btn('pad', 'close', '退出全屏')}</div>
 <h1 id="current"></h1><div id="slider">${gs.map((g, i) => `<button data-do="selectPad" data-val="${i}">${art(g)}</button>`).join('')}</div>
 <footer><kbd>← →</kbd> 选择　 <kbd>A</kbd> 启动　 <kbd>Y</kbd> 收藏　 <kbd>B</kbd> 返回</footer></div>`
  focusGame()
}
function focusGame() {
  const g = games()[focusIndex],
    els = $$('#slider button')
  if (g) $('.console').style.setProperty('--console-art', 'url(' + backdrop(g) + ')')
  $('#current').textContent = g
    ? (cloudOnly(g) ? '未安装 · ' : '') + (g.favorite ? '★  ' : '') + g.name
    : '暂无游戏'
  els.forEach((b, i) => b.classList.toggle('selected', i === focusIndex))
  els[focusIndex]?.scrollIntoView({ behavior: 'smooth', inline: 'center', block: 'nearest' })
}
window.controller = (on) => {
  if (on) positions[tab] = main.scrollTop
  closeMenu()
  padMode = on
  document.body.classList.toggle('pad', on)
  hide()
  if (on) {
    focusIndex = 0
  }
  render()
  main.scrollTop = on ? 0 : positions[tab]
}
window.pad = (b) => {
  if (!padMode || !document.hasFocus()) return
  const gs = games()
  if (b & 8192 || b & 32) {
    send('pad')
    return
  }
  if (!gs.length) return
  if (b & 15) {
    focusIndex = (focusIndex + gs.length + (b & 5 ? -1 : 1)) % gs.length
    focusGame()
  } else if (b & 4096) job('launch', { id: gs[focusIndex].id })
  else if (b & 32768) job('favorite', { id: gs[focusIndex].id })
}
let oldStructure = ''
window.update = (state, failed) => {
  const steamChanged = JSON.stringify(db?.steam) !== JSON.stringify(state.steam)
  if (
    !mini &&
    db?.track &&
    state.track &&
    state.steam.id &&
    db.games.some(
      (g) => g.running && g.platform === 'Steam' && !state.games.find((n) => n.id === g.id)?.running,
    )
  )
    refreshAfterExit()
  db = state
  if (!mini) updateSaveNotice()
  if (!mini && steamChanged) {
    nav()
    if (!db.steam.id) steamMode = ''
  }
  if (!mini && !startupSync) {
    startupSync = true
    setInterval(() => {
      if (db.steam.id && !steamTask && !pending && !modal) syncSteam('sync', '', true)
    }, 900000)
    if (db.steam.id)
      setTimeout(() => {
        if (db.steam.id && !steamTask) syncSteam('sync', '', true)
      }, 1200)
  }
  window.hotkeyFailed = failed
  document.documentElement.style.setProperty('--accent', db.accent)
  const structure = JSON.stringify([
    db.track,
    db.auto_guides,
    db.steam,
    db.sessions.length,
    db.motion,
    db.scene,
    db.player,
    db.appearance,
    db.gallery,
    db.games.map((g) => [
      g.id,
      g.name,
      g.hidden,
      g.favorite,
      g.last,
      g.running,
      g.custom,
      g.cover,
      g.banner,
      g.in_library,
      g.dir,
      g.steam_minutes,
      g.steam_offset,
      g.steam_last,
      g.save,
      g.save_auto,
      g.album,
      g.shots.length,
      g.backups.length,
    ]),
  ])
  const changed = structure !== oldStructure
  oldStructure = structure
  if (refreshAfter && !pending && !mini) {
    revision++
    if (modal === 'edit') {
      const name = $('#name').value,
        args = $('#args').value
      edit()
      $('#name').value = name
      $('#args').value = args
    }
    if (!changed) render()
    refreshAfter = ''
  }
  if (!mini) photosImported()
  if (mini) {
    helper(changed && !dirty && document.activeElement !== $('#memo'))
    return
  }
  if (changed || (tab === 1 && historyRange !== 2 && !padMode) || !main.children.length) {
    closeMenu()
    const field = document.activeElement === $('#managerSearch') ? '#managerSearch' : '#query'
    const saveCursor =
      $(field) === document.activeElement ? [$(field).selectionStart, $(field).selectionEnd] : null

    render()
    if (saveCursor && $(field)) {
      $(field).focus({ preventScroll: true })
      $(field).setSelectionRange(...saveCursor)
    }
  } else if (tab === 2 && !padMode) {
    for (const button of $$('#gameList button')) {
      const g = game(button.dataset.val)
      if (g && !g.save) button.querySelector('small').innerHTML = saveStatus(g)
    }
  } else if (tab === 0 && !padMode) {
    if (db.track) {
      if (featureID && game(featureID)?.running && $('.hero .gameInfo'))
        $('.hero .gameInfo').textContent = '正在运行　·　累计 ' + dur(playTime(game(featureID)))
      const n = $('.stats button:last-child')
      if (n) n.innerHTML = ico('clock') + totalLabel()
      $$('.card.active small span').forEach(
        (e) => (e.textContent = '运行中 · ' + dur(game(e.closest('.card').dataset.id).seconds)),
      )
      const last = $('#resume .last')
      if (last && game(last.dataset.val)?.running)
        last.querySelector('small').textContent = '运行中 · ' + dur(game(last.dataset.val).seconds)
    }
  }
  if (modal === 'details' && !game(selected)) {
    hide()
    return
  }
  if (modal === 'details') {
    if (changed) details(selected)
    else if (game(selected)?.running) $('#detailTime').textContent = dur(game(selected).seconds)
  }
  if (modal === 'settings' && changed) settings()
  if (modal === 'steam' && steamChanged && steamTask === '') steamPanel()
}
let refreshAfter = ''
function act(action, val, anchor) {
  const data = { id: val || selected }
  if (spaceAction(action, val)) return
  switch (action) {
    case 'guideAssistant':
      send('guideAssistant', { id: val })
      break
    case 'helperTools':
      helperTab('tools')
      break
    case 'helperGuides':
      helperTab('guides')
      break
    case 'guideLookup':
      if (selected && searchingGuide !== selected) {
        searchingGuide = selected
        send('guideSearch', { id: selected })
        updateGuideView()
      }
      break
    case 'openGuide':
      send('openGuide', { id: selected, index: Number(val) })
      break
    case 'autoGuides':
      job(action, { on: !db.auto_guides })
      break
    case 'steamPanel':
      steamError = ''
      steamPanel()
      break
    case 'bindClient':
      syncSteam('client')
      break
    case 'bindBrowser':
      syncSteam('browser')
      break
    case 'steamSync':
      if (steamTask) steamPanel()
      else syncSteam('sync')
      break
    case 'keySync': {
      const key = $('#steamKey').value.trim()
      if (!/^[0-9a-f]{32}$/i.test(key)) return toast('请输入 32 位 Web API Key')
      syncSteam('key', key)
      break
    }
    case 'openSteam':
    case 'steamKeyPage':
    case 'cancelSteam':
      send(action)
      break
    case 'showSteam':
      platform = ''
      query = ''
      filter = 0
      steamMode = 'synced'
      go(0)
      break
    case 'unlink':
      modal = 'confirm'
      dialog(
        '解除 Steam 绑定',
        `<p>移除账号、已保存的密钥和同步时长。仅来自 Steam 的未安装游戏会从列表隐藏。本地游玩记录、存档和备份不受影响。</p><div class="actions"><div class="space"></div>${btn('steamPanel', '', '取消')}${btn('unlinkSteam', '', '解除绑定', '', 'danger')}</div>`,
      )
      break
    case 'unlinkSteam':
      job('unlinkSteam')
      break
    case 'steamMode':
      steamMode = val
      library()
      findTop()
      break
    case 'install':
      job('steamInstall', data)
      break
    case 'findSaves':
      $('#suggestions').hidden = false
      lookup()
      break
    case 'adoptSave':
      adopt(val)
      break
    case 'applySave':
      job('adoptSave', { id: selected, token: val })
      break
    case 'showSave':
      job('showSave', { id: selected, token: val })
      break
    case 'details':
      if (game(data.id)) details(data.id)
      break
    case 'cycle':
      popup(
        '<small>最近游玩</small>' +
          recent()
            .map((g, i) =>
              btn(
                'chooseRecent',
                g.id === (featureID || recent()[0]?.id) ? 'check' : '',
                g.name,
                g.name,
                g.id === (featureID || recent()[0]?.id) ? 'lit' : '',
                g.id,
              ),
            )
            .join(''),
        anchor,
      )
      break
    case 'chooseRecent':
      showFeatured(val)
      break
    case 'range':
      historyRange = Number(val)
      historyPage()
      main.scrollTop = 0
      break
    case 'more':
      cardMenu(val, anchor)
      break
    case 'filters':
      options(anchor)
      break
    case 'step':
      step(Number(val))
      break
    case 'selectGame':
      selected = val
      lastPicked = val
      $$('#gameList button').forEach((b) => {
        b.classList.toggle('chosen', b.dataset.val === val)
        b.querySelector('svg')?.remove()
      })
      anchor.insertAdjacentHTML('beforeend', ico('right', 16))
      workspace()
      $('#workspace').scrollTop = 0
      break
    case 'sortBy':
      sort = Number(val)
      remember('sort', sort)
      library()
      findTop()
      break
    case 'platform':
      platform = val
      library()
      findTop()
      break
    case 'clearSearch':
      query = ''
      $('#query').value = ''
      grid()
      $('#query').focus({ preventScroll: true })
      findTop()
      break
    case 'resetFilter':
      steamMode = ''
      platform = ''
      query = ''
      filter = 0
      library()
      findTop()
      break
    case 'fold':
      collapsed = !collapsed
      remember('collapsed', +collapsed)
      main.scrollTop = 0
      library()
      break
    case 'tab':
      go(Number(val))
      break
    case 'settings':
      settings()
      break
    case 'filter':
      filter = Number(val)
      if (anchor?.closest('.hero')) {
        steamMode = ''
        platform = ''
        query = ''
      }
      library()
      findTop()
      break
    case 'layout':
      layout = 1 - layout
      remember('layout', layout)
      const first = $$('.card').find(
        (c) => c.getBoundingClientRect().bottom > $('.shelf .bar').getBoundingClientRect().bottom,
      )
      const sticky = main.scrollTop >= $('.hero').offsetHeight
      library()
      if (first && sticky) $('#grid [data-id="' + first.dataset.id + '"]')?.scrollIntoView({ block: 'start' })
      break
    case 'dismiss':
      hide()
      break
    case 'drag':
    case 'min':
    case 'max':
    case 'close':
    case 'assistant':
    case 'pad':
      send(action)
      break
    case 'favorite':
    case 'launch':
    case 'add':
    case 'backup':
    case 'saveDir':
    case 'open':
    case 'scan':
      job(action, data)
      break
    case 'hide':
      if (modal !== 'settings') hide()
      job(action, data)
      break
    case 'saves':
      selected = data.id
      go(2)
      break
    case 'shots':
      selected = data.id
      go(3)
      break
    case 'edit':
      selected = data.id
      edit()
      break
    case 'saveEdit':
      if (!$('#name').value.trim()) return toast('请输入游戏名')
      job('edit', { id: selected, name: $('#name').value, args: $('#args').value })
      details(selected)
      break
    case 'tracking':
      job(action, { on: !db.track })
      break
    case 'clear':
    case 'restore':
      confirmAction(action, val)
      break
    case 'doRestore':
      job('restore', { id: selected, stamp: Number(val) })
      break
    case 'clearHistory':
      job(action)
      break
    case 'root':
    case 'backupFolder':
    case 'albumFolder':
      job('open', {
        id: selected,
        kind: { root: 'root', backupFolder: 'backup', albumFolder: 'album' }[action],
      })
      break
    case 'cover':
    case 'resetCover':
    case 'refresh':
    case 'album':
    case 'watch':
    case 'resetWatch':
      if (!pending) {
        refreshAfter = action
        job(action, { id: selected })
      }
      break
    case 'photo':
      photo(Number(val))
      break
    case 'prev':
      photo(albumIndex - 1)
      break
    case 'next':
      photo(albumIndex + 1)
      break
    case 'note':
      if (!pending) {
        pendingNote = $('#memo').value
        job('note', { id: selected, text: pendingNote })
      }
      break
    case 'timer':
    case 'stop': {
      const secs = Math.round(Number($('#minutes').value) * 60)
      if (action === 'timer' && (!secs || secs < 60 || secs > 43200)) return toast('请输入 1 到 720 分钟')
      alarm = false
      job('alarm', { end: action === 'timer' ? Math.floor(Date.now() / 1000) + secs : 0 })
      break
    }
    case 'selectPad':
      if (focusIndex === Number(val)) job('launch', { id: games()[focusIndex].id })
      else {
        focusIndex = Number(val)
        focusGame()
      }
      break
  }
}
document.addEventListener('click', (e) => {
  const b = e.target.closest('[data-do]'),
    card = e.target.closest('.card')
  if (!menu.hidden && !menu.contains(e.target) && (menuAnchor === b || card || b?.dataset.do === 'launch')) {
    closeMenu()
    return
  }
  closeMenu()
  if (b) act(b.dataset.do, b.dataset.val, b)
  else if (e.target.closest('.search')) e.target.closest('.search').querySelector('input').focus()
  else if (card) details(card.dataset.id)
  else if (e.target === layer) studio?.full ? endReview() : hide()
})
document.addEventListener('mousedown', (e) => {
  if (e.button === 0 && e.target.closest('header') && !e.target.closest('button'))
    send(e.detail === 2 ? 'max' : 'drag')
})
document.addEventListener('change', (e) => {
  const el = e.target
  if (el.id === 'gamePicker') {
    if (mini && dirty) {
      send('note', { id: selected, text: $('#memo').value })
      dirty = false
    }
    selected = el.value
    if (mini) helper(true)
    else manager()
  }
})
document.addEventListener('input', (e) => {
  if (modal === 'profile') {
    onStudioInput(e.target)
    return
  }
  if (e.target.id === 'query') {
    query = e.target.value
    grid()
    findTop()
  }
  if (e.target.id === 'managerSearch') {
    managerQuery = e.target.value
    managerList()
    $('#gameList').scrollTop = 0
  }
  if (e.target.id === 'linkedOnly') {
    linkedOnly = e.target.checked
    managerList()
  }
  if (e.target.id === 'minutes') helperMinutes = Math.max(1, Math.min(720, Number(e.target.value) || 25))
  if (e.target.id === 'memo') dirty = true
})
document.addEventListener(
  'error',
  (e) => {
    if (e.target.matches?.('.art img')) e.target.remove()
  },
  true,
)
document.addEventListener('contextmenu', (e) => {
  if (!e.target.matches('input,textarea')) e.preventDefault()
  const card = e.target.closest('.card')
  if (card) cardMenu(card.dataset.id, card, e.clientX, e.clientY)
})
document.addEventListener('keydown', (e) => {
  if (e.isComposing) return
  if (!menu.hidden) {
    if (e.key === 'Escape') {
      e.preventDefault()
      closeMenu(true)
      return
    }
    if (['ArrowDown', 'ArrowUp', 'Tab'].includes(e.key)) {
      e.preventDefault()
      const options = $$('#menu button')
      const by = e.key === 'ArrowUp' || e.shiftKey ? -1 : 1
      options[(options.indexOf(document.activeElement) + options.length + by) % options.length].focus()
      return
    }
  }
  if (modal) {
    if (e.key === 'Tab') {
      const buttons = $$('#layer button,#layer input,#layer select,#layer textarea').filter(
        (b) => !b.disabled && b.getClientRects().length > 0,
      )
      const i = buttons.indexOf(document.activeElement)
      if (e.shiftKey && i <= 0) {
        e.preventDefault()
        buttons.at(-1).focus()
      } else if (!e.shiftKey && i === buttons.length - 1) {
        e.preventDefault()
        buttons[0].focus()
      }
    }
    if (e.key === 'Escape') {
      if (studio?.full) endReview()
      else hide()
      return
    }
    if (modal === 'details' && ['ArrowRight', 'ArrowLeft'].includes(e.key))
      step(e.key === 'ArrowRight' ? 1 : -1)
    if (modal === 'photo' && ['ArrowRight', 'ArrowLeft'].includes(e.key))
      photo(albumIndex + (e.key === 'ArrowRight' ? 1 : -1))
    if (e.key === 'Enter' && e.target.matches('input') && modal === 'edit') act('saveEdit')
    return
  }
  if (e.key === 'F11' && !mini) {
    e.preventDefault()
    send('pad')
    return
  }
  if (!mini && !padMode && !modal && tab === 0 && !e.target.matches('input,select,textarea,button')) {
    if (e.key === 'Escape' && featureID) {
      act('homeScene')
      return
    }
    if (!collapsed && !query && !e.target.closest('.card') && ['ArrowLeft', 'ArrowRight'].includes(e.key)) {
      e.preventDefault()
      if (featureID) act('homeScene')
      showSlide(slideIndex + (e.key === 'ArrowLeft' ? -1 : 1))
      return
    }
  }
  if (padMode) {
    const code = {
      ArrowLeft: 4,
      ArrowRight: 8,
      ArrowUp: 1,
      ArrowDown: 2,
      Enter: 4096,
      Escape: 8192,
      y: 32768,
    }[e.key]
    if (code) {
      e.preventDefault()
      window.pad(code)
    }
    return
  }
  if (e.key === 'Escape') {
    if (mini) send('close')
    else if ($('#query') && query) act('clearSearch')
    else if ($('#managerSearch') && managerQuery) {
      $('#managerSearch').value = managerQuery = ''
      managerList()
    } else document.activeElement.blur()
  }
  if (e.target.id === 'query' && ['Enter', 'ArrowDown'].includes(e.key)) {
    e.preventDefault()
    const card = $('.card')
    if (card) {
      card.focus()
      if (e.key === 'Enter') details(card.dataset.id)
    }
    return
  }
  if (e.target.id === 'managerSearch' && ['Enter', 'ArrowDown'].includes(e.key)) {
    e.preventDefault()
    const first = $('#gameList button')
    first?.focus()
    if (e.key === 'Enter') first?.click()
    return
  }
  if (e.target.closest('#gameList') && ['ArrowUp', 'ArrowDown'].includes(e.key)) {
    e.preventDefault()
    const choices = $$('#gameList button')
    const next = choices[choices.indexOf(e.target) + (e.key === 'ArrowUp' ? -1 : 1)]
    next?.focus()
    return
  }
  if (e.target.matches('.card') && e.key.startsWith('Arrow')) {
    const cards = $$('.card'),
      i = cards.indexOf(e.target)
    const cols = layout ? 1 : getComputedStyle($('#grid')).gridTemplateColumns.split(' ').length
    const next = cards[i + { ArrowRight: 1, ArrowLeft: -1, ArrowUp: -cols, ArrowDown: cols }[e.key]]
    e.preventDefault()
    if (next) {
      next.focus({ preventScroll: true })
      next.scrollIntoView({ block: 'nearest' })
    }
  }
  if (e.target.matches('.card') && e.key === 'F10' && e.shiftKey) {
    e.preventDefault()
    cardMenu(e.target.dataset.id, e.target)
  }
  if (e.key === 'Enter' && e.target.matches('.card')) details(e.target.dataset.id)
  if (e.ctrlKey && e.key === 'f' && !modal && !mini) {
    e.preventDefault()
    closeMenu()
    if (tab === 1) go(0)
    const field = $('#query') || $('#managerSearch')
    field?.focus({ preventScroll: true })
    field?.select()
  }
  if (e.ctrlKey && e.key === 's' && mini) {
    e.preventDefault()
    act('note')
  }
})
if (mini) {
  document.body.classList.add('mini')
  setInterval(updateClock, 500)
}
main.addEventListener(
  'scroll',
  () => {
    closeMenu()
    markScroll()
  },
  { passive: true },
)
window.addEventListener('resize', () => {
  closeMenu()
  markScroll()
})
window.addEventListener('blur', () => closeMenu())
if (!mini) setInterval(pulse, 1000)
nav()
send('ready')
