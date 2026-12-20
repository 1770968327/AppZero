// All file operations run under the driver's isolated profile, never the real media library.
import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile, utimes, readdir } from 'node:fs/promises'
import { join, dirname } from 'node:path'
import { scenario } from '../support/browser.mjs'

const small = process.argv.includes('--small')
const name = small ? 'videos-small' : 'videos'
function synthetic() {
  const make = (type, len) => {
    const a = Buffer.alloc(len + 8)
    a.writeUInt32BE(len + 8)
    a.write(type, 4)
    return a
  }
  const meta = make('moov', 168)
  meta.write('mvhd', 8)
  meta.writeUInt32BE(100, 24)
  meta.writeUInt32BE(400, 28)
  meta.write('hdlr', 50)
  meta.write('vide', 62)
  meta.write('tkhd', 70)
  meta.writeUInt32BE(640 * 65536, 150)
  meta.writeUInt32BE(360 * 65536, 154)
  return Buffer.concat([make('ftyp', 8), meta, make('mdat', 400)])
}
await scenario(
  name + '-scope',
  async ({ p, info, requests, navigate, click, btn, dlg, call, ops, shot }) => {
    p.setDefaultTimeout(15000)
    assert.match(info.root, /\\AppZeroLab-[a-f0-9]{32}$/)
    const custom = join(info.root, 'User', '移动磁盘')
    const videos = join(info.root, 'User', 'Videos')
    await mkdir(custom, { recursive: true })
    await mkdir(videos, { recursive: true })
    await writeFile(join(custom, '自选录像.mp4'), synthetic())
    await writeFile(join(videos, '默认录像.mp4'), synthetic())

    await navigate('视频管理')
    await click('扫描范围')
    await btn('保存设置', dlg).waitFor()
    requests.push(join(custom, '不存在的目录'))
    await click('添加目录', dlg)
    await click('保存并立即扫描', dlg)
    await p.getByText('请选取存在且不同的本地目录').waitFor()
    assert.equal(ops.includes('videoScanStart'), false)
    assert.deepEqual((await call({ op: 'videoList' })).config.sources, [])
    await click('移除目录', dlg)
    requests.push(custom)
    await click('添加目录', dlg)
    await btn('移除目录', dlg).waitFor()
    await click('保存并立即扫描', dlg)
    await btn('查看 自选录像.mp4').waitFor()
    await btn('扫描视频').waitFor()
    const selected = await call({ op: 'videoList' })
    assert.deepEqual(
      selected.config.sources.map((s) => s.path),
      [custom],
    )
    assert.equal(selected.catalog.scope, 'custom')
    assert.deepEqual(
      selected.catalog.items.map((v) => v.path),
      [join(custom, '自选录像.mp4')],
    )

    await p.locator('.toast').filter({ hasText: '找到 1 个视频' }).waitFor({ state: 'hidden' })
    await click('扫描范围')
    const footer = dlg.locator('.modal-foot')
    assert(await footer.evaluate((el) => el.scrollWidth <= el.clientWidth))
    await shot(name + '-scope')
    await click('移除目录', dlg)
    await click('保存并立即扫描', dlg)
    await btn('查看 默认录像.mp4').waitFor()
    await btn('扫描视频').waitFor()
    const automatic = await call({ op: 'videoList' })
    assert.deepEqual(automatic.config.sources, [])
    assert.equal(automatic.catalog.scope, 'quick')
    assert(automatic.catalog.items.some((v) => v.path === join(videos, '默认录像.mp4')))

    await click('扫描范围')
    requests.push(custom)
    await click('添加目录', dlg)
    await btn('移除目录', dlg).waitFor()
    await click('保存设置', dlg)
    await dlg.waitFor({ state: 'hidden' })
    const saved = await call({ op: 'videoList' })
    assert.deepEqual(
      saved.config.sources.map((s) => s.path),
      [custom],
    )
    assert.deepEqual(
      ops.filter((op) => op === 'videoConfig' || op === 'videoScanStart'),
      ['videoConfig', 'videoConfig', 'videoScanStart', 'videoConfig', 'videoScanStart', 'videoConfig'],
    )
  },
  { viewport: small ? { width: 850, height: 480 } : undefined, nativeScrollbars: true, redactPaths: true },
)

