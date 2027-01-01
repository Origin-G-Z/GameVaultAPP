'use strict'
const reduceMotion = matchMedia('(prefers-reduced-motion: reduce)')
const moveEase = 'cubic-bezier(.19, .84, .23, 1)'
const motionEnabled = () => db?.motion !== false && !reduceMotion.matches
function animateIn(node, frames, duration = 350, delay = 0, easing = moveEase) {
  if (!node || !node.animate || !motionEnabled()) return
  return node.animate(frames, { duration, delay, fill: 'backwards', easing })
}
function cascade(nodes, dy = 12, delay = 30) {
  Array.from(nodes)
    .slice(0, 14)
    .forEach((node, i) =>
      animateIn(
        node,
        [
          { opacity: 0, transform: 'translateY(' + dy + 'px)' },
          { opacity: 1, transform: 'none' },
        ],
        345,
        delay + Math.min(i, 7) * 31,
      ),
    )
}
let activeTransition = null
function navigate(t) {
  if (activeTransition) {
    activeTransition.obsolete = true
    activeTransition.skipTransition()
    activeTransition = null
  }
  if (t === tab || mini || !motionEnabled()) {
    go(t)
    return
  }
  const direction = Math.sign(t - tab)
  const oldNav = $('nav .on')?.getBoundingClientRect()
  const draw = () => {
    go(t)
    const navItem = $('nav .on')
    if (oldNav && navItem) {
      const box = navItem.getBoundingClientRect()
      const rail = document.createElement('span')
      rail.className = 'navRail'
      navItem.append(rail)
      const motion = animateIn(
        rail,
        [
          {
            transform:
              'translateX(' + (oldNav.left - box.left) + 'px) scaleX(' + oldNav.width / box.width + ')',
          },
          { transform: 'none' },
        ],
        420,
      )
      if (motion) motion.onfinish = () => rail.remove()
      else rail.remove()
    }
    if (t === 0) cascade($$('#grid .card'), 14, 65)
    if (t === 1) revealStats()
    if (t >= 2) revealWorkspace(direction)
  }
  if (!document.startViewTransition || modal) {
    draw()
    animateIn(main, [
      { opacity: 0.3, transform: 'translateX(' + direction * 24 + 'px)' },
      { opacity: 1, transform: 'none' },
    ])
    return
  }
  document.documentElement.dataset.direction = direction > 0 ? 'next' : 'prev'
  const transition = document.startViewTransition(() => {
    if (!transition.obsolete) {
      draw()
    }
  })
  activeTransition = transition
  transition.finished.finally(() => {
    if (activeTransition === transition) activeTransition = null
  })
}
function switchFilter(next, fromHero) {
  if (next === filter && !fromHero) return
  const previous = filter
  filter = next
  $('.librarySwitch').classList.toggle('favMode', !!filter)
  if (fromHero) {
    progressFilter = '*'
    platform = ''
    query = ''
    steamMode = ''
    $('#query').value = ''
    $('.filters').outerHTML = btn(
      'filters',
      'sort',
      ['最近启动', '名称排序', '游玩时长'][sort],
      '排序与平台筛选',
      'tool filters',
    )
  }
  const old = new Map()
  for (const card of $$('#grid .card')) {
    const r = card.getBoundingClientRect()
    if (r.top > innerHeight) break
    if (r.bottom > 0) old.set(card.dataset.id, r)
  }
  $$('.shelf .seg button').forEach((b) => {
    b.classList.toggle('on', Number(b.dataset.val) === filter)
    b.setAttribute('aria-pressed', String(b.classList.contains('on')))
  })
  grid(true)
  findTop()
  const direction = next > previous ? 1 : -1
  const nodes = $$('#grid .card, #grid .empty').slice(0, 21)
  const target = nodes.map((n) => n.getBoundingClientRect())
  const toolbar = $('.shelf .bar').getBoundingClientRect()
  nodes.forEach((n, i) => {
    if (target[i].top > innerHeight) return
    const prev = old.get(n.dataset.id)
    let dx = direction * 22,
      dy = 13
    if (prev && prev.top >= toolbar.bottom - 6) {
      dx = prev.left - target[i].left
      dy = prev.top - target[i].top
    }
    animateIn(
      n,
      [
        {
          opacity: prev ? 0.86 : 0,
          transform: 'translate3d(' + dx + 'px,' + dy + 'px,0) scale(' + (prev ? 1 : 0.96) + ')',
        },
        { opacity: 1, transform: 'none' },
      ],
      prev ? 440 : 340,
      prev ? 0 : Math.min(i, 10) * 22,
    )
  })
  animateIn(
    $('#count'),
    [
      { opacity: 0, transform: 'translateY(-6px)' },
      { opacity: 1, transform: 'none' },
    ],
    290,
  )
}
function moveSegment(group, from) {
  if (!group || !from || !motionEnabled()) return
  const target = group.querySelector('.on')
  const box = target.getBoundingClientRect()
  const slider = document.createElement('i')
  slider.className = 'slideBlock'
  target.append(slider)
  const move = animateIn(
    slider,
    [
      { transform: 'translateX(' + (from.x - box.x) + 'px) scaleX(' + from.width / box.width + ')' },
      { transform: 'none' },
    ],
    320,
  )
  if (move) move.onfinish = () => slider.remove()
}
function revealPanel() {
  const panel = $('.dialog')
  if (!panel) return
  animateIn(
    panel,
    [
      { opacity: 0, transform: 'translateY(15px) scale(.966)' },
      { opacity: 1, transform: 'translateY(-2px) scale(1.003)', offset: 0.76 },
      { opacity: 1, transform: 'none' },
    ],
    360,
  )
  if (panel.classList.contains('wide')) {
    cascade(panel.querySelectorAll('.gameHeading,.detail>.actions,.miniStats,.links'), 12, 35)
    animateIn(
      $('.gameScene'),
      [{ backgroundPosition: 'center 35%' }, { backgroundPosition: 'center 50%' }],
      650,
    )
  }
  if (panel.classList.contains('lightbox'))
    animateIn(
      $('.photo img'),
      [
        { opacity: 0.08, transform: 'scale(.975)' },
        { opacity: 1, transform: 'none' },
      ],
      310,
    )
}
function revealWorkspace(direction = 1) {
  const node = $('#workspace')
  if (!node) return
  animateIn(
    $('.managerHead'),
    [
      { opacity: 0.1, transform: 'translateY(' + direction * 13 + 'px) scale(.989)' },
      { opacity: 1, transform: 'none' },
    ],
    420,
  )
  cascade(
    node.querySelectorAll(
      '.managerCopy>*, .path,.archiveIntro,.saveTimeline,.filmStrip,.photos button,.albumIntro',
    ),
    10,
    60,
  )
}
// A draw has its own lifecycle. Closing the panel stops every pending frame.
let drawState = null
const recentlyDrawn = new Set()
function shuffleArray(list) {
  const a = list.slice()
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1))
    ;[a[i], a[j]] = [a[j], a[i]]
  }
  return a
}
function nextPick(pool) {
  let available = pool.filter((g) => !recentlyDrawn.has(g.id))
  if (!available.length) {
    recentlyDrawn.clear()
    available = pool
  }
  const last = drawState?.pick.id || featureID
  const fresh = available.filter((g) => g.id !== last)
  const choices = fresh.length ? fresh : available
  return choices[Math.floor(Math.random() * choices.length)]
}
function stopDraw() {
  if (drawState) cancelAnimationFrame(drawState.frame)
  drawState = null
}
function drawGame() {
  const pool = games().filter((g) => !cloudOnly(g) && !g.running)
  if (!pool.length) {
    if (drawState) hide()
    toast('当前筛选下没有可推荐的已安装游戏')
    return
  }
  const pick = nextPick(pool)
  stopDraw()
  const speed = motionEnabled()
  const run = pool.length < 2 || !speed ? 0 : Math.min(16, Math.max(6, pool.length))
  const mix = shuffleArray(pool.filter((g) => g.id !== pick.id))
  const deck = []
  for (let i = -4; i <= run + 4; i++) {
    if (i === run || !mix.length || (mix.length < 3 && (run - i) % pool.length === 0)) {
      deck.push(pick)
      continue
    }
    // Keep the chosen cover out of the two final neighbouring slots.
    deck.push(mix[Math.abs(run - i - 1) % mix.length])
  }
  if (pool.length > 1) {
    // Preserve distinct neighbours on each side of the final cover.
    for (let i = 1; i <= 4; i++) deck[run + 4 + i] = mix[(mix.length - (i % mix.length)) % mix.length]
  }
  if (pool.length === 1) deck.splice(0, deck.length, pick)
  const center = pool.length === 1 ? 0 : run + 4
  const state = { pool, pick, run, center, start: 0, frame: 0, progress: 0, brake: null, done: false }
  drawState = state
  modal = 'draw'
  dialog(
    '随机推荐',
    `
 <div class="drawBackdrop"></div><div class="drawLines"></div>
 <div class="drawHead"><div class="kicker"><i></i> PLAY SELECT</div>
 <strong>随机推荐</strong><span>${filter ? '我的收藏' : '当前筛选'}　/　${pool.length} 款可玩</span></div>
 <div class="reel" aria-hidden="true"><div class="track">${deck.map((g, i) => `<div class="ticket" data-pos="${i - center}">${art(g).replace('loading="lazy"', 'loading="eager"')}</div>`).join('')}</div>
 <div class="reticle"><i></i><i></i><i></i><i></i></div><div class="pointer"></div></div>
 <div class="drawReadout"><div class="ticks"></div><div class="drawMeter"><i></i></div></div>
 <div class="drawFoot" aria-live="polite"><div class="rolling"><b>正在挑选</b><span id="rollingName"></span></div>
 <div class="drawActions">${btn('drawStop', 'down', '立即揭晓', '按空格键提前揭晓', 'brake')}<kbd>Space</kbd></div></div>`,
    'drawPanel',
  )
  state.panel = $('.drawPanel')
  state.cards = $$('.ticket')
  state.meter = $('.drawMeter i')
  state.title = $('#rollingName')
  state.deck = deck
  state.duration = run === 0 ? 0 : Math.min(2540, 1480 + run * 70)
  state.cards[center].classList.add('winner')
  state.panel.style.setProperty('--poster', 'url(' + backdrop(pick) + ')')
  $('[data-do="drawStop"]').focus({ preventScroll: true })
  const frame = (now) => {
    if (drawState !== state || modal !== 'draw') return
    if (!state.start) state.start = now
    let x = 1
    if (state.duration && motionEnabled()) {
      if (state.brake) {
        const t = Math.min(1, (now - state.brake.at) / 250)
        x = state.brake.from + (1 - state.brake.from) * (1 - Math.pow(1 - t, 3))
      } else {
        const t = Math.min(1, (now - state.start) / state.duration)
        // Smooth acceleration for the first fifth, then a long decelerating glide.
        x = t < 0.2 ? 6 * t * t : 1 - 0.76 * Math.pow((1 - t) / 0.8, 2.52631579)
      }
    }
    state.progress = Math.max(0, Math.min(x, 1))
    const remain = (1 - state.progress) * state.run
    const middle = state.center - remain
    const nearest = Math.round(middle)
    if (state.nearest !== nearest) {
      state.nearest = nearest
      state.title.textContent = deck[nearest].name
    }
    for (let i = 0; i < state.cards.length; i++) {
      const el = state.cards[i],
        d = i - middle,
        a = Math.abs(d)
      if (a > 3.4 || (pool.length <= 4 && state.progress === 1 && a > (pool.length - 1) / 2)) {
        el.style.visibility = 'hidden'
        continue
      }
      const edge = Math.min(1, a)
      const scale = 1 - edge * 0.18 - Math.max(0, a - 1) * 0.065
      const angle = Math.min(1.7, Math.max(-1.7, d)) * -18
      const offset = d * 85 + Math.sign(d) * edge * 13
      el.style.visibility = 'visible'
      el.style.zIndex = String(40 - Math.round(a * 10))
      el.style.opacity = String(Math.max(0, 1 - a * 0.31))
      el.style.transform =
        'translate(-50%,-50%) translate3d(' +
        offset +
        '%,' +
        a * 3 +
        '%,0) rotateY(' +
        angle +
        'deg) scale(' +
        scale +
        ')'
    }
    state.meter.style.transform = 'scaleX(' + state.progress + ')'
    if (state.progress < 1) state.frame = requestAnimationFrame(frame)
    else revealDraw(state)
  }
  state.frame = requestAnimationFrame(frame)
}
function brakeDraw() {
  const s = drawState
  if (!s || s.done || s.brake) return
  s.brake = { at: performance.now(), from: s.progress }
  // Brake at the next eligible cover without jumping the reel. Preserve the
  // exact fractional position on the frame where the user pressed Space.
  const remaining = 1 - s.progress
  const position = s.center - s.run * remaining
  let target = Math.min(s.center, Math.ceil(position + 0.55))
  while (target < s.center && recentlyDrawn.has(s.deck[target].id)) target++
  if (target === s.center) return
  s.cards[s.center].classList.remove('winner')
  s.center = target
  s.run = (target - position) / remaining
  s.pick = s.deck[target]
  s.cards[target].classList.add('winner')
  s.panel.style.setProperty('--poster', 'url(' + backdrop(s.pick) + ')')
}
function revealDraw(s) {
  if (drawState !== s || s.done) return
  s.done = true
  s.revealedAt = performance.now()
  const g = game(s.pick.id)
  if (!g || g.hidden || cloudOnly(g) || g.running) {
    hide()
    toast('游戏可用状态已变化，请重新抽选')
    return
  }
  recentlyDrawn.add(g.id)
  s.panel.classList.add('settled')
  const info =
    g.steam_minutes != null
      ? 'Steam 时长 ' + dur(g.steam_minutes * 60)
      : g.seconds
        ? '本地时长 ' + dur(g.seconds)
        : '尚无游玩记录'
  $('.drawFoot').innerHTML = `<h2 title="${esc(g.name)}">${esc(g.name)}</h2>
 <p>${esc(g.platform)}　·　${esc(info)}${lastTime(g) ? '　·　' + relative(lastTime(g)) : ''}</p>
 <div class="drawActions">${s.pool.length > 1 ? btn('drawAgain', 'dice', '再抽一次', '空格键再次推荐') : ''}${launchAction(g, 'primary')}${btn('drawDetails', 'right', '游戏详情')}${btn('drawFeature', 'lib', '', '在首页展示')}</div>`
  animateIn(
    $('.ticket.winner .art'),
    [{ transform: 'scale(.96)' }, { transform: 'scale(1.075)', offset: 0.55 }, { transform: 'scale(1.03)' }],
    490,
  )
  cascade($$('.drawFoot>*'), 10, 10)
  const focus = $('[data-do=drawAgain]') || $('[data-do=drawDetails]')
  focus?.focus({ preventScroll: true })
}
function drawAction(action) {
  if (!drawState) return false
  const s = drawState
  switch (action) {
    case 'launch':
      return !s.done || performance.now() - s.revealedAt < 350
    case 'drawStop':
      brakeDraw()
      return true
    case 'drawAgain':
      if (s.done) drawGame()
      return true
    case 'drawFeature':
      if (s.done) {
        hide()
        if (collapsed) {
          collapsed = false
          remember('collapsed', 0)
          library()
        }
        showFeatured(s.pick.id)
      }
      return true
    case 'drawDetails':
      if (s.done) {
        stopDraw()
        details(s.pick.id)
      }
      return true
    default:
      return false
  }
}

