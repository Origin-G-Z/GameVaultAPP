'use strict'

const langs = {
  en: '英语',
  ja: '日语',
  ko: '韩语',
  'zh-CN': '简体中文',
  'zh-TW': '繁体中文',
  fr: '法语',
  de: '德语',
  es: '西班牙语',
  ru: '俄语',
  it: '意大利语',
  pt: '葡萄牙语',
}
let lensSerial = 0,
  lensFrom = 'en',
  lensTo = 'zh-CN'
function lensMarkup() {
  const choices = (lang) =>
    Object.entries(langs)
      .map(([k, v]) => `<option value="${k}" ${lang === k ? 'selected' : ''}>${v}</option>`)
      .join('')
  return `<div class="lens">
    <div class="lensSource"><canvas id="lensCanvas" hidden></canvas><span>${ico('photos', 24)}<b>粘贴截图　Ctrl + V</b><small>按 Win + Shift + S 框选文字区域</small></span>
    <input hidden id="lensFile" type="file" accept="image/png,image/jpeg,image/webp,image/bmp"></div>
    <div class="lensBar">${btn('lensSnip', 'scan', '框选截图')}${btn('lensPick', 'folder', '选图')}${btn('lensRead', '', '重新识别')}<div class="space"></div>${btn('lensReset', 'close', '清空')}</div>
    <div class="lensLanguage"><select id="lensFrom" aria-label="原文语言">${choices(lensFrom)}</select>${ico('right', 16)}<select id="lensTo" aria-label="译文语言">${choices(lensTo)}</select></div>
    <textarea id="lensText" aria-label="原文" placeholder="本地识别结果可编辑，也可以直接输入原文" maxlength="12000"></textarea>
    <div id="lensStatus" role="status">图片只在本机识别。请先选择原文语言。</div>
    <div class="lensBar"><small>点击后仅将原文发给 MyMemory<br>请勿输入隐私信息</small><div class="space"></div>${btn('lensTranslate', 'right', '联网翻译', '', 'primary')}</div>
    <textarea id="lensResult" readonly aria-label="译文" placeholder="译文"></textarea>
    <div class="lensBar">${mini ? btn('lensNote', 'note', '追加到笔记草稿') : btn('lensBack', 'left', '返回相册')}<div class="space"></div>${btn('lensCopy', 'check', '复制译文')}</div>
  </div>`
}
function lensState(text, pending = false) {
  const status = $('#lensStatus')
  if (!status) return
  status.textContent = text
  for (const el of $$('.lens button,.lens select'))
    el.disabled = pending && el.dataset.do !== 'lensReset' && el.dataset.do !== 'lensBack'
  $('#lensText').readOnly = pending
}
function clearLens() {
  lensSerial++
  const canvas = $('#lensCanvas')
  canvas.width = canvas.height = 0
  canvas.hidden = true
  $('#lensText').value = $('#lensResult').value = ''
  lensState('已清空。图片只在本机识别。')
}
function loadLens(src, localFile = false) {
  const request = ++lensSerial
  const img = new Image()
  lensState('正在读取本机图片…', true)
  img.onload = () => {
    if (localFile) URL.revokeObjectURL(src)
    if (request !== lensSerial || !$('#lensCanvas')) return
    const w = img.naturalWidth,
      h = img.naturalHeight
    const scale = Math.min(4096 / w, 4096 / h, Math.sqrt(4194304 / (w * h)), w < 900 ? 1.6 : 1)
    const canvas = $('#lensCanvas')
    canvas.width = Math.max(4, Math.floor((w * scale) / 4) * 4)
    canvas.height = Math.max(1, Math.floor(h * scale))
    const ctx = canvas.getContext('2d', { willReadFrequently: true })
    ctx.fillStyle = '#fff'
    ctx.fillRect(0, 0, canvas.width, canvas.height)
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height)
    canvas.hidden = false
    $('#lensText').value = $('#lensResult').value = ''
    readLens()
  }
  img.onerror = () => {
    if (localFile) URL.revokeObjectURL(src)
    if (request === lensSerial) lensState('无法读取图片，请尝试 PNG 或 JPEG 文件。')
  }
  img.src = src
}
function readLens() {
  const canvas = $('#lensCanvas')
  if (canvas.hidden) return lensState('请先粘贴或选择图片。')
  try {
    const { width, height } = canvas
    const pixels = canvas.getContext('2d').getImageData(0, 0, width, height).data
    const gray = new Uint8Array(width * height)
    for (let i = 0; i < gray.length; i++)
      gray[i] = (77 * pixels[i * 4] + 150 * pixels[i * 4 + 1] + 29 * pixels[i * 4 + 2]) >> 8
    const parts = []
    for (let i = 0; i < gray.length; i += 16384)
      parts.push(String.fromCharCode(...gray.subarray(i, i + 16384)))
    lensState('Windows 正在本机识别…', true)
    send('ocr', { serial: ++lensSerial, width, height, pixels: btoa(parts.join('')), from: lensFrom })
  } catch {
    lensState('读取截图失败，请重新选择图片。')
  }
}
function acceptScreenshot(file) {
  if (!file || !/^image\/(png|jpeg|webp|bmp)$/i.test(file.type) || file.size > 64 * 1024 * 1024)
    return toast('请选择 64 MB 以内的 PNG、JPEG、WebP 或 BMP')
  loadLens(URL.createObjectURL(file), true)
}
document.addEventListener('paste', (e) => {
  if (!db || (!mini && modal !== 'translate') || (mini && selectingGame())) return
  const file = Array.from(e.clipboardData?.files || []).find((f) => f.type.startsWith('image/'))
  if (!file) return
  e.preventDefault()
  if (mini) helperTab('lens')
  acceptScreenshot(file)
})
document.addEventListener('change', (e) => {
  if (e.target.id === 'lensFile') {
    acceptScreenshot(e.target.files[0])
    e.target.value = ''
  }
  if (e.target.id === 'lensFrom' || e.target.id === 'lensTo') {
    lensFrom = $('#lensFrom').value
    lensTo = $('#lensTo').value
    $('#lensResult').value = ''
    lensState('切换原文语言后可点击「重新识别」。')
  }
})
document.addEventListener('input', (e) => {
  if (e.target.id === 'lensText') $('#lensResult').value = ''
})
window.translationResult = (serial, kind, text, error) => {
  if (serial !== lensSerial || !$('#lensText')) return
  if (error) return lensState(error)
  if (kind === 'ocr') {
    $('#lensText').value = text
    $('#lensResult').value = ''
    lensState('识别完成。请核对原文，确认后再翻译。')
  } else {
    $('#lensResult').value = text
    lensState('翻译完成 · MyMemory')
  }
}
function lensAction(action) {
  if (action === 'lensPhoto') {
    const g = game(selected)
    modal = 'translate'
    dialog('截图翻译', lensMarkup(), 'lensDialog')
    loadLens('/shot/' + g.id + '/' + albumIndex + '?v=' + revision)
    return
  }
  if (!$('#lensText')) return
  const text = $('#lensText').value.trim(),
    result = $('#lensResult').value
  switch (action) {
    case 'lensSnip':
      send('snip')
      lensState('框选完成后，回到这里按 Ctrl + V 粘贴。')
      break
    case 'lensRead':
      readLens()
      break
    case 'lensBack':
      backPanel()
      break
    case 'lensReset':
      clearLens()
      break
    case 'lensPick':
      $('#lensFile').click()
      break
    case 'lensTranslate':
      if (!text || lensFrom === lensTo) return lensState('请输入文字，并选择不同的原文和译文语言。')
      if (new TextEncoder().encode(text).length > 2000)
        return lensState('原文过长，请分段翻译，每次最多 2000 字节。')
      lensState('正在翻译…', true)
      send('translate', { serial: ++lensSerial, text, from: lensFrom, to: lensTo })
      break
    case 'lensCopy':
      if (!result) return toast('暂无译文')
      $('#lensResult').select()
      try {
        if (document.execCommand('copy')) return toast('已复制译文')
      } catch {}
      toast('请按 Ctrl + C 复制')
      break
    case 'lensNote': {
      if (!result) return toast('请先完成翻译')
      const field = $('#memo')
      const combined = field.value + (field.value ? '\n' : '') + result
      if (combined.length > field.maxLength) return toast('笔记空间不足，请先整理笔记')
      field.value = combined
      assistantInput(field)
      helperTab('tools')
      field.focus()
      break
    }
  }
}

