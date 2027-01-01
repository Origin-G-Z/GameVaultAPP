'use strict'
// Artwork references are resolved from the built-ins and the Rust-managed collection.
const landscapes = { ridge: '环谷晨光', harbor: '落日空港', aurora: '极光前哨' }
let slideIndex = 0,
  featureID = '',
  paused = false,
  nextSlide = 0,
  studio = null,
  importing = null,
  savingLook = false
const sceneGame = (key) => (key?.startsWith('game:') ? game(key.slice(5)) : null)
const knownImage = (key) =>
  Object.hasOwn(landscapes, key) ||
  Object.hasOwn(db.gallery, key) ||
  !!(sceneGame(key) && !sceneGame(key).hidden)
function photoName(key) {
  if (Object.hasOwn(landscapes, key)) return landscapes[key]
  if (key === 'follow') return '跟随首页'
  if (key === 'none') return '纯色背景'
  return (
    sceneGame(key)?.name ||
    db.gallery[key]
      ?.split(/[\\/]/)
      .pop()
      .replace(/\.[^.]+$/, '') ||
    '图片已移除'
  )
}
function photoURL(key) {
  if (Object.hasOwn(landscapes, key)) return '/' + key
  if (Object.hasOwn(db.gallery, key) && /^local[0-9a-f]+$/.test(key))
    return '/gallery/' + key + '?v=' + revision
  const g = sceneGame(key)
  if (g && !g.hidden) return backdrop(g)
  return '/ridge'
}
function photoPos(key) {
  return key === 'ridge' ? '50% 18%' : key === 'harbor' ? '50% 25%' : key === 'aurora' ? '50% 37%' : '50% 50%'
}
function slides(look = db.appearance) {
  const available = look.slides.filter(knownImage)
  return available.length ? available : ['ridge']
}
function showcaseKey() {
  const g = game(featureID)
  if (g && !g.hidden) return 'game:' + g.id
  const gallery = slides()
  return gallery[slideIndex % gallery.length]
}
function setPhoto(host, key) {
  if (!host) return
  const src = photoURL(key)
  if (host.dataset.src === src) return
  host.dataset.src = src
  const image = new Image()
  image.alt = ''
  image.draggable = false
  image.style.objectPosition = photoPos(key)
  image.onload = () => {
    if (host.dataset.src !== src || !host.isConnected) return
    const prev = host.lastElementChild
    host.appendChild(image)
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        image.classList.add('revealed')
      }),
    )
    if (prev) setTimeout(() => prev.remove(), 650)
  }
  image.onerror = () => {
    image.onerror = null
    if (src !== '/ridge') image.src = '/ridge'
  }
  image.src = src
}
function paintLibrary(look = db.appearance, key = showcaseKey()) {
  const paper = $('#wallpaper')
  const active = !mini && !padMode && tab === 0 && look.background !== 'none'
  document.body.classList.toggle('withPaper', active)
  paper.hidden = !active
  if (!active) return
  paper.style.setProperty('--light', look.brightness / 100)
  paper.style.setProperty('--soft', look.blur + 'px')
  setPhoto(paper, look.background === 'follow' ? key : look.background)
}
function hero() {
  return `<section class="hero ${esc(db.scene)} ${db.motion ? 'moving' : ''}" ${collapsed ? 'hidden' : ''} aria-label="个人空间">
 <div class="view"></div><div class="shade"></div>
 <div class="dust">${Array.from({ length: 14 }, (_, i) => `<i style="--n:${i};left:${i * 7 + 2}%;top:${25 + ((i * 31) % 74)}%"></i>`).join('')}</div>
 <div class="intro"></div>
 <div class="sceneButtons">${btn('profile', 'brush', '装扮空间')}${btn('fold', 'up', '', '收起个人空间')}</div>
 <div id="pager"></div></section>`
}
function resume() {
  const gs = recent(),
    g = gs[0]
  if (!g)
    return `<div class="resume">${all().length ? btn('shuffle', 'dice', '随机推荐', '', 'primary') : btn('add', 'plus', '添加游戏', '', 'primary')}${btn('scan', 'scan', '扫描游戏', '', 'glass')}</div>`
  return `<div class="resume">
 ${g.running ? btn('details', 'pad', '正在游玩', '', 'primary', g.id) : launchAction(g, 'primary', '继续游玩')}
 <button class="last" data-do="feature" data-val="${g.id}" title="查看 ${esc(g.name)}">${art(g)}<span><b>${esc(g.name)}</b><small>${g.running ? sessionLabel(g.id) : '上次启动 · ' + relative(lastTime(g))}</small></span></button>
 <div class="recents">${gs
   .slice(1)
   .map(
     (item) =>
       `<button class="peek" data-do="feature" aria-label="查看 ${esc(item.name)}" data-val="${item.id}" title="${esc(item.name)}">${art(item)}</button>`,
   )
   .join('')}</div>
 ${gs.length > 1 ? btn('cycle', 'down', '', '最近游玩', 'cycle') : ''}</div>`
}
function greeting(player = db.player) {
  const now = new Date(),
    h = now.getHours(),
    greet = h < 5 ? '夜深了' : h < 11 ? '早上好' : h < 14 ? '中午好' : h < 18 ? '下午好' : '晚上好'
  const gs = all()
  return `<div class="kicker"><i></i>${now.getFullYear()}.${clip(now.getMonth() + 1, 2)}.${clip(now.getDate(), 2)}　${now.toLocaleDateString('zh-CN', { weekday: 'long' })}</div>
 <h1 title="${esc(player)}">${greet}，${esc(player)}<em>.</em></h1>
 <div class="stats">
 ${btn('filter', 'lib', gs.length + ' 款游戏', '查看全部游戏', '', 0)}
 ${btn('filter', 'star', gs.filter((g) => g.favorite).length + ' 已收藏', '查看收藏', '', 1)}
 ${btn('tab', 'clock', totalLabel(), '查看累计时长、Steam 同步与本地记录', '', 1)}
 </div><div id="resume">${resume()}</div>`
}
function featurePanel(g) {
  return `<div class="kicker">${btn('homeScene', 'left', '我的空间')} <span>/</span> ${esc(g.platform.toUpperCase())}</div>
 <h1 title="${esc(g.name)}">${esc(g.name)}</h1>
 <div class="gameInfo">${g.running ? '正在运行' : lastTime(g) ? '上次启动 · ' + relative(lastTime(g)) : '尚未启动'}　 ·　 累计 ${dur(playTime(g))}</div>
 <div class="resume">${g.running ? btn('details', 'pad', '运行中', '', 'primary', g.id) : launchAction(g, 'primary')}
 ${btn('details', 'right', '游戏详情', '', 'glass', g.id)}
 ${btn('favorite', 'star', '', g.favorite ? '取消收藏' : '加入收藏', g.favorite ? 'glass yes' : 'glass', g.id)}
 ${btn('saves', 'save', '', '管理存档', 'glass', g.id)}
 ${btn('shots', 'photos', '', '回忆相册', 'glass', g.id)}</div>`
}
function resetTimer() {
  nextSlide = Date.now() + db.appearance.interval * 1000
}
function paintShowcase(rebuild = true) {
  const section = $('.hero')
  if (!section) return
  const items = slides(),
    key = showcaseKey()
  slideIndex %= items.length
  paintTheme()
  paintLibrary()
  if (section.hidden) return
  const g = game(featureID)
  if (!g || g.hidden) featureID = ''
  section.classList.toggle('featured', !!featureID)
  const previous = section.contains(document.activeElement) ? document.activeElement.dataset.do : null
  if (rebuild) {
    const intro = $('.hero .intro')
    const changing = !!intro.children.length
    intro.innerHTML = featureID ? featurePanel(g) : greeting()
    if (changing) cascade(intro.children, 11, 15)
  }
  setPhoto($('.hero .view'), key)
  const dots =
    items.length <= 6
      ? items
          .map(
            (k, i) =>
              `<button class="dot ${i === slideIndex ? 'current' : ''}" aria-pressed="${i === slideIndex}" title="${esc(photoName(k))}" aria-label="切换到${esc(photoName(k))}" data-do="sceneAt" data-val="${i}"></button>`,
          )
          .join('')
      : `<b>${clip(slideIndex + 1, 2)} / ${items.length}</b>`
  const more = items.length > 1
  $('#pager').innerHTML = featureID
    ? `${btn('shuffle', 'dice', '换一款')}${btn('homeScene', 'left', '返回')}`
    : `<span class="shotTitle" title="${esc(photoName(key))}">${esc(photoName(key))}</span>
 ${
   more
     ? btn('shiftScene', 'left', '', '上一张', '', -1) +
       dots +
       btn('shiftScene', 'right', '', '下一张', '', 1) +
       (db.appearance.rotate
         ? btn('pauseScenes', paused ? 'play' : 'pause', '', paused ? '继续轮播' : '暂停轮播')
         : '')
     : ''
 }`
  if (previous && document.activeElement === document.body) {
    const target =
      previous === 'sceneAt' ? $('.dot.current') : section.querySelector('[data-do="' + previous + '"]')
    target?.focus({ preventScroll: true })
  }
  if (!nextSlide) resetTimer()
}
function showSlide(index) {
  const n = slides().length
  const rebuild = !!featureID
  featureID = ''
  slideIndex = (index + n) % n
  paintShowcase(rebuild)
  resetTimer()
}
function showFeatured(id) {
  const g = game(id)
  if (!g || g.hidden) return
  if (collapsed) {
    details(id)
    return
  }
  featureID = g.id
  main.scrollTo({ top: 0, behavior: db.motion ? 'smooth' : 'instant' })
  paintShowcase()
}
function pulse() {
  if (
    !db ||
    mini ||
    padMode ||
    tab ||
    collapsed ||
    featureID ||
    paused ||
    !db.appearance.rotate ||
    slides().length < 2
  )
    return
  if (
    document.hidden ||
    modal ||
    !menu.hidden ||
    main.scrollTop > 40 ||
    $('.hero:hover') ||
    $('.hero :focus-visible')
  ) {
    if (Date.now() >= nextSlide) resetTimer()
    return
  }
  if (Date.now() >= nextSlide) showSlide(slideIndex + 1)
}

