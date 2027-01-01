'use strict'
// The assistant shares the library, but not the main window's selected game or filters.
let pendingNote = null,
  guideGame = '',
  helperMode = 'tools',
  helperMinutes = 25
let helperMounted = false,
  manualChoice = false,
  scope = 'all',
  matchIndex = 0,
  matchRows = []
const presets = [15, 25, 45]
const guideMap = new Map(),
  guideRequests = new Set()
const defaultGame = () => all().find((g) => g.running)?.id || game(guideGame)?.id || recent()[0]?.id || ''
const selectingGame = () => !!$('#fieldPicker') && !$('#fieldPicker').hidden
const noteFor = (id) => (id ? game(id)?.note || '' : db.global_note || '')
const assistIcons = {
  note: 'M5 3h14v18H5z M3 7h4m-4 5h4m-4 5h4 M10 8h6m-6 4h5m-5 4h4',
  book: 'M12 6Q7 2 2 5v14q5-3 10 1 5-4 10-1V5q-5-3-10 1v14',
  reset: 'M4 10a8 8 0 1 1 1 6 M4 4v6h6',
  swap: 'M4 8h15l-4-4M20 16H5l4 4',
  external: 'M13 4h7v7M20 4L10 14M10 5H4v15h15v-6',
}
function assistantHeader() {
  Object.assign(icons, assistIcons)
  header.innerHTML = `<div class="brand">${logo()}<b>随行助手</b></div><span class="fieldMark">FIELD ASSIST</span><div class="space"></div>
 <kbd id="hideKey">Ctrl + Shift + G</kbd>${btn('close', 'close', '', '隐藏助手 · Esc')}`
}
function helperCard() {
  const g = game(selected)
  const name = g?.name || '通用笔记'
  const status = g
    ? g.running
      ? '正在游玩'
      : g.platform + (cloudOnly(g) ? '　/　未安装' : '　/　已安装')
    : '个人空间'
  const img = g?.banner ? backdrop(g) : '/ridge'
  const key = JSON.stringify([selected, img, name, status, g?.dir, g?.save, g?.album, g?.backups.length])
  const card = $('#switchGame')
  if (card.dataset.key === key) return
  card.dataset.key = key
  card.setAttribute('aria-label', '切换游戏，当前为' + name)
  card.title = name + ' · 切换游戏（Ctrl + F）'
  card.style.setProperty('--scene', 'url(' + img + ')')
  card.innerHTML = `<span class="fieldBadge"><i></i>${esc(status)}<span id="fieldSession"></span></span>
 <strong>${esc(name)}</strong><span class="changeLabel">${ico('swap', 14)}切换游戏</span>
 <span class="fieldSearch">${ico('search', 18)}</span>`
  const controls = g
    ? [
        g.dir && btn('open', 'folder', '游戏目录'),
        g.save && btn('saveFolder', 'save', '存档'),
        g.album && btn('albumFolder', 'photos', '截图'),
        g.backups.length > 0 && btn('backupFolder', 'time', '备份'),
      ].filter(Boolean)
    : []
  $('#fieldLinks').innerHTML = controls.join('') || '<small>切换到已安装的游戏即可打开本地目录</small>'
}
function helper(force = false) {
  if (!db) return
  if (!helperMounted) {
    helperMounted = true
    helperMinutes = Math.max(1, Math.min(720, saved('helperMinutes', 25) || 25))
    selected = defaultGame()
    main.innerHTML = `<section id="fieldHome">
   <button id="switchGame" data-do="chooseGame" aria-haspopup="dialog" aria-controls="fieldPicker" aria-expanded="false"></button>
   <div class="fieldTabs">
   ${btn('helperTools', 'note', '笔记')}${btn('helperGuides', 'book', '攻略')}${btn('helperLens', 'photos', '翻译')}${btn('helperHardware', 'time', '监测')}<i></i></div>
   <section id="toolPanel">
    <div class="chronometer">
     <div class="chronoTop"><div class="timerFace">
     <svg viewBox="0 0 52 52" aria-hidden="true"><circle cx="26" cy="26" r="22" pathLength="120" stroke-dasharray="1 2" stroke-width="3" stroke="#78818a"/>
     <circle class="arc" cx="26" cy="26" r="17" pathLength="100" stroke-width="2.7" stroke="currentColor" stroke-dasharray="100"/></svg>${ico('clock', 18)}</div>
     <div><small id="chronoState">倒计时</small><strong role="timer" id="remaining"></strong></div>
     <div class="space"></div>
     ${btn('timer', 'play', '开始', '开始倒计时', 'primary')}${btn('stop', 'reset', '', '停止并重置', 'clockReset')}</div>
     <div class="presetBar">${presets.map((n) => btn('preset', '', n + ' 分钟', '', '', n)).join('')}
      <label class="minuteInput" title="自定义时长，1 至 720 分钟"><input id="minutes" type="number" min="1" max="720" step="1" placeholder="自定义" aria-label="自定义分钟数" value="${presets.includes(helperMinutes) ? '' : helperMinutes}"><span>分</span>${ico('edit', 13)}</label>
     </div>
    </div>
    <div class="fieldLog"><div class="logHeading"><b>随手记</b><span class="markLines"></span><span id="saveState" role="status"></span></div>
    <div class="memoSurface"><textarea id="memo" aria-label="随手记" spellcheck="false" maxlength="12000" placeholder="记下任务进度、坐标或下一步计划…"></textarea><div><small id="noteSize"></small><span>Ctrl + S</span></div></div>
    <div class="logActions"><div id="fieldLinks"></div>${btn('note', 'check', '保存笔记', '', 'primary')}</div></div>
   </section>
   <section id="lensPanel" hidden>${lensMarkup()}</section><section id="hardwarePanel" hidden>${monitorMarkup()}</section>
   <section id="guidePanel" hidden><div class="guideTop"><span>${ico('external', 15)}在浏览器中打开攻略</span>${btn('guideLookup', 'search', '联网搜索', '', 'primary')}</div><div id="guideBody"></div></section></section>
   <section id="fieldPicker" role="dialog" aria-label="选择游戏" hidden>
    <div class="pickerTitle">${btn('cancelPick', 'left', '', '返回助手')}<b>切换游戏</b><div class="space"></div><span id="matchCount"></span></div>
    <label class="fieldQuery">${ico('search', 18)}<input id="filterGame" role="combobox" aria-label="搜索游戏" aria-controls="gameOptions" aria-expanded="true" aria-autocomplete="list" placeholder="搜索游戏名、平台或 Steam ID" autocomplete="off" maxlength="100">
      <button data-do="clearPick" aria-label="清空搜索" hidden>${ico('close', 16)}</button></label>
    <div class="fieldFilters">${[
      ['all', '全部'],
      ['recent', '最近 10'],
      ['installed', '已安装'],
      ['favorites', '收藏'],
      ['notes', '有笔记'],
    ]
      .map(([key, label]) => btn('scope', '', label, '', '', key))
      .join('')}</div>
    <div id="gameOptions" role="listbox" aria-label="游戏列表"></div>
    <div class="pickerHelp"><kbd>↑ ↓</kbd> 选择 <kbd>Enter</kbd> 切换 <div class="space"></div><kbd>Esc</kbd> 返回</div>
   </section>`
    $('#memo').value = noteFor(selected)
    helperTab(helperMode, false)
    force = true
  }
  if (selected && (!game(selected) || game(selected).hidden) && !dirty) {
    selected = ''
    $('#memo').value = noteFor('')
  }
  if (!dirty && !pendingNote && $('#memo').value !== noteFor(selected)) {
    $('#memo').value = noteFor(selected)
    force = true
  }
  if (force) {
    helperCard()
    $('#hideKey').textContent = window.hotkeyFailed ? 'Esc 隐藏' : 'Ctrl + Shift + G'
    if (selectingGame()) renderChoices(true)
  }
  updateClock()
  refreshSession()
  updateNote()
}
let reportedDirty = false
function updateNote() {
  const field = $('#memo')
  if (!field) return
  if (reportedDirty !== dirty) {
    reportedDirty = dirty
    send('noteDirty', { dirty })
  }
  $('#noteSize').textContent = field.value.length + ' / 12000'
  $('#saveState').textContent = pendingNote ? '保存中…' : dirty ? '未保存' : field.value ? '已保存' : ''
  $('#saveState').classList.toggle('changed', dirty)
}
function saveNote(next = null) {
  if (pending) return toast('正在保存，请稍候')
  pendingNote = { id: selected, text: $('#memo').value, next }
  updateNote()
  job('note', { id: selected, text: pendingNote.text })
}
function finishNote(msg) {
  const draft = pendingNote
  if (!draft) return
  pendingNote = null
  if (msg && !msg.includes('失败') && draft.id === selected && $('#memo').value === draft.text) {
    dirty = false
    if (draft.next !== null) selectForHelper(draft.next)
  }
  updateNote()
}
function selectForHelper(id) {
  if (id && (!game(id) || game(id).hidden)) return
  if (id !== selected && dirty) {
    saveNote(id)
    return
  }
  if (id !== selected) {
    selected = id
    $('#memo').value = noteFor(id)
    dirty = false
    helperCard()
    refreshSession()
    updateNote()
    updateGuideView()
    animateIn(
      $('#switchGame'),
      [
        { opacity: 0.55, transform: 'translateY(-4px)' },
        { opacity: 1, transform: 'none' },
      ],
      260,
    )
  }
  if (selectingGame()) closePicker()
}
function listChoices(items, mode, term) {
  const ordered = items
    .filter((g) => {
      if (mode === 'recent' && !lastTime(g) && !g.running) return false
      if (mode === 'installed' && cloudOnly(g)) return false
      if (mode === 'favorites' && !g.favorite) return false
      if (mode === 'notes' && !g.note?.trim()) return false
      return true
    })
    .sort(
      (a, b) =>
        Number(!!b.running) - Number(!!a.running) ||
        lastTime(b) - lastTime(a) ||
        a.name.localeCompare(b.name, 'zh-CN'),
    )
  return (mode === 'recent' ? ordered.slice(0, 10) : ordered).filter((g) => {
    if (matches(g, term)) return true
    const key = term.normalize('NFKC').toLowerCase().replace(/\s/g, '')
    const initials = g.name
      .toLowerCase()
      .match(/[a-z]+|\d+/g)
      ?.map((w) => (/^\d/.test(w) ? w : w[0]))
      .join('')
    return !!(initials && key.length >= 2 && initials === key)
  })
}
function renderChoices(preserve = false) {
  const term = $('#filterGame').value.trim()
  const general =
    (scope === 'all' || (scope === 'notes' && db.global_note.trim())) && (!term || '通用笔记'.includes(term))
  const list = $('#gameOptions')
  const previous = preserve ? matchRows[matchIndex]?.id : undefined
  const scroll = preserve ? list.scrollTop : 0
  matchRows = listChoices(all(), scope, term)
  $('#matchCount').textContent = matchRows.length + ' 款游戏'
  if (general) matchRows.unshift({ id: '', name: '通用笔记' })
  matchIndex = preserve
    ? matchRows.findIndex((g) => g.id === previous)
    : matchRows.findIndex((g) => !term && g.id === selected)
  if (matchIndex < 0) matchIndex = 0
  $$('[data-do="scope"]').forEach((b) => {
    b.classList.toggle('on', b.dataset.val === scope)
    b.setAttribute('aria-pressed', String(b.dataset.val === scope))
  })
  $('[data-do="clearPick"]').hidden = !term
  list.innerHTML =
    matchRows
      .map((g, i) => {
        const label = !g.id
          ? '不关联游戏'
          : g.running
            ? '正在运行'
            : g.platform +
              '　·　' +
              (cloudOnly(g) ? '未安装' : '已安装') +
              (lastTime(g) ? '　·　' + relative(lastTime(g)) : '')
        return `<button id="opt-${i}" tabindex="-1" role="option" aria-selected="${g.id === selected}" data-do="pickGame" data-val="${g.id}">
     ${g.id ? art(g) : '<span class="allNotes">' + ico('note', 20) + '</span>'}
     <span class="optionText"><b>${esc(g.name)}</b><small>${esc(label)}</small></span>
     ${g.favorite ? ico('star', 14) : ''}${g.id === selected ? ico('check', 17) : ''}</button>`
      })
      .join('') ||
    `<div class="noMatch">${ico('search', 28)}<b>${term ? '没有找到匹配的游戏' : '此分类暂无游戏'}</b>${btn('resetPick', '', '查看全部')}</div>`
  list.scrollTop = scroll
  highlightChoice(!preserve)
}
function highlightChoice(scroll = true) {
  const search = $('#filterGame')
  $('#gameOptions .highlight')?.classList.remove('highlight')
  const current = $('#opt-' + matchIndex)
  if (!current) {
    search.removeAttribute('aria-activedescendant')
    return
  }
  current.classList.add('highlight')
  search.setAttribute('aria-activedescendant', current.id)
  if (scroll) current.scrollIntoView({ block: 'nearest' })
}
function openPicker() {
  if (!$('#fieldPicker')) return
  $('#fieldHome').hidden = true
  $('#fieldPicker').hidden = false
  $('#switchGame').setAttribute('aria-expanded', 'true')
  $('#filterGame').value = ''
  scope = 'all'
  renderChoices()
  $('#filterGame').focus({ preventScroll: true })
  animateIn(
    $('#fieldPicker'),
    [
      { opacity: 0.3, transform: 'translateY(-8px)' },
      { opacity: 1, transform: 'none' },
    ],
    210,
  )
}
function closePicker() {
  $('#fieldPicker').hidden = true
  $('#fieldHome').hidden = false
  $('#switchGame').setAttribute('aria-expanded', 'false')
  $('#switchGame').focus({ preventScroll: true })
}
function handleHelperKey(e) {
  if (!mini) return false
  if (e.ctrlKey && e.key.toLowerCase() === 'f') {
    e.preventDefault()
    if (!selectingGame()) openPicker()
    else $('#filterGame').select()
    return true
  }
  if (!selectingGame()) {
    if (e.key === 'Enter' && e.target.id === 'minutes') {
      e.preventDefault()
      act('timer')
      return true
    }
    return false
  }
  if (e.key === 'Escape') {
    e.preventDefault()
    closePicker()
    return true
  }
  if (e.key === 'Enter' && e.target.id === 'filterGame') {
    e.preventDefault()
    if (matchRows[matchIndex]) act('pickGame', matchRows[matchIndex].id)
    return true
  }
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    if (matchRows.length) {
      matchIndex = (matchIndex + matchRows.length + (e.key === 'ArrowDown' ? 1 : -1)) % matchRows.length
      $('#filterGame').focus({ preventScroll: true })
      highlightChoice()
    }
    return true
  }
  return false
}
function timerView(data, minutes, at, finished) {
  const state = finished ? 'done' : data.alarm ? 'running' : data.alarm_paused ? 'paused' : 'ready'
  const seconds = finished ? 0 : data.alarm ? Math.max(0, data.alarm - at) : data.alarm_paused || minutes * 60
  const length = data.alarm_length || seconds
  const fraction = length ? Math.min(1, seconds / length) : 0
  const clock =
    seconds >= 3600
      ? [Math.floor(seconds / 3600), Math.floor((seconds % 3600) / 60), seconds % 60]
      : [Math.floor(seconds / 60), seconds % 60]
  return { state, fraction, text: clock.map((n) => String(n).padStart(2, '0')).join(':') }
}
function updateClock() {
  if (!mini || !db || !$('#remaining')) return
  const view = timerView(db, helperMinutes, Math.floor(Date.now() / 1000), alarm)
  const card = $('.chronometer')
  const active = ['running', 'paused'].includes(view.state)
  if (card.dataset.state !== view.state) {
    card.dataset.state = view.state
    const [label, action, icon] = {
      ready: ['倒计时', '开始', 'play'],
      running: ['倒计时 · 进行中', '暂停', 'pause'],
      paused: ['倒计时 · 已暂停', '继续', 'play'],
      done: ['时间到', '再来一次', 'play'],
    }[view.state]
    $('#chronoState').textContent = label
    const primary = $('[data-do="timer"]')
    primary.innerHTML = ico(icon, 16) + action
    primary.title = action
    primary.setAttribute('aria-label', action)
    $('#minutes').disabled = active
    for (const b of $$('[data-do="preset"]')) b.disabled = active
    $('.clockReset').disabled = view.state === 'ready'
  }
  $('#remaining').textContent = view.text
  $('.timerFace .arc').style.strokeDashoffset = 100 - view.fraction * 100
  for (const b of $$('[data-do="preset"]')) {
    const current = +b.dataset.val === helperMinutes
    b.setAttribute('aria-pressed', String(current))
  }
}
function timerAction(reset) {
  if (pending) return
  const op = reset ? 'reset' : db.alarm ? 'pause' : db.alarm_paused ? 'resume' : 'start'
  if (op === 'start') {
    const field = $('#minutes')
    const minutes =
      !field.value && !field.validity.badInput && presets.includes(helperMinutes)
        ? helperMinutes
        : Number(field.value)
    if (!Number.isInteger(minutes) || minutes < 1 || minutes > 720) {
      $('#minutes').focus()
      return toast('请输入 1 到 720 的整数分钟')
    }
    helperMinutes = minutes
    remember('helperMinutes', minutes)
  }
  alarm = false
  job('alarm', { op, seconds: helperMinutes * 60 })
}
window.ring = () => {
  alarm = true
  if (selectingGame()) closePicker()
  if ($('#toolPanel')) helperTab('tools')
  updateClock()
  toast('倒计时结束，休息一下吧')
}
window.wake = () => {
  if (mini && db) {
    helper()
    if (selectingGame()) closePicker()
    if (!dirty && !manualChoice) selectForHelper(defaultGame())
  }
}
function updateGuideView() {
  const hits = guideMap.get(guideGame) || [],
    indicator = $('[data-do="assistant"]')
  if (indicator) {
    indicator.classList.toggle('hasGuide', hits.length > 0)
    indicator.title = hits.length
      ? '随行助手 · 已找到 ' + hits.length + ' 条攻略'
      : '随行助手 · Ctrl + Shift + G'
  }
  if (!mini || !$('#guideBody')) return
  const list = guideMap.get(selected) || []
  const title = $('[data-do="helperGuides"]')
  title.classList.toggle('hasResults', !!list.length)
  title.dataset.count = String(list.length)
  title.setAttribute('aria-label', list.length ? '游戏攻略 ' + list.length + ' 条' : '游戏攻略')
  const search = $('[data-do="guideLookup"]'),
    loading = guideRequests.has(selected)
  search.disabled = !selected || loading
  search.innerHTML = ico('search', 16) + (loading ? '搜索中…' : '联网搜索')
  search.setAttribute('aria-label', loading ? '搜索中' : '联网搜索')
  $('#guideBody').innerHTML =
    list
      .map(
        (r, i) => `<button class="fieldGuide" data-do="openGuide" data-val="${i}">
   <span class="guideIndex">${clip(i + 1, 2)}</span><span><small>${esc(r.source)}</small><b>${esc(r.title)}</b></span>${ico('external', 16)}</button>`,
      )
      .join('') ||
    `<div class="fieldHint">${ico('book', 35)}<b>${!selected ? '先选择游戏' : loading ? '正在查找攻略' : '查找游戏攻略'}</b><p>${!selected ? '切换到具体游戏后，可以查看图文和视频攻略。' : '匹配的图文和视频将显示在这里。'}</p>${!selected ? btn('chooseGame', 'swap', '切换游戏') : ''}</div>`
}
window.guideUpdate = (id, items, started) => {
  if (!db) return
  if (started) guideGame = id
  guideMap.set(id, items)
  if (!started) guideRequests.delete(id)
  if (mini && started && game(id) && !dirty && !selectingGame() && document.activeElement !== $('#memo')) {
    manualChoice = false
    selectForHelper(id)
  }
  updateGuideView()
}
window.clearGuides = () => {
  guideMap.clear()
  guideRequests.clear()
  updateGuideView()
}
window.lookupGame = (id) => {
  if (!db || !game(id) || !mini) return
  if (dirty && selected !== id) {
    toast('请先保存正在编辑的笔记')
    return
  }
  helper()
  selectForHelper(id)
  manualChoice = true
  helperTab('guides')
  if (!guideMap.get(id)?.length) act('guideLookup')
}
function helperTab(mode, move = true) {
  helperMode = mode
  const reading = mode === 'guides'
  $('#toolPanel').hidden = mode !== 'tools'
  $('#guidePanel').hidden = !reading
  $('#lensPanel').hidden = mode !== 'lens'
  $('#hardwarePanel').hidden = mode !== 'hardware'
  const index = ['tools', 'guides', 'lens', 'hardware'].indexOf(mode)
  $('.fieldTabs').style.setProperty('--tab-index', index)
  $$('.fieldTabs button').forEach((b, i) => b.setAttribute('aria-pressed', String(i === index)))
  if (mode === 'hardware') {
    refreshSession()
    pollHardware()
  }
  updateGuideView()
  if (move)
    animateIn(
      $(['#toolPanel', '#guidePanel', '#lensPanel', '#hardwarePanel'][index]),
      [
        { opacity: 0.3, transform: 'translateX(' + (reading ? 10 : -10) + 'px)' },
        { opacity: 1, transform: 'none' },
      ],
      235,
    )
}
function assistantAction(action, val) {
  switch (action) {
    case 'chooseGame':
      openPicker()
      break
    case 'cancelPick':
      closePicker()
      break
    case 'clearPick':
    case 'resetPick':
      if (action === 'resetPick') scope = 'all'
      $('#filterGame').value = ''
      renderChoices()
      $('#filterGame').focus()
      break
    case 'scope':
      scope = val
      renderChoices()
      $('#filterGame').focus()
      break
    case 'pickGame':
      manualChoice = true
      selectForHelper(val)
      break
    case 'preset':
      helperMinutes = Number(val)
      remember('helperMinutes', helperMinutes)
      $('#minutes').value = ''
      alarm = false
      updateClock()
      break
    case 'timer':
    case 'stop':
      timerAction(action === 'stop')
      break
    case 'note':
      saveNote()
      break
    case 'helperLens':
      helperTab('lens')
      break
    case 'helperHardware':
      helperTab('hardware')
      break
    case 'helperTools':
      helperTab('tools')
      break
    case 'helperGuides':
      helperTab('guides')
      break
    case 'guideLookup':
      if (selected && !guideRequests.has(selected)) {
        guideRequests.add(selected)
        send('guideSearch', { id: selected })
        updateGuideView()
      }
      break
    default:
      return false
  }
  return true
}
function assistantInput(el) {
  if (el.id === 'filterGame') renderChoices()
  if (el.id === 'memo') {
    dirty = el.value !== noteFor(selected)
    updateNote()
  }
  if (
    el.id === 'minutes' &&
    !el.disabled &&
    Number.isInteger(+el.value) &&
    +el.value >= 1 &&
    +el.value <= 720
  ) {
    helperMinutes = +el.value
    alarm = false
    updateClock()
  }
}