const samples = []
const metricLabels = { cpu: 'CPU 使用率', gpu: 'GPU 最忙引擎', ram: '物理内存', vram: '专用显存' }
function monitorMarkup() {
  return `<div class="liveHead"><span class="kicker"><i></i>整机监测</span><div class="space"></div><small id="liveTime">采样中…</small></div>
  <div class="liveMetrics">${Object.entries(metricLabels)
    .map(
      ([key, label]) =>
        `<div><small>${label}</small><strong id="value-${key}">—</strong><svg viewBox="0 0 160 40" preserveAspectRatio="none"><path id="path-${key}"/></svg></div>`,
    )
    .join('')}</div>
  <div id="liveSession"></div><div id="liveShortcuts"></div>
  <p class="liveInfo">每两秒采样一次，折线显示最近一分钟。显存按窗口内峰值缩放。驱动不支持时显示不可用。</p>`
}
const clockText = (n) =>
  [Math.floor(n / 3600), Math.floor(n / 60) % 60, n % 60].map((x) => String(x).padStart(2, '0')).join(':')
function refreshSession() {
  if (!mini || !db || !$('#fieldSession')) return
  const g = game(selected)
  const time = g?.running ? db.sessions.findLast((s) => s.id === g.id && !s.remote)?.seconds || 0 : 0
  $('#fieldSession').textContent = g?.running ? ' · ' + clockText(time) : ''
  if (helperMode !== 'hardware') return
  $('#liveSession').innerHTML =
    `<span>${g?.running ? '本次游玩' : db.track ? '等待游戏启动' : '未开启游玩计时'}</span><strong>${g?.running ? clockText(time) : '—'}</strong>`
  const shortcuts = $('#liveShortcuts'),
    key = JSON.stringify([selected, g?.running, g?.dir, g?.save, g?.favorite])
  if (shortcuts.dataset.key === key) return
  shortcuts.dataset.key = key
  shortcuts.innerHTML = g
    ? [
        !g.running && !cloudOnly(g) && launchAction(g, 'primary'),
        btn('favorite', 'star', g.favorite ? '取消收藏' : '收藏', '', '', g.id),
        g.dir && btn('open', 'folder', '游戏目录'),
        g.save && btn('saveFolder', 'save', '存档目录'),
        btn('helperGuides', 'book', '攻略'),
        btn('helperLens', 'photos', '翻译'),
      ]
        .filter(Boolean)
        .join('')
    : ''
}
function graphPath(values, max) {
  let line = '',
    pen = false
  values.forEach((v, i) => {
    if (!Number.isFinite(v)) {
      pen = false
      return
    }
    line +=
      (pen ? 'L' : 'M') +
      (((30 - values.length + i) * 160) / 29).toFixed(1) +
      ',' +
      (38 - 36 * Math.min(1, v / max)).toFixed(1)
    pen = true
  })
  return line
}
window.hardwareSample = (data) => {
  if (!mini || !$('#liveTime') || helperMode !== 'hardware') return
  if (samples.length && data.at - samples.at(-1).at > 6) samples.length = 0
  data.ram = data.total ? (100 * data.used) / data.total : null
  samples.push(data)
  if (samples.length > 30) samples.shift()
  const gib = (n) => (n / 1073741824).toFixed(1)
  for (const k of Object.keys(metricLabels)) {
    const v = data[k],
      raw = samples.map((s) => s[k])
    $('#value-' + k).textContent = !Number.isFinite(v)
      ? samples.length < 2
        ? '采样中'
        : '不可用'
      : k === 'ram'
        ? gib(data.used) + ' / ' + gib(data.total) + ' GB'
        : k === 'vram'
          ? gib(v) + ' GB'
          : v + '%'
    $('#path-' + k).setAttribute('d', graphPath(raw, k === 'vram' ? Math.max(1, ...raw) : 100))
  }
  $('#liveTime').textContent = new Date(data.at * 1000).toLocaleTimeString('zh-CN', { hour12: false })
  refreshSession()
}
function pollHardware() {
  if (mini && db && helperMode === 'hardware' && !selectingGame() && !document.hidden) send('sample')
}
setInterval(pollHardware, 2000)