// Play history uses actual totals, never synthesizes sessions from Steam's lifetime counter.
function metricTime(seconds) {
  const [value, unit] =
    seconds >= 3600 ? [seconds / 3600, '小时'] : seconds >= 60 ? [seconds / 60, '分钟'] : [seconds, '秒']
  return `<strong>${value.toLocaleString('zh-CN', { maximumFractionDigits: 1 })}</strong><small>${unit}</small>`
}
function breakdown(total, leader, leaderTime, caption) {
  if (!leader || !total || !leaderTime) return ''
  const percent = Math.min(100, (100 * leaderTime) / total)
  return `<button class="dial" data-do="details" data-val="${leader.id}" title="${esc(leader.name)} · ${esc(caption)}占比">
 <svg viewBox="0 0 144 144" aria-hidden="true">
 <circle cx="72" cy="72" r="66" pathLength="180" stroke-dasharray=".48 2.52" stroke-width="5" stroke="#ffffff77"/>
 <circle cx="72" cy="72" r="56" stroke="#ffffff22" stroke-width="5"/>
 <circle class="dialArc" cx="72" cy="72" r="56" pathLength="100" stroke-dasharray="100" stroke-dashoffset="${100 - percent}" stroke="var(--accent)" stroke-width="5"/></svg>
 <span><b>${+percent.toFixed(1)}<small>%</small></b><small>游玩最多</small></span>
 <strong>${esc(leader.name)}</strong></button>`
}
function weekBars(history) {
  const today = localDay(new Date())
  const totals = dailyTotals(history, plusDays(today, -6), plusDays(today, 1))
  const days = Array.from({ length: 7 }, (_, i) => {
    const d = plusDays(today, i - 6)
    return { label: d.getMonth() + 1 + '/' + d.getDate(), seconds: totals.get(dayId(d))?.seconds || 0 }
  })
  const peak = Math.max(1, ...days.map((d) => d.seconds))
  return `<div class="weekPlot" aria-label="近七天的游玩时长">${days.map((d) => `<div title="${d.label} · ${dur(d.seconds)}"><div class="barWell"><i class="weekFill" style="height:${(d.seconds / peak) * 100}%"></i></div><small>${d.label}</small></div>`).join('')}</div>`
}
function rankedGame(g, i, max) {
  return `<button class="playRank" data-do="details" data-val="${g.id}">
 <span class="rankIndex">${clip(i + 1, 2)}</span>
 <div class="rankCover" style="--rank-art:url(${backdrop(g)})"></div>
 <div class="rankName"><b>${esc(g.name)}</b><small>${cloudOnly(g) ? '未安装' : '已安装'} · Steam</small></div>
 <span class="rankMeter"><i class="rankFill" style="width:${((g.steam_minutes / max) * 100).toFixed(2)}%"></i></span>
 <strong>${dur(g.steam_minutes * 60)}</strong>${ico('right', 15)}</button>`
}
let historyLimit = 100
function historyPage(live = false) {
  const start = new Date()
  start.setHours(0, 0, 0, 0)
  start.setDate(start.getDate() - 6)
  const week = historyRange === 1,
    steam = historyRange === 2
  const cutoff = start.getTime() / 1000
  const history = db.sessions
    .filter((s) => !week || s.start >= cutoff || s.start + s.seconds > cutoff)
    .sort((a, b) => b.start - a.start)
  const counted = (s) => (week ? s.seconds - Math.max(0, cutoff - s.start) : s.seconds)
  const total = history.reduce((a, s) => a + counted(s), 0)
  const synced = all()
    .filter((g) => g.in_library && g.steam_minutes != null)
    .sort((a, b) => b.steam_minutes - a.steam_minutes)
  const steamTotal = synced.reduce((a, g) => a + g.steam_minutes * 60, 0)
  const combined = playTotal()
  const ranks = new Map()
  for (const s of history) ranks.set(s.id, (ranks.get(s.id) || 0) + counted(s))
  const weekly = [...ranks].sort((a, b) => b[1] - a[1])[0]
  const leader = week
    ? game(weekly?.[0])
    : steam
      ? synced[0]
      : all().sort((a, b) => playTime(b) - playTime(a))[0]
  const headline = week ? '近 7 天 · 游玩时长' : steam ? 'Steam 累计时长' : '累计游玩 · 去重后'
  const value = week ? total : steam ? steamTotal : combined
  const best = leader ? (steam ? leader.steam_minutes * 60 : playTime(leader)) : 0
  const tabs = `${btn('annual', 'star', '年度报告', '', 'annualEntry')}<div class="seg timeSwitch">${btn('range', '', '近 7 天', '', week ? 'on' : '', 1)}${btn('range', '', '全部记录', '', !historyRange ? 'on' : '', 0)}${btn('range', 'steam', 'Steam 时长', '', steam ? 'on' : '', 2)}</div>`
  const pair = week
    ? [
        ['游玩次数', history.length + ' 次'],
        ['玩过的游戏', ranks.size + ' 款'],
      ]
    : steam
      ? [
          ['已同步', synced.length + ' 款'],
          ['有游玩记录', synced.filter((g) => g.steam_minutes > 0).length + ' 款'],
        ]
      : [
          ['Steam 时长', db.steam.id ? dur(steamTotal) : '未绑定'],
          ['游玩记录', dur(total)],
        ]
  const cover = leader && value ? backdrop(leader) : '/aurora'
  // Keep the ranking, keyboard focus and artwork in place during timer ticks.
  if (live && $('.statHero')) {
    if (Date.now() - lastHeatTick > 60000 && !$('#heatMap')?.contains(document.activeElement)) refreshHeat()
    const number = $('.bigNumber')
    number.title = dur(value)
    number.innerHTML = metricTime(value)
    $('.statPair .dataCell:last-child b').textContent = pair[1][1]
    if (week) $('.weekPlot').outerHTML = weekBars(history)
    else {
      const chart = $('.dial')
      const markup = breakdown(value, leader, best, headline)
      if (chart?.dataset.val !== leader?.id || !chart) {
        if (chart) chart.outerHTML = markup
        else $('.statHero').insertAdjacentHTML('beforeend', markup)
      } else if (value) {
        const share = (100 * best) / value
        $('.dialArc').setAttribute('stroke-dashoffset', 100 - share)
        $('.dial span b').innerHTML = +share.toFixed(1) + '<small>%</small>'
      }
    }
    $$('.record strong').forEach((n, i) => {
      if (history[i]) n.textContent = dur(history[i].seconds)
    })
    return
  }
  const overview = `<div class="statHero" style="--stat-art:url(${cover})">
 <div class="statScene"></div><div class="metricMain">
 <div class="kicker"><i></i>${headline}</div><div class="bigNumber" title="${dur(value)}">${metricTime(value)}</div>
 <div class="statPair">${pair.map(([label, num]) => `<div class="dataCell"><small>${label}</small><b>${num}</b></div>`).join('')}</div></div>
 ${week ? weekBars(history) : breakdown(value, leader, best, headline)}</div>`
  const liveGames = all().filter((g) => g.running)
  const monitorState = !db.track
    ? '本地计时未开启'
    : liveGames.length
      ? '正在计时 · ' + liveGames.length + ' 款游戏'
      : '监测已开启 · 等待游戏'
  const monitorDetail = !db.track
    ? '授权后在运行期间比对程序路径，进程名仅保留在本机'
    : liveGames.length
      ? liveGames.map((g) => g.name + ' / ' + g.running).join(' · ')
      : db.background
        ? '关闭主窗口后在系统托盘继续监测'
        : '关闭主窗口后将停止监测'
  const info = `<div class="activityCard"><div class="syncBlock">
 ${ico('steam', 24)}<div><b>Steam 游戏时长</b><small>${db.steam.id ? '上次同步　' + date(db.steam.synced) : '绑定后可同步游戏时长'}</small></div>
 ${btn(db.steam.id ? 'steamSync' : 'steamPanel', 'scan', db.steam.id ? '同步时长' : '绑定 Steam')}</div>
 <div class="syncBlock">${ico('clock', 24)}<div><b>${esc(monitorState)}</b><small title="${esc(monitorDetail)}">${esc(monitorDetail)}</small></div>
 ${btn('tracking', db.track ? '' : 'clock', db.track ? '停止记录' : '授权并开启', '', db.track ? '' : 'primary')}</div></div>`
  const max = Math.max(1, synced[0]?.steam_minutes || 1)
  let ranking = ''
  if (!week && synced.length) {
    ranking = `<div class="subbar sectionTitle"><h3>${steam ? 'Steam 时长排行' : '游玩最多'}</h3><div class="space"></div>${steam ? '<small>' + synced.length + ' 款游戏</small>' : btn('range', 'right', '全部排行', '', '', 2)}</div>
 <div class="rankings">${synced
   .slice(0, steam ? synced.length : 3)
   .map((g, i) => rankedGame(g, i, max))
   .join('')}</div>`
  }
  if (steam && !synced.length)
    ranking = empty('steam', '暂无 Steam 时长', '同步游戏库后可查看各款游戏的时长。')
  let day = '',
    rows = ''
  if (!steam) {
    const gamesById = new Map(db.games.map((g) => [g.id, g]))
    const sessionIndices = new Map(db.sessions.map((s, i) => [s, i]))
    for (const s of history.slice(0, historyLimit)) {
      const g = gamesById.get(s.id),
        when = new Date(s.start * 1000)
      const current = when.toLocaleDateString('zh-CN', {
        year: 'numeric',
        month: 'long',
        day: 'numeric',
        weekday: 'short',
      })
      if (current !== day) {
        day = current
        rows += '<h4>' + day + '</h4>'
      }
      rows += `<div class="line record" data-session="${sessionIndices.get(s)}">${g ? art(g) : '<span></span>'}<b>${esc(g?.name || '已隐藏的游戏')}</b><code>${esc(s.process)}</code><span>${clip(when.getHours(), 2)}:${clip(when.getMinutes(), 2)} 开始</span><strong>${dur(s.seconds)}</strong></div>`
    }
    if (history.length > historyLimit)
      rows +=
        '<div class="loadSessions">' +
        btn('moreHistory', 'down', '继续显示 · 还剩 ' + (history.length - historyLimit) + ' 条') +
        '</div>'
    rows =
      `<div class="subbar sectionTitle"><h3>游玩记录</h3><div class="space"></div>${db.sessions.length ? btn('clear', '', '清空全部本地记录', '', 'danger') : ''}</div>` +
      (rows ||
        `<div class="noSession">${ico('time', 23)}${week ? '最近 7 天没有本地记录。' : db.track ? '下一次游玩的进程与时长会显示在这里。' : '开启本地计时后，可查看每次游玩的进程与时长。'}</div>`)
  }
  page(
    overview +
      info +
      (steam ? '' : `<section id="heatMap">${calendarBody()}</section>`) +
      ranking +
      rows +
      `<p class="timeHint">累计时长按游戏去重，不重复相加。热力图按实际记录的会话统计，不会分摊 Steam 累计时长。</p>`,
    tabs,
  )
}
function vaultDrawing() {
  return `<svg class="vaultArt" viewBox="0 0 240 170" aria-hidden="true" fill="none" stroke="currentColor" stroke-linejoin="round">
 <g opacity=".2" stroke-dasharray="3 5"><path d="M12 112L120 55 228 112 120 166Z M23 47v76 M217 47v76 M120 18v145 M3 86h233"/></g>
 ${[2, 1, 0].map((i) => `<g class="vPlate" transform="translate(0 ${i * 22})"><path d="M54 60v13l66 34 66-34V60" stroke-opacity=".55" fill="#141a1e"/><path d="M54 60l66-34 66 34-66 34Z" stroke-opacity="${i === 0 ? 1 : 0.5}" fill="#272d30"/><path d="M66 71l13 7m83 0 12-6" stroke-width="3"/><path d="M120 94v12" opacity=".5"/></g>`).join('')}
 <path d="M77 60l43-22 43 22-43 22Z" stroke-dasharray="4 3" opacity=".55"/>
 <path d="M107 60h26m-13-7v14" stroke-width="3"/><path d="M27 19h15m-15 0v12m186-12h-15m15 0v12M27 147h15m-15 0v-12m186 12h-15m15 0v-12"/>
 </svg>`
}
function revealStats() {
  cascade($$('.metricMain,.dataCell,.activityCard,.playRank,.record,.weekPlot'), 12, 10)
  $$('.rankFill,.weekFill')
    .slice(0, 12)
    .forEach((n, i) =>
      animateIn(
        n,
        [{ transform: n.classList.contains('weekFill') ? 'scaleY(0)' : 'scaleX(0)' }, { transform: 'none' }],
        640,
        80 + 30 * i,
      ),
    )
  const arc = $('.dialArc')
  if (arc)
    animateIn(
      arc,
      [{ strokeDashoffset: '100' }, { strokeDashoffset: arc.getAttribute('stroke-dashoffset') }],
      850,
      75,
    )
}
function studioHeading(g, save, dir, controls) {
  const shots = g.shots.length
  const bg = save || !shots ? backdrop(g) : '/shot/' + g.id + '/0?v=' + revision
  const metadata = save
    ? [
        ['备份', g.backups.length + ' 份'],
        ['最近备份', g.backups.length ? date(g.backups[0].stamp / 1000) : '暂无'],
        ['归档大小', bytesLabel(g.backups.reduce((s, b) => s + b.size, 0))],
      ]
    : [
        ['相册', shots + ' 张'],
        ['来源', dir ? '本机截图' : '未关联'],
      ]
  return `<div class="managerHead ${save ? 'vaultHead' : 'memoryHead'}" style="--picture:url(${bg})">
 <div class="headerArt"></div>
 <div class="managerCopy">
 <div class="kicker"><i></i>${save ? 'SAVE ARCHIVE' : 'PHOTO ARCHIVE'}　/　${esc(g.platform.toUpperCase())}</div>
 <h2 title="${esc(g.name)}">${esc(g.name)}</h2>
 <div class="metadata">${metadata.map(([l, v]) => `<span>${l} <b>${v}</b></span>`).join('')}</div>
 <div class="actions">${controls}</div></div>
 ${save ? '' : `<div class="printStack">${[2, 1, 0].map((i) => `<div style="--turn:${[4, -5, 10][i]}deg;--art:url(${g.shots[i] ? '/shot/' + g.id + '/' + i + '?v=' + revision : i === 0 ? backdrop(g) : i === 1 ? '/aurora' : '/harbor'})"></div>`).join('')}</div>`}
 </div>`
}
function bytesLabel(bytes) {
  if (bytes >= 1073741824) return (bytes / 1073741824).toFixed(1) + ' GB'
  if (bytes >= 1048576) return (bytes / 1048576).toFixed(1) + ' MB'
  return Math.ceil(bytes / 1024) + ' KB'
}
function archiveBody(g, dir) {
  const first = g.backups.length === 0
  return (
    `<section id="suggestions" ${dir ? 'hidden' : ''}></section><div id="driveSnapshots">${driveArchive(g)}</div>` +
    (first
      ? !dir
        ? ''
        : `<div class="archiveIntro">${vaultDrawing()}<div><div class="kicker"><i></i> SNAPSHOT　/　00</div><h3>创建第一份备份</h3><p>退出游戏后，保存当前目录的完整副本。<br>每次恢复前都会自动备份当时的存档。</p>${btn('saveFolder', 'folder', '查看存档文件')}</div></div>`
      : `<div class="sectionTitle"><h3>备份时间线</h3><small>${g.backups.length} 份</small></div>
 <div class="saveTimeline">${g.backups.map((b, i) => `<div class="snapshot"><i></i><span class="stamp">${clip(g.backups.length - i, 2)}</span><div><b>${b.portable ? '迁移备份' : b.downloaded ? 'OneDrive 导入' : b.safety ? '恢复前自动备份' : '手动备份'}${i === 0 ? '<em class="new">最新</em>' : ''}</b><small>${date(b.stamp / 1000)}</small></div><div class="space"></div><code title="${esc(b.source)}">${bytesLabel(b.size)}</code>${g.save && (b.source === g.save || (b.portable && !b.source)) ? btn('restore', 'time', '恢复', '', '', b.stamp) : !g.save ? '<small>请先关联存档目录</small>' : '<small>原目录已变更</small>'}</div>`).join('')}</div>`)
  )
}
function albumBody(g, dir) {
  if (!g.shots.length)
    return `<div class="albumIntro"><div class="aperture">${ico('photos', 38)}</div><div><div class="kicker"><i></i> GALLERY　/　00</div><h3>${dir ? '等待第一张截图' : '把游戏瞬间留在这里'}</h3>
 <p>${dir ? '将图片放入关联目录，刷新后即可浏览。' : '选择截图文件夹，按时间浏览。原图保留在原处。'}</p>${dir ? btn('albumFolder', 'folder', '打开截图目录') : ''}</div></div>`
  return `<div class="sectionTitle"><h3>全部截图</h3><small>${g.shots.length} 张</small><div class="space"></div>${btn('photo', 'max', '大图浏览', '', '', 0)}</div>
 <div class="photos">${g.shots.map((p, i) => `<button data-do="photo" data-val="${i}" title="${esc(p)}"><img loading="lazy" src="/shot/${g.id}/${i}?v=${revision}" alt="${esc(p.split(/[\\/]/).pop())}"><span>${clip(i + 1, 2)}　${esc(p.split(/[\\/]/).pop())}</span></button>`).join('')}</div>`
}
