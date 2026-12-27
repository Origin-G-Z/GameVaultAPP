// Drive the real animation clock deterministically, without launching a game.
const { test } = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')
const source = fs.readFileSync(require.resolve('../ui/experience.js'), 'utf8')
function scene(count, motion = true) {
  const games = Array.from({ length: count }, (_, i) => ({
    id: String(i),
    name: 'Game ' + i,
    platform: 'local',
  }))
  games.push({ id: 'missing', cloud: true }, { id: 'playing', running: true })
  const node = () => ({ focus() {}, style: { setProperty() {} }, classList: { add() {}, remove() {} } })
  let time = 100,
    callback = null,
    cards = []
  const env = vm.createContext({
    matchMedia: () => ({ matches: !motion }),
    db: { motion: true },
    featureID: '',
    filter: 0,
    modal: '',
    games: () => games,
    game: (id) => games.find((g) => g.id === id),
    cloudOnly: (g) => g.cloud,
    $: node,
    $$: (s) => (s === '.ticket' ? cards : []),
    lastTime: () => 0,
    art: () => '',
    btn: () => '',
    backdrop: () => '',
    esc: String,
    launchAction: () => '',
    toast() {},
    dialog: (_, html) => {
      cards = Array.from(html.matchAll(/class="ticket"/g), node)
    },
    performance: { now: () => time },
    requestAnimationFrame: (f) => {
      callback = f
      return 1
    },
    cancelAnimationFrame: () => {
      callback = null
    },
  })
  const run = (code) => vm.runInContext(code, env)
  run(source)
  const tick = (dt) => {
    time += dt
    const frame = callback
    callback = null
    frame?.(time)
  }
  return { run, tick }
}
test('no eligible titles and a single eligible title', () => {
  assert.equal(scene(0).run('drawGame();drawState'), null)
  const { run, tick } = scene(1)
  run('drawGame()')
  tick(16)
  assert.equal(run('drawState.done'), true)
  assert.equal(run('drawState.pick.id'), '0')
})
test('shortened and normal draws stay centered and exhaust the pool before repeating', () => {
  for (const count of [2, 3, 9, 36]) {
    const { run, tick } = scene(count)
    const seen = new Set()
    for (let i = 0; i < count; i++) {
      run('drawGame()')
      tick(0)
      tick(480)
      if (i % 2 === 0) {
        const before = run('drawState.center-(1-drawState.progress)*drawState.run')
        run('drawAction("drawStop")')
        assert.ok(Math.abs(before - run('drawState.center-(1-drawState.progress)*drawState.run')) < 1e-6)
        tick(260)
      } else tick(2700)
      assert.equal(run('drawState.done'), true)
      assert.equal(
        run('drawState.nearest===drawState.center && drawState.deck[drawState.nearest]===drawState.pick'),
        true,
      )
      assert.equal(run('drawAction("launch")'), true)
      seen.add(run('drawState.pick.id'))
    }
    assert.equal(seen.size, count)
    assert.ok(!seen.has('playing') && !seen.has('missing'))
  }
})
test('cancel clears the frame and reduced motion skips the reel', () => {
  const a = scene(6)
  a.run('drawGame();stopDraw()')
  a.tick(3000)
  assert.equal(a.run('recentlyDrawn.size'), 0)
  const b = scene(6, false)
  b.run('drawGame()')
  b.tick(1)
  assert.equal(b.run('drawState.done'), true)
})
test('a rapid navigation change cancels stale transition callbacks', async () => {
  const context = vm.createContext({
    matchMedia: () => ({ matches: false }),
    db: { motion: true },
    mini: false,
    tab: 0,
    modal: '',
    document: {
      documentElement: { dataset: {} },
      startViewTransition: (cb) => ({ run: cb, skipTransition() {}, finished: Promise.resolve() }),
    },
    $: () => null,
    $$: () => [],
  })
  vm.runInContext(source + '\nfunction go(value){tab=value}', context)
  vm.runInContext(
    'navigate(1); const first=activeTransition; navigate(2);first.run();activeTransition.run()',
    context,
  )
  await Promise.resolve()
  assert.equal(context.tab, 2)
})