// A drag starts only on the artwork, never over a launcher or other button.
let dragScene = null
document.addEventListener('pointerdown', (event) => {
  if (!event.isPrimary || event.button !== 0 || event.target.closest('button') || featureID || modal || !db)
    return
  const hero = event.target.closest('.hero')
  if (!hero || slides().length < 2) return
  dragScene = { x: event.clientX, y: event.clientY, id: event.pointerId }
  hero.setPointerCapture(event.pointerId)
})
document.addEventListener('pointerup', (event) => {
  if (!dragScene || dragScene.id !== event.pointerId) return
  const dx = event.clientX - dragScene.x,
    dy = event.clientY - dragScene.y
  dragScene = null
  if (Math.abs(dx) > 50 && Math.abs(dx) > Math.abs(dy) * 1.6 && !tab && !modal)
    showSlide(slideIndex + (dx < 0 ? 1 : -1))
})
document.addEventListener('pointercancel', () => {
  dragScene = null
})

// Decoration changes are kept in a draft. Import adds file references, never copies files.
function profile(pane = 'hero', gameId = '') {
  const look = structuredClone(db.appearance)
  look.slides = slides(look)
  if (!['none', 'follow'].includes(look.background) && !knownImage(look.background)) look.background = 'none'
  if (pane === 'paper' && gameId) look.background = 'game:' + gameId
  const active = pane === 'hero' ? look.slides[0] : look.background
  const source = active.startsWith('game:') ? 'games' : db.gallery[active] ? 'local' : 'art'
  studio = {
    back: modal === 'settings',
    pane,
    source,
    look,
    forget: [],
    player: db.player,
    accent: db.accent,
    scene: db.scene,
    motion: db.motion,
    query: '',
    preview: look.slides[0],
  }
  modal = 'profile'
  drawStudio()
}
function drawStudio() {
  const s = studio,
    look = s.look
  const paper = s.pane === 'paper',
    personal = s.pane === 'personal'
  const tabs = [
    ['hero', 'photos', '首页大图'],
    ['paper', 'brush', '游戏库壁纸'],
    ['personal', 'gear', '个人设置'],
  ]
  const colorChoices = ['#ffe52b', '#6affd5', '#ffa268', '#8fc6ff']
  const interval = [10, 20, 30, 60, 120]
  const control = personal
    ? `
 <label>玩家昵称<input id="player" maxlength="15" value="${esc(s.player)}"></label>
 <label>动态主题<select id="themeMode">${[
   ['fixed', '固定配色'],
   ['clock', '跟随时间 · 光线与配色'],
   ['art', '跟随大图 · 提取强调色'],
 ]
   .map(
     ([value, name]) => `<option value="${value}" ${look.theme === value ? 'selected' : ''}>${name}</option>`,
   )
   .join('')}</select></label>
 <label>首页光线<select id="scene">${[
   ['day', '晴空'],
   ['dusk', '暮色'],
   ['night', '极夜'],
 ]
   .map(([key, text]) => `<option value="${key}" ${s.scene === key ? 'selected' : ''}>${text}</option>`)
   .join('')}</select></label>
 <label>强调色<span class="swatches">${colorChoices.map((color, i) => `<input type="radio" class="color" name="accent" aria-label="${['柠檬黄', '薄荷绿', '琥珀橙', '冰川蓝'][i]}" style="--c:${color}" value="${color}" ${color === s.accent ? 'checked' : ''}>`).join('')}</span></label>
 <label class="inline"><input type="checkbox" id="motion" ${s.motion ? 'checked' : ''}>页面动效、抽选动画和动态场景</label>`
    : paper
      ? `
 <div class="wallmode">${btn('paperMode', 'photos', '独立壁纸', '', !['none', 'follow'].includes(look.background) ? 'on' : '', 'fixed')}${btn('paperMode', 'time', '跟随首页', '', look.background === 'follow' ? 'on' : '', 'follow')}${btn('paperMode', '', '纯色', '', look.background === 'none' ? 'on' : '', 'none')}</div>
 ${[
   ['brightness', '亮度', 15, 85, '%'],
   ['blur', '模糊', 0, 24, ' px'],
 ]
   .map(
     ([id, label, min, max, unit]) =>
       `<label class="tune">${label}<input type="range" id="${id}" min="${min}" max="${max}" value="${look[id]}" ${look.background === 'none' ? 'disabled' : ''}><output id="${id}Value">${look[id]}${unit}</output></label>`,
   )
   .join('')}`
      : `
 <div class="subbar"><label class="inline"><input type="checkbox" id="rotate" ${look.rotate ? 'checked' : ''}>自动轮播</label><div class="space"></div><select id="interval" aria-label="轮播间隔" ${look.rotate ? '' : 'disabled'}>${interval.map((n) => `<option value="${n}" ${look.interval === n ? 'selected' : ''}>${n >= 60 ? n / 60 + ' 分钟' : n + ' 秒'}</option>`).join('')}</select></div>
 <div id="slideHelp"></div>
 <div class="actions">${btn('onlySlide', '', '只用这张')}${btn('firstSlide', 'up', '设为首图')}</div>`
  dialog(
    '装扮空间',
    `<div class="studioTabs">${tabs.map(([id, k, t]) => btn('pane', k, t, '', s.pane === id ? 'on' : '', id)).join('')}</div>
 <div class="workbench">
 <div class="designPreview"><div class="sample ${s.scene}"><div id="samplePaper" class="frame"></div><div id="sampleHero" class="view frame"></div><b id="sampleName"></b><div class="mockGames">${recent()
   .slice(0, 5)
   .map((g) => art(g))
   .join('')}</div></div>
 <div id="imageName"></div>${personal ? '' : control}</div>
 <div class="studioOptions">${
   personal
     ? control
     : `
 <div class="sources">${[
   ['art', '内置场景'],
   ['local', '我的图片'],
   ['games', '游戏横幅'],
 ]
   .map(([id, t]) => btn('source', '', t, '', s.source === id ? 'on' : '', id))
   .join('')}<div class="space"></div>${btn('importPictures', 'plus', '导入', '选择本地图片，可多选')}</div>
 ${s.source === 'games' ? '<input id="artQuery" type="search" placeholder="搜索游戏横幅" value="' + esc(s.query) + '">' : ''}
 <div id="galleryGrid"></div>
 <small>${s.source === 'local' ? '导入只记录图片路径，移除不会删除原图。' : paper ? '点击图片即预览独立壁纸，可调节左侧滑块。' : '点图片预览并加入轮播，点左上角编号可移出。'}</small>`
 }</div>
 </div>
 <div class="actions studioFooter">${btn('resetSpace', '', '恢复本页默认')}<div class="space"></div>${!tab ? btn('review', 'max', '整页预览') + btn('backStudio', 'left', '返回编辑') : ''}${btn('backPanel', '', s.back ? '返回设置' : '取消')}${btn('saveProfile', 'check', '应用设置', '', 'primary')}</div>`,
    'studio',
  )
  $('.studio').scrollTop = 0
  drawGallery()
  previewStudio()
}
function drawGallery() {
  const grid = $('#galleryGrid')
  if (!grid) return
  const { source, look, pane, forget, query } = studio
  const keys =
    source === 'art'
      ? Object.keys(landscapes)
      : source === 'local'
        ? Object.keys(db.gallery).filter((k) => !forget.includes(k))
        : all()
            .filter((g) => g.banner && matches(g, query))
            .map((g) => 'game:' + g.id)
  const previous = grid.scrollTop
  grid.innerHTML =
    keys
      .map((k) => {
        const n = pane === 'paper' ? (k === look.background ? 1 : 0) : look.slides.indexOf(k) + 1
        return `<div class="tile">${source === 'local' ? btn('forget', 'close', '', '移出图片库', 'removePic', k) : ''}
   <button data-do="pickArt" data-val="${esc(k)}" class="artPick ${n ? 'picked' : ''}" aria-pressed="${!!n}" title="${esc(photoName(k))}">
    <img loading="lazy" src="${photoURL(k)}" style="object-position:${photoPos(k)}" alt=""><span>${esc(photoName(k))}</span>${n && pane === 'paper' ? `<b>${ico('check', 15)}</b>` : ''}
   </button>${n && pane === 'hero' ? btn('removeSlide', '', String(n), '从轮播移出 ' + photoName(k), 'sequence', k) : ''}</div>`
      })
      .join('') ||
    `<div class="noPics">${ico('photos', 28)}${source === 'local' ? '导入本地图片，可一次选择多张' : '没有匹配的本地游戏横幅'}</div>`
  grid.scrollTop = previous
}
function reviewHome() {
  const s = studio
  if (!s || tab !== 0 || !$('.hero')) return
  if (!s.full) s.scroll = main.scrollTop
  s.full = true
  layer.classList.add('review')
  const section = $('.hero')
  section.hidden = false
  section.className =
    'hero ' +
    themePaint(document.documentElement, s.look, s.accent, s.scene, photoURL(s.preview)) +
    (s.motion ? ' moving' : '')
  $('.hero .intro').innerHTML = greeting(s.player.trim() || '玩家')
  $('#pager').textContent = photoName(s.preview)
  main.scrollTop = 0
  setPhoto($('.hero .view'), s.preview)
  paintLibrary(s.look, s.preview)
  $('[data-do="backStudio"]').focus({ preventScroll: true })
}
function endReview() {
  if (!studio?.full) return
  studio.full = false
  layer.classList.remove('review')
  document.documentElement.style.setProperty('--accent', db.accent)
  library()
  main.scrollTop = studio.scroll
  $('[data-do="review"]')?.focus({ preventScroll: true })
}
function previewStudio() {
  if (!studio || modal !== 'profile') return
  const s = studio,
    look = s.look
  const banner = s.preview
  const paper = look.background === 'follow' ? banner : look.background
  const sample = $('.studio .sample')
  sample.className =
    'sample ' +
    themePaint($('.studio'), look, s.accent, s.scene, photoURL(banner)) +
    (s.pane === 'paper' ? ' showingPaper' : '')
  const bg = $('#samplePaper')
  bg.style.filter = 'brightness(' + look.brightness + '%) blur(' + look.blur / 2 + 'px)'
  bg.hidden = paper === 'none'
  if (!bg.hidden) setPhoto(bg, paper)
  setPhoto($('#sampleHero'), banner)
  $('#sampleName').textContent = s.player || '玩家'
  $('#imageName').textContent = photoName(s.pane === 'paper' ? look.background : banner)
  if ($('#scene')) $('#scene').disabled = look.theme === 'clock'
  for (const radio of $$('.studio input.color')) radio.disabled = look.theme !== 'fixed'
  const help = $('#slideHelp')
  if (help)
    help.textContent = look.rotate
      ? look.slides.length > 1
        ? '已选 ' + look.slides.length + ' 张，按编号顺序轮播'
        : '再选一张图片即可轮播'
      : '固定显示第一张图片，仍可手动切换'
}
function chooseArt(key) {
  const s = studio,
    a = s.look
  if (s.pane === 'paper') {
    a.background = key
    s.fixed = key
    $$('.wallmode button').forEach((b) => b.classList.toggle('on', b.dataset.val === 'fixed'))
    $$('.tune input').forEach((el) => (el.disabled = false))
    drawGallery()
    previewStudio()
    return
  }
  if (!a.rotate) {
    a.slides = [key]
    s.preview = key
  } else if (a.slides.includes(key)) {
    s.preview = key
  } else {
    if (a.slides.length >= 16) return toast('最多选择 16 张轮播图')
    a.slides.push(key)
    s.preview = key
  }
  drawGallery()
  previewStudio()
}
function onStudioInput(el) {
  if (!studio || modal !== 'profile') return
  const s = studio
  switch (el.id) {
    case 'brightness':
    case 'blur':
      s.look[el.id] = +el.value
      $('#' + el.id + 'Value').textContent = el.value + (el.id === 'blur' ? ' px' : '%')
      break
    case 'rotate':
      s.look.rotate = el.checked
      $('#interval').disabled = !el.checked
      if (!el.checked && s.preview !== s.look.slides[0])
        s.look.slides = [s.preview, ...s.look.slides.filter((k) => k !== s.preview)]
      drawGallery()
      break
    case 'interval':
      s.look.interval = +el.value
      break
    case 'player':
      s.player = el.value
      break
    case 'motion':
      s.motion = el.checked
      break
    case 'themeMode':
      s.look.theme = el.value
      break
    case 'scene':
      s.scene = el.value
      break
    case 'artQuery':
      s.query = el.value
      drawGallery()
      return
    default:
      if (el.name === 'accent') s.accent = el.value
      else return
  }
  previewStudio()
}
function studioAction(action, val) {
  const s = studio
  switch (action) {
    case 'profile':
      profile()
      break
    case 'paper':
      profile('paper', val)
      break
    case 'pane':
      s.pane = val
      drawStudio()
      break
    case 'source':
      s.source = val
      drawStudio()
      break
    case 'importPictures':
      if (pending) return
      importing = Object.keys(db.gallery)
      job('importPictures')
      break
    case 'pickArt':
      chooseArt(val)
      break
    case 'removeSlide':
      if (s.look.slides.length === 1) return toast('请至少保留一张首页大图')
      s.look.slides = s.look.slides.filter((id) => id !== val)
      if (s.preview === val) s.preview = s.look.slides[0]
      drawGallery()
      previewStudio()
      break
    case 'review':
      reviewHome()
      break
    case 'backStudio':
      endReview()
      break
    case 'onlySlide':
      s.look.slides = [s.preview]
      s.look.rotate = false
      drawStudio()
      break
    case 'firstSlide':
      s.look.slides = [s.preview, ...s.look.slides.filter((k) => k !== s.preview)]
      drawGallery()
      previewStudio()
      break
    case 'paperMode':
      if (!['none', 'follow'].includes(s.look.background)) s.fixed = s.look.background
      s.look.background = val === 'fixed' ? s.fixed || 'aurora' : val
      drawStudio()
      break
    case 'forget':
      s.forget.push(val)
      s.look.slides = s.look.slides.filter((k) => k !== val)
      if (!s.look.slides.length) s.look.slides = ['ridge']
      if (s.preview === val) s.preview = s.look.slides[0]
      if (s.look.background === val) s.look.background = 'none'
      if (s.fixed === val) s.fixed = ''
      drawStudio()
      break
    case 'resetSpace':
      if (s.pane === 'paper') {
        Object.assign(s.look, { background: 'aurora', brightness: 35, blur: 3 })
        s.fixed = 'aurora'
      } else if (s.pane === 'hero') {
        Object.assign(s.look, { slides: Object.keys(landscapes), rotate: true, interval: 20 })
        s.preview = 'ridge'
      } else {
        s.look.theme = 'fixed'
        Object.assign(s, { player: '玩家', motion: true, scene: 'day', accent: '#ffe52b' })
      }
      s.source = 'art'
      drawStudio()
      break
    case 'saveProfile':
      if (pending) return
      savingLook = true
      job('profile', {
        player: s.player,
        accent: s.accent,
        motion: s.motion,
        scene: s.scene,
        appearance: s.look,
        forget: s.forget,
      })
      break
    default:
      return false
  }
  return true
}
function spaceAction(action, val) {
  switch (action) {
    case 'homeScene':
      featureID = ''
      paintShowcase()
      resetTimer()
      break
    case 'feature':
      showFeatured(val)
      break
    case 'shuffle':
      drawGame()
      break
    case 'shiftScene':
      showSlide(slideIndex + Number(val))
      break
    case 'sceneAt':
      showSlide(+val)
      break
    case 'pauseScenes':
      paused = !paused
      resetTimer()
      paintShowcase(false)
      break
    default:
      return studioAction(action, val)
  }
  return true
}
function finishStudio(msg) {
  if (importing && (!msg || msg.includes('失败'))) importing = null
  if (savingLook) {
    savingLook = false
    if (msg && !msg.includes('失败')) {
      if (modal === 'profile' && studio?.back) backPanel()
      else if (modal === 'profile') hide()
      featureID = ''
      paused = false
      slideIndex = 0
      nextSlide = 0
      if (!tab && !padMode && collapsed) {
        collapsed = false
        remember('collapsed', 0)
      }
      oldStructure = ''
    }
  }
}
function photosImported() {
  if (!importing || pending) return
  const added = Object.keys(db.gallery).filter((k) => !importing.includes(k))
  importing = null
  if (!studio || modal !== 'profile') return
  studio.source = 'local'
  if (added.length) {
    if (studio.pane === 'paper') studio.look.background = added[0]
    else {
      studio.look.slides = added.slice(0, 16)
      studio.look.rotate = added.length > 1
      studio.preview = added[0]
    }
  }
  drawStudio()
}
