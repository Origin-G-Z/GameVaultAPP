'use strict'
let currentReport = null
function reportYears(records, now = new Date()) {
  const current = now.getFullYear(),
    years = new Set([current])
  for (const s of records) {
    if (!s.seconds) continue
    const last = Math.min(current, new Date((s.start + s.seconds - 1) * 1000).getFullYear())
    for (let y = Math.max(1970, new Date(s.start * 1000).getFullYear()); y <= last; y++) years.add(y)
  }
  return [...years].sort((a, b) => b - a)
}
function summarizeYear(records, year) {
  const start = new Date(year, 0, 1),
    end = new Date(year + 1, 0, 1)
  const days = dailyTotals(records, start, end)
  const months = Array(12).fill(0),
    ranked = new Map()
  let seconds = 0,
    streak = 0,
    longest = 0,
    peak = 0,
    bestDay = '',
    sessions = 0,
    marathon = 0
  for (const s of records) {
    const overlap = Math.min(+end / 1000, s.start + s.seconds) - Math.max(+start / 1000, s.start)
    if (overlap > 0) {
      sessions++
      marathon = Math.max(marathon, overlap)
    }
  }
  for (let d = start; d < end; d = plusDays(d, 1)) {
    const key = dayId(d),
      item = days.get(key)
    if (!item) {
      streak = 0
      continue
    }
    longest = Math.max(++streak, longest)
    months[d.getMonth()] += item.seconds
    seconds += item.seconds
    if (item.seconds > peak) {
      peak = item.seconds
      bestDay = key
    }
    for (const [id, time] of item.byGame) ranked.set(id, (ranked.get(id) || 0) + time)
  }
  const top = [...ranked].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
  return { year, seconds, months, top, longest, sessions, marathon, bestDay, peak, active: days.size }
}
function reportName(id) {
  const g = game(id)
  return !g || g.hidden ? '已隐藏的游戏' : g.name
}
function annualReport(year = 0) {
  const years = reportYears(db.sessions)
  if (!years.includes(year)) {
    year =
      years.find((y) =>
        db.sessions.some(
          (s) =>
            s.seconds &&
            s.start < +new Date(y + 1, 0, 1) / 1000 &&
            s.start + s.seconds > +new Date(y, 0, 1) / 1000,
        ),
      ) || years[0]
  }
  const r = (currentReport = summarizeYear(db.sessions, year))
  const lead = game(r.top[0]?.[0])
  const peak = Math.max(...r.months, 1)
  const options = years
    .map((y) => `<option value="${y}" ${year === y ? 'selected' : ''}>${y} 年</option>`)
    .join('')
  modal = 'annual'
  dialog(
    '年度报告',
    `<div class="yearLandscape" style="--art:url(${lead && !lead.hidden ? backdrop(lead) : '/ridge'})">
    <div class="yearTools"><select aria-label="报告年份" id="annualYear">${options}</select>${r.seconds ? btn('saveAnnual', 'download', '保存为图片') : ''}</div>
    <div class="yearCode">${year}　 /　 GAMEVAULT</div>
    <h2>${r.seconds ? metricTime(r.seconds) : '暂无记录'}</h2>
    <p>${r.seconds ? '年度游玩时长　·　' + r.sessions + ' 次游玩　·　' + r.top.length + ' 款游戏' : '本年度暂无游玩会话，可在常规设置中开启计时。'}</p></div>
    <section class="yearContent">
    <div class="yearStats">${[
      ['活跃天数', r.active + ' 天'],
      ['最长连续游玩', r.longest + ' 天'],
      ['单次最长', dur(r.marathon)],
      ['最投入的一天', r.bestDay ? r.bestDay.slice(5) + ' · ' + dur(r.peak) : '—'],
    ]
      .map(([k, v]) => `<div><small>${k}</small><b>${v}</b></div>`)
      .join('')}</div>
    <div class="yearGrid"><div><h3>月度时长</h3><div class="yearMonths">${r.months.map((n, i) => `<div title="${i + 1} 月 · ${dur(n)}"><i style="height:${(100 * n) / peak}%"></i><small>${i + 1}</small></div>`).join('')}</div>
    <p>${r.seconds ? '最活跃的月份　' + (r.months.indexOf(peak) + 1) + ' 月 · ' + dur(peak) : '尚未记录游玩时长'}</p></div>
    <div><h3>年度游戏 <small>TOP 05</small></h3>
    ${
      r.top
        .slice(0, 5)
        .map(
          ([id, sec], i) =>
            `<div class="yearRank"><em>0${i + 1}</em><b title="${esc(reportName(id))}">${esc(reportName(id))}</b><span>${dur(sec)}</span></div>`,
        )
        .join('') || '<p>记录第一局后即可生成排行。</p>'
    }</div></div>
    <p class="yearFoot">按本地日期统计实际会话，含已导入的跨设备记录。Steam 历史总时长不分摊到年份。</p></section>`,
    'yearDialog',
  )
}
document.addEventListener('change', (e) => {
  if (e.target.id === 'annualYear') annualReport(Number(e.target.value))
})
function saveAnnual() {
  const r = currentReport
  if (!r?.seconds || modal !== 'annual') return
  const sheet = document.createElement('canvas')
  sheet.width = 1200
  sheet.height = 1440
  const ctx = sheet.getContext('2d'),
    accent = getComputedStyle(document.documentElement).getPropertyValue('--accent')
  const bg = ctx.createLinearGradient(0, 0, 900, 1440)
  bg.addColorStop(0, '#303d49')
  bg.addColorStop(0.5, '#181d24')
  bg.addColorStop(1, '#101114')
  ctx.fillStyle = bg
  ctx.fillRect(0, 0, 1200, 1440)
  const text = (str, x, y, size, color = '#fff', width = 1050) => {
    ctx.fillStyle = color
    ctx.font = 'bold ' + size + 'px "Microsoft YaHei UI", sans-serif'
    ctx.fillText(str, x, y, width)
  }
  for (let i = 0; i < 3; i++) {
    ctx.fillStyle = accent
    ctx.fillRect(76 + i * 20, 73, 12, 38)
  }
  text('GAMEVAULT    /    ' + r.year, 158, 105, 36, accent)
  text('年度游玩报告', 76, 210, 64)
  text(dur(r.seconds), 76, 345, 105, accent)
  text(
    r.active +
      ' 天活跃     /     ' +
      r.sessions +
      ' 次游玩     /     ' +
      r.top.length +
      ' 款游戏     /     最长连续 ' +
      r.longest +
      ' 天',
    78,
    424,
    30,
  )
  text('月度时长', 76, 530, 38)
  r.months.forEach((n, i) => {
    const x = 80 + i * 88,
      h = (186 * n) / Math.max(...r.months)
    ctx.fillStyle = '#ffffff12'
    ctx.fillRect(x, 587, 58, 186)
    ctx.fillStyle = accent
    ctx.fillRect(x, 773 - h, 58, h)
    text(String(i + 1), x + 10, 818, 26)
  })
  text('年度游戏', 76, 924, 38)
  r.top.slice(0, 5).forEach(([id, sec], i) => {
    const y = 1000 + i * 70
    text('0' + (i + 1), 78, y, 34, accent)
    text(reportName(id), 168, y, 32, '#f7fafb', 660)
    ctx.textAlign = 'right'
    text(dur(sec), 1114, y, 30)
    ctx.textAlign = 'left'
  })
  text('GAMEVAULT    /    仅统计实际记录的游玩会话', 76, 1374, 24, '#aab5c0')
  send('saveReport', { year: r.year, png: sheet.toDataURL('image/png').split(',')[1] })
}
