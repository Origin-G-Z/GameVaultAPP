'use strict'
const $ = (s) => document.querySelector(s),
  $$ = (s) => Array.from(document.querySelectorAll(s))
const main = $('#main'),
  layer = $('#layer'),
  header = $('#header'),
  mini = location.pathname === '/mini'
const icons = {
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
  `<button data-do="${act}" data-val="${esc(val)}" title="${esc(title || label)}" class="${cls}">${key ? ico(key) : ''}${esc(label)}</button>`
const send = (action, extra = {}) => window.ipc.postMessage(JSON.stringify({ action, ...extra }))
const tabNames = ['游戏库', '游玩记录', '存档管理', '回忆相册'],
  tabIcons = ['lib', 'time', 'save', 'photos']
const game = (id) => db.games.find((g) => g.id === id),
  all = () => db.games.filter((g) => !g.hidden)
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
const html = (node, str) => {
  if (node.innerHTML !== str) node.innerHTML = str
}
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
  document.body.classList.remove('busy')
  if (msg) toast(msg)
  if (refreshAfter && (!msg || msg.includes('失败'))) refreshAfter = ''
  if (msg && !msg.includes('失败') && modal === 'confirm') hide()
  if (mini && pendingNote !== null) {
    if (msg && !msg.includes('失败') && pendingNote === $('#memo')?.value) dirty = false
    pendingNote = null
  }
}
function job(action, extra = {}) {
  if (pending) return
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
 ${btn('assistant', 'helper', '', '随行助手 · Ctrl + Shift + G')}${btn('pad', 'pad', '', '全屏手柄模式 · F11')}${btn('settings', 'gear', '', '设置')}
 <div class="divider"></div>${btn('min', 'min', '', '最小化')}${btn('max', 'max', '', '最大化 / 还原')}${btn('close', 'close', '', '退出')}`
}
function logo() {
  return '<svg class="logo" width="34" height="34" viewBox="0 0 32 32"><path fill="currentColor" d="M7 3h25l-1.6 6H11.8l-3.4 14h12.2l1-4H15l1.4-6h13L25 29H.5z"/></svg>'
}
function hero() {
  let h = new Date().getHours(),
    greet = h < 5 ? '夜深了' : h < 11 ? '早上好' : h < 14 ? '中午好' : h < 18 ? '下午好' : '晚上好'
  let gs = all(),
    sec = gs.reduce((s, g) => s + g.seconds, 0)
  return `<section class="hero ${esc(db.scene)} ${db.motion ? 'moving' : ''}">
 <div class="view" style="background-image:${db.wall ? 'url(/wall?v=' + revision + '),' : ''}url(/ridge)"></div><div class="shade"></div>
 <div class="dust">${Array.from({ length: 14 }, (_, i) => `<i style="--n:${i};left:${i * 7 + 2}%;top:${25 + ((i * 31) % 74)}%"></i>`).join('')}</div>
 <div class="intro"><div class="kicker"><i></i> PERSONAL SPACE</div>
 <h1>${greet}，${esc(db.player)}<em>.</em></h1>
 <div class="stats">${[
   ['lib', gs.length, '已收录'],
   ['star', gs.filter((g) => g.favorite).length, '已收藏'],
   ['clock', db.track || sec ? (sec / 3600).toFixed(1) : '—', '游玩时长 / h'],
 ]
   .map(([k, v, l]) => `<div>${ico(k, 19)}<b>${v}</b><span>${l}</span></div>`)
   .join('')}</div></div>
 ${btn('profile', 'brush', '装扮空间', '', 'decor')}</section>`
}
function games() {
  let gs = all().filter(
    (g) =>
      (!filter || g.favorite) &&
      [g.name, g.platform, g.dir.split(/[\\/]/).pop()].join(' ').toLowerCase().includes(query.toLowerCase()),
  )
  return gs.sort(
    (a, b) =>
      Number(!!b.running) - Number(!!a.running) ||
      [b.last - a.last, a.name.localeCompare(b.name, 'zh-CN'), b.seconds - a.seconds][sort],
  )
}
function art(g) {
  return `<div class="art"><div class="fallback"><span>${esc(g.name)}</span></div>${g.custom || g.cover ? `<img draggable="false" loading="lazy" alt="" src="/cover/${g.id}?v=${revision}">` : ''}</div>`
}
function card(g, i) {
  return `<article class="card ${g.running ? 'active' : ''}" data-id="${g.id}" data-idx="${i}" tabindex="0" title="${esc(g.name)}">
 <div class="poster">${art(g)}<span class="platform">${ico(g.platform === 'Steam' ? 'steam' : 'pad', 15)}${g.platform}</span>
 ${btn('favorite', 'star', '', '收藏', g.favorite ? 'fav yes' : 'fav', g.id)}
 ${btn('launch', 'play', g.running ? '运行中' : '启动', '', 'quick', g.id)}</div>
 <div class="caption"><strong>${esc(g.name)}</strong><small>${g.running ? '● 运行中' : g.seconds ? dur(g.seconds) : g.last ? '上次启动 ' + new Date(g.last * 1000).toLocaleDateString('zh-CN') : '尚未启动'}</small></div>
 </article>`
}
function empty(k, title, hint, button = '') {
  return `<div class="empty">${ico(k, 36)}<h3>${title}</h3><p>${hint}</p>${button}</div>`
}
function grid() {
  let list = games()
  $('#grid').innerHTML =
    list.map(card).join('') ||
    empty(
      'lib',
      query ? '未找到匹配的游戏' : filter ? '还没有收藏' : '添加第一款游戏',
      query
        ? '试试其他名称或平台'
        : filter
          ? '点击封面右上角的星标即可收藏'
          : '启动时会自动扫描，也可以手动选择游戏程序。',
      !query && !filter ? btn('add', 'plus', '添加游戏', '', 'primary') : '',
    )
  $('#count').textContent = clip(list.length, 2)
}
function library() {
  main.innerHTML =
    hero() +
    `<section class="shelf"><div class="bar">
 <h2>我的游戏 <small id="count"></small></h2>
 <div class="seg">${btn('filter', '', '全部', '', !filter ? 'on' : '', 0)}${btn('filter', 'star', '收藏', '', filter ? 'on' : '', 1)}</div>
 <div class="space"></div>
 <label class="search">${ico('search', 17)}<input id="query" value="${esc(query)}" placeholder="搜索游戏" maxlength="90"></label>
 <label class="sort" title="排序方式">${ico('sort')}<select id="sort">${['最近启动', '名称排序', '游玩时长'].map((s, i) => `<option value="${i}" ${sort === i ? 'selected' : ''}>${s}</option>`).join('')}</select></label>
 ${btn('layout', layout ? 'grid' : 'list', '', layout ? '网格视图' : '列表视图', 'tool')}
 <div class="divider"></div>${btn('scan', 'scan', '', '重新扫描游戏', 'tool')}${btn('add', 'plus', '添加游戏', '', 'primary')}
 </div><div id="grid" class="${layout ? 'rows' : ''}"></div></section>`
  grid()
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
  const history = db.sessions.slice().reverse()
  const total = history.reduce((a, s) => a + s.seconds, 0)
  page(`<div class="block privacy"><div><h3>${db.track ? '正在记录游戏时长' : '未授权记录游戏时长'}</h3>
 <p>仅在 GameVault 打开且授权时检查运行中的程序，匹配游戏路径。只在本机保存匹配到的进程名和时间。</p></div>
 ${btn('tracking', db.track ? 'close' : 'clock', db.track ? '停止记录' : '授权并开启', '', db.track ? '' : 'primary')}</div>
 <div class="subbar">共 ${history.length} 次游玩　·　${dur(total)}<div class="space"></div>${history.length ? btn('clear', '', '清空记录') : ''}</div>
 ${history.length ? history.map((s) => `<div class="line"><b>${esc(game(s.id)?.name || '已隐藏的游戏')}</b><code>${esc(s.process)}</code><span>${date(s.start)}</span><strong>${dur(s.seconds)}</strong></div>`).join('') : empty('time', '还没有游玩记录', '授权后启动游戏，实际进程运行时才会开始计时。')}`)
}
function manager() {
  const gs = all()
  if (!gs.length) {
    page(
      empty('lib', '游戏库为空', '请先在游戏库里添加游戏。', btn('add', 'plus', '添加游戏', '', 'primary')),
    )
    return
  }
  if (!gs.some((g) => g.id === selected)) selected = gs[0].id
  const g = game(selected),
    save = tab === 2,
    dir = save ? g.save : g.album
  const actions =
    picker(g.id) +
    btn(
      save ? 'saveDir' : 'album',
      'folder',
      dir ? '更换目录' : save ? '指定存档目录' : '关联截图目录',
      '',
      dir ? '' : 'primary',
    ) +
    (dir
      ? save
        ? btn('backup', 'save', '立即备份', '', 'primary')
        : btn('refresh', 'scan', '刷新', '', 'primary')
      : '')
  let content = dir
    ? `<div class="subbar"><code>${esc(dir)}</code><div class="space"></div>${save && g.backups.length ? btn('backupFolder', 'folder', '打开备份位置') : !save ? btn('albumFolder', 'folder', '打开目录') : ''}</div>`
    : ''
  if (save) {
    content += g.backups.length
      ? g.backups
          .map(
            (b) =>
              `<div class="line"><b>${b.safety ? '恢复前自动备份' : '手动备份'}</b><span>${date(b.stamp / 1000)}</span><code title="${esc(b.source)}">${(b.size / 1048576).toFixed(2)} MB</code>${b.source === g.save ? btn('restore', 'time', '恢复', '', '', b.stamp) : '<small>原目录已变更</small>'}</div>`,
          )
          .join('')
      : empty(
          'save',
          '尚无备份',
          dir ? '关闭游戏后点击「立即备份」，生成独立副本。' : '选择这款游戏的存档文件夹，备份将保存在本机。',
        )
  } else {
    content += g.shots.length
      ? `<div class="photos">${g.shots.map((p, i) => `<button data-do="photo" data-val="${i}" title="${esc(p)}"><img loading="lazy" src="/shot/${g.id}/${i}?v=${revision}" alt="${esc(p.split(/[\\/]/).pop())}"></button>`).join('')}</div>`
      : empty(
          'photos',
          '相册里还没有截图',
          dir
            ? '未找到支持的图片，放入截图后可点击刷新。'
            : '按游戏关联截图目录，图片按修改时间排列，原文件保留在原处。',
        )
  }
  page(content, actions)
}
function dialog(title, body, cls = '') {
  layer.hidden = false
  layer.innerHTML = `<section class="dialog ${cls}"><div class="title"><h2>${esc(title)}</h2><div class="space"></div>${btn('dismiss', 'close', '', '关闭')}</div>${body}</section>`
}
function hide() {
  modal = ''
  layer.hidden = true
  layer.innerHTML = ''
}
function details(id) {
  selected = id
  modal = 'details'
  const g = game(id)
  dialog(
    '游戏详情',
    `<div class="detail"><div>${art(g)}${btn('cover', 'photos', '更换封面')}${g.custom ? btn('resetCover', '', '还原封面') : ''}</div>
 <div><div class="subbar"><span class="badge">${g.platform}</span><div class="space"></div>${btn('favorite', 'star', g.favorite ? '已收藏' : '收藏', '', g.favorite ? 'yes' : '', g.id)}</div>
 <h3>${esc(g.name)}</h3><p>${g.running ? '运行中 · ' + esc(g.running) : '上次启动　' + date(g.last)}<br>累计游玩　${dur(g.seconds)}</p>
 <div class="actions">${btn('launch', 'play', g.running ? '正在运行' : '启动游戏', '', 'primary', id)}${btn('edit', 'gear', '启动设置')}</div>
 <div class="actions">${btn('saves', 'save', '存档')}${btn('shots', 'photos', '截图')}${btn('open', 'folder', '目录')}</div></div></div>`,
    'wide',
  )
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
function profile() {
  modal = 'profile'
  dialog(
    '装扮空间',
    `<div class="sample ${esc(db.scene)}"><div class="view" style="background-image:${db.wall ? 'url(/wall?v=' + revision + '),' : ''}url(/ridge)"></div></div>
 <div class="actions">${btn('wall', 'photos', '本地背景')}${btn('resetWall', '', '恢复默认')}<div class="space"></div><label class="inline"><input type="checkbox" id="motion" ${db.motion ? 'checked' : ''}>动态场景</label></div>
 <label>玩家昵称<input id="player" maxlength="15" value="${esc(db.player)}"></label>
 <label>场景光线<select id="scene">${[
   ['day', '晴空'],
   ['dusk', '暮色'],
   ['night', '极夜'],
 ]
   .map(([k, n]) => `<option value="${k}" ${db.scene === k ? 'selected' : ''}>${n}</option>`)
   .join('')}</select></label>
 <div class="actions">${['#ffe52b', '#6affd5', '#ffa268', '#8fc6ff'].map((c) => `<input class="color" type="radio" name="accent" value="${c}" style="--c:${c}" ${db.accent === c ? 'checked' : ''}>`).join('')}<div class="space"></div>${btn('saveProfile', 'check', '应用', '', 'primary')}</div>`,
  )
}
function settings() {
  modal = 'settings'
  const hidden = db.games.filter((g) => g.hidden)
  dialog(
    '设置',
    `<div class="subbar"><b>进程与时长记录</b><div class="space"></div>${btn('tracking', db.track ? 'close' : 'clock', db.track ? '停止记录' : '授权并开启')}</div>
 <p>开启后仅在 GameVault 运行期间比对本机进程路径，记录匹配的游戏进程名、开始时间和时长，可随时关闭和清空。</p>
 <div class="subbar"><b>随行助手</b><div class="space"></div><kbd>${window.hotkeyFailed ? '快捷键被占用' : 'Ctrl + Shift + G'}</kbd></div>
 <div class="subbar"><b>全屏手柄模式</b><div class="space"></div><kbd>F11</kbd></div>
 <p>支持 XInput 手柄。用方向键或左摇杆选游戏，A 启动，Y 收藏，B 返回。</p>
 <div class="subbar"><b>本地数据</b><div class="space"></div>${btn('root', 'folder', '打开数据目录')}</div>
 <p>自动扫描 Steam、Epic 和部分 WeGame 游戏。其他游戏可手动添加。关闭主窗口将退出程序。</p>
 ${hidden.length ? '<h3>已隐藏的游戏</h3>' + hidden.map((g) => `<div class="subbar"><b>${esc(g.name)}</b><div class="space"></div>${btn('hide', '', '恢复', '', '', g.id)}</div>`).join('') : ''}
 <div class="version">GAMEVAULT　/　0.1.0　 PREVIEW</div>`,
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
let pendingNote = null
function helper(force = false) {
  if (!force && $('#memo')) {
    updateClock()
    return
  }
  if (!game(selected) || game(selected)?.hidden) selected = all().find((g) => g.running)?.id || ''
  let g = game(selected)
  main.innerHTML = `<section class="helper"><div id="alarmBox"></div>
 <div class="subbar"><b>倒计时</b><div class="space"></div><strong id="remaining"></strong></div>
 <div class="actions"><input id="minutes" value="25" type="number" min="1" max="720">分钟<div class="space"></div>${btn('timer', 'clock', '开始', '', 'primary')}${btn('stop', '', '停止')}</div>
 <div class="subbar"><b>随手记</b><div class="space"></div>${picker(selected, '通用笔记')}</div>
 <textarea id="memo" maxlength="12000" placeholder="记下任务进度、坐标或下一步计划…">${esc(g ? g.note : db.global_note)}</textarea>
 <div class="actions"><small>Ctrl + Shift + G　隐藏</small><div class="space"></div>${btn('note', 'check', '保存笔记', '', 'primary')}</div>
 <div class="shortcuts">${g ? btn('open', 'folder', '游戏目录') + (g.album ? btn('albumFolder', 'photos', '截图目录') : '') + (g.backups.length ? btn('backupFolder', 'save', '备份位置') : '') : '选择游戏后可快捷打开游戏、截图和备份目录'}</div></section>`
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
  updateClock()
  toast('倒计时结束，休息一下吧')
}
window.wake = () => {
  if (mini && !dirty) {
    selected = all().find((g) => g.running)?.id || selected
    helper(true)
  }
}
function render() {
  if (mini) {
    helper()
    return
  }
  const top = main.scrollTop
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
  hide()
  tab = t
  main.scrollTop = 0
  nav()
  render()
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
  $('#current').textContent = g ? (g.favorite ? '★  ' : '') + g.name : '暂无游戏'
  els.forEach((b, i) => b.classList.toggle('selected', i === focusIndex))
  els[focusIndex]?.scrollIntoView({ behavior: 'smooth', inline: 'center', block: 'nearest' })
}
window.controller = (on) => {
  padMode = on
  document.body.classList.toggle('pad', on)
  hide()
  if (on) {
    query = ''
    filter = 0
    focusIndex = 0
  }
  render()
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
  db = state
  window.hotkeyFailed = failed
  document.documentElement.style.setProperty('--accent', db.accent)
  const structure = JSON.stringify([
    db.track,
    db.motion,
    db.scene,
    db.player,
    db.wall,
    db.games.map((g) => [
      g.id,
      g.name,
      g.hidden,
      g.favorite,
      g.last,
      g.running,
      g.custom,
      g.cover,
      g.save,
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
    if (modal === 'profile') {
      $('.sample .view').style.backgroundImage =
        (db.wall ? 'url(/wall?v=' + revision + '),' : '') + 'url(/ridge)'
    }
    if (!changed) render()
    refreshAfter = ''
  }
  if (mini) {
    helper(changed && !dirty)
    return
  }
  if (changed || tab === 1 || !$('#main').children.length) {
    const focus = $('#query') === document.activeElement
    render()
    if (focus) $('#query')?.focus()
  } else if (tab === 0 && !padMode) {
    const n = $('.stats div:last-child b')
    if (n && db.track) n.textContent = (all().reduce((s, g) => s + g.seconds, 0) / 3600).toFixed(1)
    $$('.card.active small').forEach(
      (e) => (e.textContent = '● 运行中 · ' + dur(game(e.closest('.card').dataset.id).seconds)),
    )
  }
  if (modal === 'details') details(selected)
  if (modal === 'settings' && changed) settings()
}
let refreshAfter = ''
function act(action, val) {
  const data = { id: val || selected }
  switch (action) {
    case 'tab':
      go(Number(val))
      break
    case 'profile':
      profile()
      break
    case 'settings':
      settings()
      break
    case 'filter':
      filter = Number(val)
      library()
      break
    case 'layout':
      layout = 1 - layout
      library()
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
      go(2)
      break
    case 'shots':
      go(3)
      break
    case 'edit':
      edit()
      break
    case 'saveEdit':
      if (!$('#name').value.trim()) return toast('请输入游戏名')
      job('edit', { id: selected, name: $('#name').value, args: $('#args').value })
      details(selected)
      break
    case 'saveProfile':
      job('profile', {
        player: $('#player').value,
        accent: $('input[name=accent]:checked').value,
        motion: $('#motion').checked,
        scene: $('#scene').value,
      })
      hide()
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
    case 'wall':
    case 'resetWall':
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
  if (b) act(b.dataset.do, b.dataset.val)
  else if (card) details(card.dataset.id)
  else if (e.target === layer) hide()
})
document.addEventListener('mousedown', (e) => {
  if (e.button === 0 && e.target.closest('header') && !e.target.closest('button'))
    send(e.detail === 2 ? 'max' : 'drag')
})
document.addEventListener('change', (e) => {
  const el = e.target
  if (el.id === 'sort') {
    sort = Number(el.value)
    grid()
  }
  if (el.id === 'gamePicker') {
    if (mini && dirty) {
      send('note', { id: selected, text: $('#memo').value })
      dirty = false
    }
    selected = el.value
    if (mini) helper(true)
    else manager()
  }
  if (el.id === 'scene') $('.sample').className = 'sample ' + el.value
})
document.addEventListener('input', (e) => {
  if (e.target.id === 'query') {
    query = e.target.value
    grid()
  }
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
})
document.addEventListener('keydown', (e) => {
  if (e.key === 'F11' && !mini) {
    e.preventDefault()
    send('pad')
    return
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
    else hide()
  }
  if (e.key === 'Enter' && e.target.matches('.card')) details(e.target.dataset.id)
  if (modal === 'photo' && ['ArrowLeft', 'ArrowRight'].includes(e.key))
    photo(albumIndex + (e.key === 'ArrowLeft' ? -1 : 1))
  if (e.ctrlKey && e.key === 'f' && !modal && !mini) {
    e.preventDefault()
    go(0)
    $('#query').focus()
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
nav()
send('ready')
