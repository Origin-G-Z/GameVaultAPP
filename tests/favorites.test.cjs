// Run the real update handler against a minimal home view and a fake desktop bridge.
const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')
function harness() {
  const noop = () => {}
  const element = () => ({
    addEventListener: noop,
    style: { setProperty: noop },
    classList: { toggle: noop },
    setAttribute: noop,
    children: [{}],
    lastChild: { textContent: '' },
  })
  const main = element(),
    counter = element(),
    button = { ...element(), dataset: { val: 'g1' }, closest: () => null }
  button.classList.toggle = (key, value) => {
    if (key === 'yes') button.checked = value
  }
  const header = element(),
    body = element()
  const document = {
    addEventListener: noop,
    body,
    documentElement: element(),
    querySelector: (selector) =>
      ({ '#main': main, '#header': header, '.hero [data-do="filter"][data-val="1"]': counter })[selector] ||
      null,
    querySelectorAll: (selector) => (selector === '[data-do="favorite"]' ? [button] : []),
  }
  const window = { addEventListener: noop, ipc: { postMessage: noop } }
  const ctx = vm.createContext({
    document,
    window,
    location: { pathname: '/' },
    setInterval: noop,
    matchMedia: () => ({ matches: false }),
  })
  const exec = (s) => vm.runInContext(s, ctx)
  for (const src of ['journal', 'assistant', 'panels', 'experience', 'space', 'app'])
    exec(fs.readFileSync(require.resolve('../ui/' + src + '.js'), 'utf8'))
  exec(
    'let renders=0,grids=0;render=()=>renders++;grid=()=>grids++;closeMenu=()=>{};slideIndex=1;nextSlide=12345',
  )
  const state = {
    track: false,
    steam: { id: '' },
    games: [{ id: 'g1', favorite: false, shots: [], backups: [] }],
    sessions: [],
  }
  const update = () => window.update(structuredClone(state), false)
  update()
  return { exec, state, update, counter, button }
}
test('favorite broadcasts update star and count without rendering the homepage or resetting its clock', () => {
  const { exec, state, update, counter, button } = harness()
  for (const flag of [true, false, true, false]) {
    state.games[0].favorite = flag
    update()
    assert.equal(button.checked, flag)
    assert.equal(counter.lastChild.textContent, (flag ? '1' : '0') + ' 已收藏')
    assert.equal(exec('renders'), 1)
    assert.equal(exec('slideIndex'), 1)
    assert.equal(exec('nextSlide'), 12345)
  }
  state.games[0].name = 'renamed'
  update()
  assert.equal(exec('renders'), 2)
})
test('absolute timer patches preserve the hero and reject stale indices', () => {
  const { exec, state, update } = harness()
  state.games[0].running = 'app.exe'
  state.sessions = [{ id: 'g1', seconds: 7 }]
  update()
  const renders = exec('renders')
  exec("window.timeDelta([[0,0,'g1',120,8]])")
  exec("window.timeDelta([[0,0,'g1',120,8],[0,0,'old',1,1],[0,3,'g1',2,2]])")
  assert.equal(exec('db.games[0].seconds'), 120)
  assert.equal(exec('db.sessions[0].seconds'), 8)
  assert.equal(exec('renders'), renders)
})
