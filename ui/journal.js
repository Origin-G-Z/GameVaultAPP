'use strict'

const progressNames = {
  '': '未设置',
  planned: '想玩',
  playing: '在玩',
  paused: '搁置',
  done: '已通关',
  perfect: '全成就',
  dropped: '弃坑',
}
let progressFilter = '*',
  lookupSerial = 0,
  savingCatalog = false
function progressTitle(g) {
  return Object.hasOwn(progressNames, g.status) ? progressNames[g.status] : progressNames['']
}
function progressMenu() {
  const counts = new Map()
  for (const g of all()) counts.set(g.status || '', (counts.get(g.status || '') || 0) + 1)
  return (
    '<small>游戏状态</small>' +
    [['*', '所有状态'], ...Object.entries(progressNames)]
      .map(([code, name]) =>
        btn(
          'byProgress',
          progressFilter === code ? 'check' : '',
          name + '　' + (code === '*' ? all().length : counts.get(code) || 0),
          '',
          progressFilter === code ? 'lit' : '',
          code,
        ),
      )
      .join('')
  )
}
function progressStrip(g) {
  return `<div class="progressStrip" role="group" aria-label="游戏状态"><b>游戏状态</b>${Object.entries(
    progressNames,
  )
    .map(
      ([code, name]) =>
        `<button data-do="setProgress" data-val="${code}" aria-pressed="${(g.status || '') === code}">${name}</button>`,
    )
    .join('')}</div>`
}
function tagsOf(m) {
  return [
    ...new Set(
      [m.genres, m.tags]
        .filter(Boolean)
        .join(',')
        .split(/[,，;；、\n]+/)
        .map((s) => s.trim())
        .filter(Boolean),
    ),
  ]
}
const metadataFields = [
  ['developer', '开发商'],
  ['publisher', '发行商'],
  ['released', '发行日期'],
  ['genres', '游戏类型'],
  ['tags', '我的标签'],
  ['description', '游戏简介'],
]
function catalogEditor() {
  const g = game(selected),
    m = g.metadata || {},
    steam = g.id.startsWith('steam')
  modal = 'catalog'
  lookupSerial++
  dialog(
    '编辑游戏资料',
    `<div class="catalogIntro">${art(g)}<div><small>${esc(g.platform)}　/　GAME DATA</small><h3>${esc(g.name)}</h3></div></div>
    <div class="lookupBox"><label>Steam AppID<input id="catalogApp" inputmode="numeric" maxlength="10" value="${esc(steam ? g.id.slice(5) : m.app || '')}" ${steam ? 'readonly' : ''} placeholder="选填数字 ID"></label>
    ${btn('lookupGameData', 'scan', '联网补全空项')}</div>
    <p id="catalogHint" role="status">仅向 Steam 商店查询此 AppID。保存后生效，不更改标题、路径或启动方式。</p>
    <div class="catalogFields">${metadataFields.map(([k, label]) => `<label>${label}${k === 'description' ? `<textarea maxlength="2000" id="info-description" rows="4">${esc(m.description || '')}</textarea>` : `<input id="info-${k}" maxlength="${k === 'released' ? 60 : 180}" placeholder="${k === 'tags' ? '用逗号分隔，如 双人、剧情' : '选填'}" value="${esc(m[k] || '')}">`}</label>`).join('')}
    <label>个人评分<select id="catalogRating">${Array.from({ length: 11 }, (_, n) => `<option value="${n}" ${(m.rating || 0) === n ? 'selected' : ''}>${n ? n + ' / 10' : '未评分'}</option>`).join('')}</select></label></div>
    <div class="actions">${btn('backPanel', 'left', '返回详情')}<div class="space"></div>${btn('saveCatalog', 'check', '保存资料', '', 'primary')}</div>`,
    'catalogEditor',
  )
}
window.catalogResult = (serial, data, error) => {
  if (modal !== 'catalog' || serial !== lookupSerial) return
  const b = $('[data-do="lookupGameData"]')
  b.disabled = false
  $('#catalogApp').disabled = false
  let n = 0
  if (data)
    for (const [key] of metadataFields) {
      const field = $('#info-' + key)
      if (!field.value.trim() && data[key]) {
        field.value = data[key].slice(0, field.maxLength)
        n++
      }
    }
  $('#catalogHint').textContent =
    error || (n ? '已补全 ' + n + ' 项，请核对后保存。' : '没有可补全的空项，原有内容已保留。')
}
function gameDossier(g) {
  const m = g.metadata || {},
    tags = tagsOf(m)
  const recentPlays = db.sessions.filter((s) => s.id === g.id && s.seconds).sort((a, b) => b.start - a.start)
  const facts = [
    ['开发商', m.developer],
    ['发行商', m.publisher],
    ['发行日期', m.released],
    ['个人评分', m.rating ? m.rating + ' / 10' : ''],
  ].filter(([, v]) => v)
  return `<div class="dossier">
    <section><div class="journalHeading"><b>游戏资料</b><div class="space"></div>${btn('editCatalog', 'edit', '编辑资料')}</div>
    <div class="genreList">${tags.map((t) => btn('tagSearch', '', t, '在游戏库搜索 ' + t, '', t)).join('')}</div>
    ${m.description ? `<p class="synopsis">${esc(m.description)}</p>` : !facts.length && !tags.length ? '<p>添加简介、类型与评分，也可以在编辑资料时从 Steam 补全。</p>' : ''}
    ${facts.map(([label, text]) => `<div class="dossierLine"><small>${label}</small><span>${esc(text)}</span></div>`).join('')}
    </section><section><div class="journalHeading"><b>近期游玩</b><div class="space"></div>${btn('gameCalendar', 'time', '查看热力图', '', '', g.id)}</div>
    ${
      recentPlays
        .slice(0, 3)
        .map(
          (s) =>
            `<div class="dossierLine"><small>${date(s.start)}</small><span>${dur(s.seconds)}</span></div>`,
        )
        .join('') || '<p>记录第一局后，这里会显示每次游玩的开始时间和时长。</p>'
    }
    ${g.note ? `<p class="logExcerpt">${esc(g.note)}</p>` : ''}</section></div>`
}