await scenario(
  name,
  async ({
    p,
    click,
    call,
    btn,
    menu,
    info,
    settle,
    navigate,
    requests,
    dlg,
    close,
    shot,
    confirm,
    wait,
  }) => {
    p.setDefaultTimeout(15000)
    assert.match(info.root, /\\AppZeroLab-[a-f0-9]{32}$/)
    const base = join(info.root, 'User')
    const store = join(base, 'Videos', '归档')
    const alt = join(base, '移动磁盘', '临时接收')
    const real = process.env.APPZERO_VIDEO_TEST
    const content = real ? await readFile(real) : synthetic()
    const movie2 = process.env.APPZERO_VIDEO_SECOND
      ? await readFile(process.env.APPZERO_VIDEO_SECOND)
      : Buffer.concat([content, content])
    const put = async (path, buf, age = 0) => {
      const f = join(base, path)
      await mkdir(dirname(f), { recursive: true })
      await writeFile(f, buf)
      const date = new Date(Date.now() - 86400000 * (age + 1))
      await utimes(f, date, date)
      return f
    }
    await mkdir(store, { recursive: true })
    await mkdir(alt, { recursive: true })
    const wx = await put('Documents/xwechat_files/wxid_01/msg/video/2026-12/聊天短片.mp4', content)
    await put('Videos/海岸剪辑.mp4', movie2, 1)
    await put('Documents/Tencent Files/1088/nt_qq/nt_data/Video/2026-12/Ori/演示录屏.mp4', content, 2)
    await put('Documents/WeChat Files/wxid_02/FileStorage/Video/2026-12/旅行素材.mp4', movie2, 3)
    await put('Downloads/Telegram Desktop/画面测试.mp4', content, 4)
    await put('Documents/Tencent Files/1333/FileRecv/会议.mp4', content, 5)
    await put('Videos/冬季演示.mp4', content, 6)
    await put('Downloads/QQ/来源未确认.mp4', content, 7)
    await put('Videos/未传完.mp4', content.subarray(0, 68), 8)
    await put('Documents/xwechat_files/wxid_01/msg/video/2026-12/密文.dat', Buffer.from('encrypted'), 9)
    if (real) {
      assert.equal((await call({ op: 'videoList' })).bundled, true)
    }
    const check = async () => {
      await settle()
      const over = await p.evaluate(() =>
        [
          ...document.querySelectorAll(
            '.sidebar nav,.nav-list,.vm-table,.page,.page-heading,.vm-bar,.tabs,.vm-grid,.vm-batch,.vm-foot,.vm-fields,.modal,.vm-filter,.vm-options .vm-line',
          ),
        ]
          .filter(
            (n) =>
              n.clientWidth &&
              (n.scrollWidth > n.clientWidth || (n.matches('nav') && n.scrollHeight > n.clientHeight)),
          )
          .map((n) => [n.className, n.scrollWidth - n.clientWidth, n.scrollHeight - n.clientHeight]),
      )
      assert.deepEqual(over, [])
    }
    assert.deepEqual((await p.locator('nav .nav-btn').allTextContents()).slice(2, 5), [
      '游戏与 MOD',
      '视频管理',
      '空间分析',
    ])
    await navigate('视频管理')
    await btn('智能扫描').waitFor()
    await check()
    await shot(name + '-welcome')
    if (real) {
      await click('启用视频封面与解码增强')
      await click('启用随附组件', dlg)
      await confirm('核对并启用')
      await dlg.getByText('FFmpeg 已启用', { exact: false }).first().waitFor({ timeout: 30000 })
      await close()
    }
    await click('智能扫描')
    await btn('查看 聊天短片.mp4').waitFor()
    const list = async () => (await call({ op: 'videoList' })).catalog.items
    const clips = await list()
    assert.equal(clips.length, 9)
    assert.equal(clips.filter((r) => r.kind === 'wechat').length, 2)
    assert.equal(clips.filter((r) => r.kind === 'qq').length, 2)
    assert.equal(clips.filter((r) => !!r.warning).length, 1)
    if (real) await p.locator('.vm-thumb img').first().waitFor()
    await check()
    if (real)
      await p
        .locator('.toast')
        .filter({ hasText: /找到 9 个视频/ })
        .waitFor({ state: 'hidden' })
    await p.mouse.move(1, 1)
    await shot(name + '-list')
    assert.equal(clips.find((v) => v.kind === 'telegram').eligible, false)
    await click('微信')
    assert.equal(await p.locator('.vm-grid.app-row').count(), 2)
    await click('查看 聊天短片.mp4')
    await dlg
      .getByText(/wxid_01/)
      .first()
      .waitFor()
    await close()
    await click('QQ')
    assert.equal(await p.locator('.vm-grid.app-row').count(), 2)
    await click('全部视频')
    await click('收纳规则')
    await dlg.getByText('自动收纳', { exact: true }).waitFor()
    requests.push(store)
    await click('选择收纳目录', dlg)
    await check()
    await shot(name + '-rules')
    await click('保存设置', dlg)
    await settle()
    await click('收纳预览')
    await dlg.getByText(/将处理 4 项/).waitFor()
    await check()
    await shot(name + '-preview')
    await click('取消', dlg)
    await settle()
    assert.equal((await readdir(store)).length, 0)
    await click('收纳预览')
    await click('确认收纳', dlg)
    await settle()
    await p.getByText('已收纳', { exact: true }).first().waitFor()
    assert.equal((await list()).filter((v) => v.archived).length, 4)
    assert.deepEqual(await readFile(wx), content)
    const archived = (await list()).find((v) => v.name === '聊天短片.mp4').archived
    assert.deepEqual(await readFile(archived), content)
    await click('查找重复')
    await p.getByText(/完整内容指纹/).waitFor()
    await check()
    assert((await list()).filter((v) => v.duplicate).length >= 7)
    await click('内容重复')
    await click('本地视频')
    await click('批量操作')
    await p.getByRole('checkbox', { name: '选择 海岸剪辑.mp4', exact: true }).click()
    await check()
    await shot(name + '-batch')
    await click('批量处理')
    await menu('批量收藏')
    await settle()
    assert((await list()).find((v) => v.name === '海岸剪辑.mp4').favorite)
    await click('批量处理')
    await menu('设置标签')
    await dlg.getByPlaceholder('输入标签').fill('风景 收藏')
    await click('保存标签', dlg)
    await settle()
    await click('退出多选')
    const search = p.getByPlaceholder('搜索视频、账号或标签')
    await search.fill('风景')
    await settle()
    assert.equal(await p.locator('.vm-grid.app-row').count(), 1)
    await search.fill('')
    await click('全部视频')
    await click('更多视频工具')
    await menu('整理记录与撤回')
    assert.equal(await dlg.getByRole('button', { name: '撤回' }).count(), 4)
    await dlg.getByRole('button', { name: '撤回' }).first().click()
    await confirm('确认撤回')
    await settle()
    assert.equal((await list()).filter((v) => v.archived).length, 3)
    await close()
    await click('扫描范围')
    requests.push(alt)
    await click('添加目录', dlg)
    await dlg.getByLabel('视频来源').selectOption('qq')
    await dlg.getByLabel('账号别名').fill('工作')
    await click('收纳规则', dlg)
    await dlg.getByRole('switch', { name: '自动收纳' }).click()
    await click('保存设置', dlg)
    await confirm('启用自动收纳')
    await settle()
    assert((await call({ op: 'videoList' })).config.auto)
    const fresh = await put('移动磁盘/临时接收/新视频.mp4', movie2)
    await call({ op: 'videoTick' })
    assert(!(await list()).find((v) => v.name === '新视频.mp4').archived)
    await call({ op: 'videoTick' })
    const copy = (await list()).find((v) => v.name === '新视频.mp4').archived
    assert(copy.includes('工作'))
    assert.deepEqual(await readFile(copy), await readFile(fresh))
    assert.equal((await call({ op: 'videoTick' })).success, 0)
    await p.evaluate(() => window.dispatchEvent(new Event('video-refreshed')))
    await btn('查看 新视频.mp4').waitFor()
    await click('更多视频工具')
    await menu('隐私与组件')
    await dlg.getByRole('switch', { name: '隐私模式' }).click()
    await click('保存设置', dlg)
    await confirm('启用自动收纳')
    await settle()
    assert.equal(await p.locator('.vm-thumb img').count(), 0)
    await click('更多视频工具')
    await menu('查找相似视频')
    await p.getByText(/仅供比较/).waitFor()
    if (real)
      assert(
        (await list()).some((v) => v.similar),
        'different encodings should have similar frames',
      )
    await click('画面相似')
    await click('更多视频工具')
    await menu('检查视频完整性')
    await p.getByText(/解码/).first().waitFor()
    await check()
    await p.keyboard.press('Alt+4')
    await btn('刷新磁盘信息').waitFor()
    await p.keyboard.press('Alt+0')
    await btn('更多视频工具').waitFor()
    await p.keyboard.press('Alt+9')
    await btn('视频收藏与收纳规则').waitFor()
    await click('视频收藏与收纳规则')
    await dlg.getByText(/随视频带走/).waitFor()
    await check()
    await close()
    await wait(100)
    if (process.argv.includes('--bulk')) {
      for (let i = 0; i < 122; i++) await put('Videos/长文件名验证_' + i + '.mp4', content, 11 + i)
      await p.keyboard.press('Alt+0')
      await click('扫描视频')
      await menu('全盘扫描')
      await p
        .locator('.toast')
        .filter({ hasText: /找到 132 个视频/ })
        .waitFor()
      await click('本地视频')
      await p.keyboard.press('Control+a')
      await click('批量处理')
      await menu('移入回收站')
      await dlg.getByText(/将处理 125 项/).waitFor()
      await click('下一页', dlg)
      await dlg.getByText('101 – 125 / 125').waitFor()
      await check()
      await click('取消', dlg)
      await settle()
      assert.equal((await list()).length, 132)
      assert.deepEqual(await readFile(wx), content)
    }
  },
  {
    viewport: small ? { width: 850, height: 480 } : undefined,
    nativeScrollbars: true,
    deviceScaleFactor: small ? 1.25 : 1,
    redactPaths: false,
  },
)
