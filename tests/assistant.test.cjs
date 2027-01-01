const test = require('node:test')
const assert = require('node:assert/strict')
const fs = require('node:fs')
const vm = require('node:vm')
const read = (file) => fs.readFileSync(require.resolve('../ui/' + file + '.js'), 'utf8')
function setup() {
  const noop = () => {}
  const input = { value: '', classList: { toggle: noop } }
  const status = { classList: { toggle: noop } }
  const calls = []
  const games = Array.from({ length: 13 }, (_, i) => ({
    id: 'steam' + (730 + i),
    name: i === 0 ? 'Counter-Strike 2' : '测试游戏 ' + i,
    platform: 'Steam',
    dir: i < 4 ? 'D:/Game' : '',
    running: i === 12 ? 'active' : '',
    favorite: i === 1,
    note: i === 2 ? '进度' : '',
    last: 1400 - i,
    steam_last: 0,
  }))
  const context = vm.createContext({
    document: { addEventListener: noop },
    setInterval: noop,
    send: noop,
    game: (id) => games.find((g) => g.id === id),
    db: { games, global_note: '通用内容' },
    selected: 'steam730',
    dirty: true,
    pending: false,
    $: (key) => (key === '#memo' ? input : key === '#fieldPicker' ? null : status),
    job: (k, data) => calls.push([k, data.id, data.text]),
    cloudOnly: (g) => !g.dir,
    lastTime: (g) => g.last,
    animateIn: noop,
    mini: true,
  })
  context.window = {}
  const run = (s) => vm.runInContext(s, context)
  const app = read('app')
  run(read('journal'))
  run(read('field'))
  run(app.slice(app.indexOf('function matches('), app.indexOf('function games()')))
  run(read('assistant'))
  run('helperCard=()=>{};updateGuideView=()=>{}')
  return { run, input, calls }
}
test('assistant filters and keyboard search support shortcuts, full-width digits and multiword queries', () => {
  const { run } = setup()
  assert.equal(run("listChoices(db.games,'all','cs2')[0].id"), 'steam730')
  assert.equal(run("listChoices(db.games,'all','７３０')[0].name"), 'Counter-Strike 2')
  assert.equal(run("listChoices(db.games,'recent','').length"), 10)
  assert.equal(run("listChoices(db.games,'recent','')[0].id"), 'steam742')
  assert.equal(run("listChoices(db.games,'favorites','steam 测试')[0].id"), 'steam731')
  assert.equal(run("listChoices(db.games,'installed','').length"), 4)
  assert.equal(run("listChoices(db.games,'notes','')[0].id"), 'steam732')
  assert.equal(run("listChoices(db.games,'favorites','cs2').length"), 0)
})
test('changing games waits for persistence and keeps a draft on failure', () => {
  const { run, input, calls } = setup()
  input.value = '任务 2'
  run("selectForHelper('steam732')")
  assert.deepEqual(calls, [['note', 'steam730', '任务 2']])
  assert.equal(run('selected'), 'steam730')
  run("finishNote('操作失败')")
  assert.equal(input.value, '任务 2')
  assert.ok(run('dirty'))
  run("selectForHelper('steam732');finishNote('已保存')")
  assert.equal(run('selected'), 'steam732')
  assert.equal(input.value, '进度')
  assert.ok(!run('dirty'))
})
test('an in-flight save cannot overwrite newer edits', () => {
  const { run, input } = setup()
  input.value = '草稿'
  run("selectForHelper('steam732')")
  input.value = '又修改了'
  run("finishNote('已保存')")
  assert.equal(run('selected'), 'steam730')
  assert.ok(run('dirty'))
  assert.equal(input.value, '又修改了')
})
test('idle, running, paused and finished clocks use the same units', () => {
  const { run } = setup()
  assert.equal(run('timerView({},25,100,false).text'), '25:00')
  assert.equal(run('timerView({alarm:175},25,100,false).text'), '01:15')
  assert.equal(run('timerView({alarm_paused:90,alarm_length:180},25,100,false).fraction'), 0.5)
  assert.equal(run('timerView({alarm_paused:3603},25,100,false).text'), '01:00:03')
  assert.equal(run('timerView({},25,100,true).text'), '00:00')
})