const localDay = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate())
const plusDays = (d, n) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n)
const dayId = (d) =>
  d.getFullYear() +
  '-' +
  String(d.getMonth() + 1).padStart(2, '0') +
  '-' +
  String(d.getDate()).padStart(2, '0')
function dailyTotals(records, first, until, only = '') {
  const result = new Map()
  for (const s of records) {
    if (only && s.id !== only) continue
    let point = Math.max(+first, s.start * 1000)
    const end = Math.min(+until, (s.start + s.seconds) * 1000)
    while (point < end) {
      const d = new Date(point),
        key = dayId(d),
        stop = Math.min(end, +plusDays(d, 1))
      if (stop <= point) break
      if (!result.has(key)) result.set(key, { seconds: 0, byGame: new Map() })
      const day = result.get(key),
        seconds = (stop - point) / 1000
      day.seconds += seconds
      day.byGame.set(s.id, (day.byGame.get(s.id) || 0) + seconds)
      point = stop
    }
  }
  return result
}
let heatGame = '',
  heatYear = 0,
  heatSelected = '',
  heatData = new Map(),
  lastHeatTick = 0
function intensity(n) {
  return !n ? 0 : n < 1800 ? 1 : n < 3600 ? 2 : n < 10800 ? 3 : 4
}
function heatDetail() {
  const entry = heatData.get(heatSelected)
  if (!entry) return `<span>${heatSelected}</span><small>当天没有游玩记录</small>`
  return `<span>${heatSelected}　<b>${dur(entry.seconds)}</b></span>${[...entry.byGame]
    .sort((a, b) => b[1] - a[1])
    .map(([id, seconds]) => {
      const g = game(id)
      return g && !g.hidden
        ? btn('details', '', g.name + ' · ' + dur(seconds), '查看 ' + g.name, '', id)
        : `<small>已隐藏的游戏 · ${dur(seconds)}</small>`
    })
    .join('')}`
}
function calendarBody() {
  const today = localDay(new Date())
  const years = new Set(),
    ids = new Set()
  for (const s of db.sessions) {
    if (!s.seconds) continue
    const a = new Date(s.start * 1000).getFullYear(),
      b = new Date((s.start + s.seconds - 1) * 1000).getFullYear()
    for (let y = Math.max(1970, a); y <= Math.min(today.getFullYear(), b); y++) years.add(y)
    ids.add(s.id)
  }
  if (!years.has(heatYear)) heatYear = 0
  if (heatGame && !game(heatGame)) heatGame = ''
  const start = heatYear ? new Date(heatYear, 0, 1) : plusDays(today, -364)
  const end = heatYear ? new Date(heatYear + 1, 0, 1) : plusDays(today, 1)
  const first = plusDays(start, -((start.getDay() + 6) % 7))
  heatData = dailyTotals(db.sessions, start, Math.min(+end, +plusDays(today, 1)), heatGame)
  const days = [],
    months = []
  let longest = 0,
    streak = 0,
    total = 0,
    recentDay = ''
  for (let d = first; d < end; d = plusDays(d, 1)) {
    const key = dayId(d),
      n = heatData.get(key)?.seconds || 0
    if (d >= start && d <= today && d.getDay() === 1 && d.getDate() <= 7)
      months.push([days.length / 7 + 1, d.getMonth() + 1])
    if (d < start || d > today) {
      days.push(null)
      continue
    }
    if (n) recentDay = key
    streak = n ? streak + 1 : 0
    longest = Math.max(longest, streak)
    total += n
    const label = key + ' · ' + (n ? dur(n) : '无记录')
    days.push({ key, label, n })
  }
  if (heatSelected < dayId(start) || heatSelected >= dayId(end) || heatSelected > dayId(today))
    heatSelected = recentDay || dayId(new Date(Math.min(+today, +plusDays(end, -1))))
  const cols = Math.ceil(days.length / 7)
  lastHeatTick = Date.now()
  const options = all()
    .filter((g) => ids.has(g.id) || heatGame === g.id)
    .sort((a, b) => a.name.localeCompare(b.name, 'zh-CN'))
  return `<div class="journalHeading"><b>游玩热力图</b><small>PLAY CALENDAR</small><div class="space"></div>
    <select aria-label="按游戏查看热力图" id="heatGame"><option value="">全部游戏</option>${options.map((g) => `<option value="${g.id}" ${heatGame === g.id ? 'selected' : ''}>${esc(g.name)}</option>`).join('')}</select>
    <select id="heatYear" aria-label="热力图时间范围"><option value="0">近 365 天</option>${[...years]
      .sort((a, b) => b - a)
      .map((y) => `<option value="${y}" ${y === heatYear ? 'selected' : ''}>${y} 年</option>`)
      .join('')}</select></div>
    <div class="heatNumbers">活跃 <b>${heatData.size}</b> 天　最长连续 <b>${longest}</b> 天　累计 <b>${dur(total)}</b>
    <div class="space"></div><small>少</small>${['无记录', '不足 30 分钟', '30 分钟到 1 小时', '1 到 3 小时', '至少 3 小时'].map((s, i) => `<i class="level${i}" title="${s}"></i>`).join('')}<small>多</small></div>
    <div class="heatPlane" style="--cols:${cols}"><div class="monthRow">${months
      .filter(([n]) => n < cols)
      .map(([n, m]) => `<span style="grid-column:${n}/span 2">${m}月</span>`)
      .join('')}</div>
    <div class="weekLabels"><span>一</span><span>三</span><span>五</span><span>日</span></div>
    <div class="heatCells" role="group" aria-label="游玩日期，方向键切换日期">${days.map((day) => (day ? `<button class="heatCell level${intensity(day.n)}" data-do="heatDay" data-val="${day.key}" title="${day.label}" aria-label="${day.label}" tabindex="${day.key === heatSelected ? 0 : -1}" ${day.key === heatSelected ? 'aria-pressed="true"' : ''}></button>` : '<i></i>')).join('')}</div></div>
    <div class="heatDetail" aria-live="polite">${heatDetail()}</div>`
}
function chooseHeat(key) {
  const target = $('.heatCell[data-val="' + key + '"]')
  if (!target) return
  const previous = $('.heatCell[aria-pressed="true"]')
  if (previous) {
    previous.removeAttribute('aria-pressed')
    previous.tabIndex = -1
  }
  heatSelected = key
  target.setAttribute('aria-pressed', 'true')
  target.tabIndex = 0
  $('#heatMap .heatDetail').innerHTML = heatDetail()
}
function refreshHeat() {
  const host = $('#heatMap')
  if (!host) return
  const focused = document.activeElement
  const inside = host.contains(focused)
  host.innerHTML = calendarBody()
  if (inside)
    (focused.id ? $('#' + focused.id) : $('.heatCell[aria-pressed="true"]'))?.focus({ preventScroll: true })
}
document.addEventListener('change', (e) => {
  if (e.target.id === 'heatYear') heatYear = Number(e.target.value)
  else if (e.target.id === 'heatGame') heatGame = e.target.value
  else return
  heatSelected = ''
  refreshHeat()
})
document.addEventListener('keydown', (e) => {
  if (!e.target.classList?.contains('heatCell')) return
  const offset = { ArrowLeft: -7, ArrowRight: 7, ArrowUp: -1, ArrowDown: 1 }[e.key]
  if (!offset) return
  e.preventDefault()
  const cells = $$('.heatCell'),
    target = cells[cells.indexOf(e.target) + offset]
  if (target) {
    chooseHeat(target.dataset.val)
    target.focus()
  }
})
function journalAction(action, val) {
  switch (action) {
    case 'detailArt': {
      const i = Number(val)
      const g = game(selected)
      if (!g || !Number.isInteger(i) || i < 0 || i > g.shots.length) break
      const url = i ? '/shot/' + g.id + '/' + (i - 1) + '?v=' + revision : backdrop(g)
      const scene = $('.gameScene')
      scene.style.setProperty('--picture', 'url(' + url + ')')
      for (const button of $$('.sceneReel button'))
        button.setAttribute('aria-pressed', String(button.dataset.val === val))
      if (db.appearance.theme === 'art') themePaint($('.immersive'), db.appearance, db.accent, db.scene, url)
      animateIn(scene, [{ opacity: 0.74 }, { opacity: 1 }], 300)
      break
    }
    case 'byProgress':
      progressFilter = val
      library()
      findTop()
      break
    case 'setProgress':
      if (game(selected)?.status !== val) job('status', { id: selected, status: val })
      break
    case 'editCatalog':
      catalogEditor()
      break
    case 'lookupGameData':
      if (modal !== 'catalog') break
      const app = $('#catalogApp').value.trim()
      if (!/^\d{1,10}$/.test(app) || Number(app) < 1) return toast('请填写 Steam 数字 AppID') || true
      $('#catalogHint').textContent = '正在查询 Steam 商店…'
      $('[data-do="lookupGameData"]').disabled = true
      $('#catalogApp').disabled = true
      send('lookupMetadata', { id: selected, app, serial: ++lookupSerial })
      break
    case 'saveCatalog': {
      if (pending || modal !== 'catalog') break
      const metadata = { app: $('#catalogApp').value, rating: Number($('#catalogRating').value) }
      for (const [key] of metadataFields) metadata[key] = $('#info-' + key).value
      savingCatalog = true
      job('metadata', { id: selected, metadata })
      break
    }
    case 'heatDay':
      chooseHeat(val)
      break
    case 'gameCalendar':
      heatGame = val
      heatYear = 0
      heatSelected = ''
      historyRange = 0
      go(1)
      $('#heatMap')?.scrollIntoView({ block: 'center' })
      break
    case 'tagSearch':
      query = val
      platform = steamMode = ''
      progressFilter = '*'
      filter = 0
      go(0)
      $('.shelf')?.scrollIntoView()
      break
    default:
      return false
  }
  return true
}

