import { scenario } from '../support/browser.mjs'
import assert from 'node:assert/strict'
const short = process.argv.includes('--short')
const small = short || process.argv.includes('--small'),
  prefix = (process.argv.includes('--large') ? 'xl-' : '') + (short ? 'short-' : small ? 's-' : '')
await scenario(
  'visual',
  async ({ p, call, click, wait, shot, navigate, close, menu, settle, dlg }) => {
    const take = async (name) => {
      if (process.argv.includes('--large')) {
        await wait(360)
        const drift = await p.evaluate(() => {
          const sel = [
            '.page',
            '.page-heading',
            '.section-strip',
            '.section-tabs',
            '.library-grid',
            '.list-header',
            '.bar',
            '.modal',
            '.modal-foot',
            '.modal-body',
            '.setting-row',
            '.batch-bar',
            // The orbit art is intentionally clipped at the panel edge. Measure the text and controls.
            '.tool-banner > .grow',
            '.nav-btn',
            '.tool-row',
            '.table-foot',
            '.app-row',
            '.nav-btn > span',
            '.tabs',
            '.type-example',
            '.local-type',
            '.type-select',
            '.font-filter',
            '.plan-item',
            '.plan-intro',
            '.footline',
            '.modal-head',
            '.row-primary',
            '.sidebar',
            '.sidebar nav',
          ]
          const result = Array.from(document.querySelectorAll(sel.join(',')))
            .filter(
              (el) =>
                el.clientWidth > 0 &&
                (el.scrollWidth > el.clientWidth + 2 ||
                  (el.scrollHeight > el.clientHeight + 3 &&
                    !['scroll', 'auto'].includes(getComputedStyle(el).overflowY))),
            )
            .map((el) =>
              [el.classList[0], el.scrollWidth - el.clientWidth, el.scrollHeight - el.clientHeight].join(' '),
            )
          return [...new Set(result)]
        })
        assert.deepEqual(drift, [], name + ' overflow: ' + drift.join(', '))
      }
      await shot(prefix + name)
    }
    await take('home')
    await click('查看 Prism Studio')
    await take('detail')
    await click('预演与占用')
    await settle()
    await take('analyse')
    await close()
    await click('卸载 Nova Audio')
    await settle()
    await take('normal')
    await click('开始卸载')
    await take('confirm')
    await click('取消', p.getByRole('alertdialog'))
    await settle()
    await close()
    await click('批量操作')
    await p.getByRole('checkbox', { name: '选择 Prism Studio' }).click()
    await p.getByRole('checkbox', { name: '选择 Nova Audio' }).click()
    await take('multi')
    await click('更多操作')
    await menu('批量强制移除')
    await take('force')
    await close()
    for (const [name, id] of [
      ['残留扫描', 'scan'],
      ['游戏与 MOD', 'mods'],
      ['空间分析', 'space'],
      ['安装跟踪', 'track'],
      ['启动与后台', 'startup'],
      ['恢复中心', 'vault'],
      ['操作时间线', 'history'],
      ['搬家与备份', 'migration'],
      ['偏好设置', 'settings'],
    ]) {
      await navigate(name)
      await take(id)
      if (id === 'mods') {
        await click('MOD 管理')
        await click('扫描常用位置')
        await settle()
        await take('profile')
      }
      if (id === 'space') {
        await click('实测 Prism Studio')
        await settle()
        await take('measured')
      }
      if (id === 'track') {
        await click('手动跟踪')
        await settle()
        await call({ op: 'labInstall' })
        await wait(980)
        await take('live')
        await click('结束并保存')
        await settle()
        await take('trace')
        await close()
      }
    }
    await click('自定义')
    await take('custom')
    await click('搜索中文字体')
    await p.getByPlaceholder('输入试写文字').fill('净空 · 春风拂过山野')
    await take('font-cn')
    await close()
    await click('深色')
    await take('dark-settings')
    await click('搜索英文与数字字体')
    await take('font-en')
    await close()
    await navigate('软件管理')
    await take('dark')
  },
  small ? { viewport: { width: 850, height: short ? 480 : 555 } } : {},
)