function clockPalette(hour) {
  if (hour >= 6 && hour < 10) return ['day', '#83ebd2']
  if (hour >= 10 && hour < 17) return ['day', '#ffe52b']
  if (hour >= 17 && hour < 20) return ['dusk', '#ffab72']
  return ['night', '#99bcff']
}
// Choose a hue from the most saturated parts of the displayed artwork,
// then lift the lightness so controls keep their contrast on dark panels.
function artColor(pixels) {
  const bins = Array(24).fill(0)
  for (let i = 0; i < pixels.length; i += 4) {
    const r = pixels[i],
      g = pixels[i + 1],
      b = pixels[i + 2],
      max = Math.max(r, g, b),
      min = Math.min(r, g, b),
      d = max - min
    if (pixels[i + 3] < 180 || max < 35 || d < 15) continue
    const h = max === r ? (g - b) / d : max === g ? 2 + (b - r) / d : 4 + (r - g) / d
    bins[Math.round((h + 6) * 4) % 24] += d
  }
  const peak = Math.max(...bins)
  if (!peak) return ''
  return 'hsl(' + bins.indexOf(peak) * 15 + ' 90% 76%)'
}
const tintCache = new Map(),
  tintTasks = new WeakMap()
function themePaint(host, appearance, accent, scene, url) {
  if (!host) return scene
  const mode = appearance?.theme || 'fixed'
  if (mode === 'clock') [scene, accent] = clockPalette(new Date().getHours())
  const key = mode === 'art' ? url : ''
  const set = (value) => host.style.setProperty('--accent', value)
  if (!key) {
    tintTasks.delete(host)
    set(accent)
    return scene
  }
  if (tintCache.has(key)) {
    tintTasks.set(host, key)
    set(tintCache.get(key) || accent)
    return scene
  }
  if (tintTasks.get(host) === key) return scene
  tintTasks.set(host, key)
  set(accent)
  const img = new Image()
  img.onload = () => {
    let color = ''
    try {
      const canvas = document.createElement('canvas')
      canvas.width = canvas.height = 36
      const ctx = canvas.getContext('2d')
      ctx.drawImage(img, 0, 0, 36, 36)
      color = artColor(ctx.getImageData(0, 0, 36, 36).data)
    } catch {}
    if (tintCache.size >= 128) tintCache.delete(tintCache.keys().next().value)
    tintCache.set(key, color)
    if (tintTasks.get(host) === key) set(color || accent)
  }
  img.onerror = () => {
    if (tintTasks.get(host) === key) tintTasks.delete(host)
  }
  img.src = key
  return scene
}
function paintTheme() {
  if (!db || studio?.full) return
  const art = db.appearance?.theme === 'art' ? photoURL(showcaseKey()) : ''
  const scene = themePaint(document.documentElement, db.appearance, db.accent, db.scene, art)
  const hero = $('.hero')
  if (hero) for (const k of ['day', 'dusk', 'night']) hero.classList.toggle(k, k === scene)
}
setInterval(() => {
  if (typeof db !== 'undefined' && db?.appearance?.theme === 'clock') paintTheme()
}, 30000)
