// Record the real front end, driven by isolated Windows fixtures. No installed app is touched.
// Absolute paths within the random fixture directory are displayed with the alias D:\演示.
// A cursor overlay makes the headless pointer and click locations visible in the recording.
import { scenario } from '../support/browser.mjs'
import { writeFile, mkdir, mkdtemp } from 'node:fs/promises'
import { resolve, join } from 'node:path'
import { execFileSync } from 'node:child_process'
import assert from 'node:assert/strict'
const executable = process.env.FFMPEG || 'ffmpeg'
execFileSync(executable, ['-version'], { windowsHide: true })
await mkdir('.checks/runs', { recursive: true })
await mkdir('out/previews', { recursive: true })
const dir = await mkdtemp(resolve('.checks/runs', 'frames-'))
await scenario(
  'preview',
  async ({ p, btn, wait, dlg, call }) => {
    const client = await p.context().newCDPSession(p)
    const frames = [],
      writes = []
    let x = 482,
      y = 395
    await p.evaluate(
      ({ x, y }) => {
        const marker = document.createElement('div')
        marker.id = 'pointerDemo'
        marker.style.cssText =
          'pointer-events:none;position:fixed;z-index:2147483646;top:0;left:0;width:1px;height:1px;transition:none;transform:translate(' +
          x +
          'px,' +
          y +
          'px)'
        marker.innerHTML =
          '<svg style="position:absolute;top:-3px;left:-3px;filter:drop-shadow(0 2px 3px #121a3955)" width="24" height="27" viewBox="0 0 24 27"><path d="M3 3Q3 2 4 2.5L20 16Q20.5 17 19.6 17L12.4 17.5 8 23.5Q7 24 6.9 23Z" stroke="#fff" stroke-width="1.6" stroke-linejoin="round" fill="#23264b"/></svg>'
        document.body.append(marker)
        addEventListener(
          'pointerdown',
          () => {
            const ring = document.createElement('div')
            ring.style.cssText =
              'position:fixed;pointer-events:none;z-index:2147483645;border-radius:50%;left:-21px;top:-21px;width:42px;height:42px;background:#6972ff35;border:2px solid #6157ff99;transform:' +
              marker.style.transform
            document.body.append(ring)
            ring.animate(
              [
                { scale: 0.2, opacity: 1 },
                { scale: 1.25, opacity: 0 },
              ],
              { duration: 415, easing: 'ease-out' },
            ).onfinish = () => ring.remove()
          },
          true,
        )
      },
      { x, y },
    )
    client.on('Page.screencastFrame', ({ data, sessionId, metadata }) => {
      const name = 'frame' + String(frames.length).padStart(5, '0') + '.jpg'
      frames.push({ time: metadata.timestamp, name })
      writes.push(writeFile(join(dir, name), Buffer.from(data, 'base64')))
      client.send('Page.screencastFrameAck', { sessionId }).catch(() => {})
    })
    await client.send('Page.startScreencast', { format: 'jpeg', quality: 94, everyNthFrame: 1 })
    const go = async (to, { click = true, after = 450, duration = 305 } = {}) => {
      const loc = typeof to === 'string' ? btn(to) : to
      await loc.waitFor()
      await loc.scrollIntoViewIfNeeded()
      const box = await loc.boundingBox()
      const endX = box.x + box.width * 0.47,
        endY = box.y + box.height * 0.5
      await p.evaluate(
        async ({ x, y, endX, endY, duration }) => {
          const marker = document.getElementById('pointerDemo')
          const at = (a, b) => 'translate(' + a + 'px,' + b + 'px)'
          const ani = marker.animate([{ transform: at(x, y) }, { transform: at(endX, endY) }], {
            duration,
            easing: 'cubic-bezier(.37,.1,.2,1)',
          })
          await ani.finished
          marker.style.transform = at(endX, endY)
        },
        { x, y, endX, endY, duration },
      )
      x = endX
      y = endY
      await p.mouse.move(x, y)
      if (click) {
        await wait(65)
        await p.mouse.down()
        await wait(58)
        await p.mouse.up()
      }
      await wait(after)
    }
    const close = () => go(btn('关闭', dlg), { duration: 238 })
    const snap = async (name) => {
      const node = p.locator('#pointerDemo')
      await node.evaluate((el) => (el.style.visibility = 'hidden'))
      await p.screenshot({ path: 'out/previews/' + name + '.png' })
      await node.evaluate((el) => (el.style.visibility = ''))
    }
    await wait(700)
    await snap('AppZero')
    await go('卸载 Maple Reader', { after: 1200 })
    await close()
    await go('批量操作', { after: 380 })
    await go(p.getByRole('checkbox', { name: '选择 Nova Audio' }), { after: 215 })
    await go(p.getByRole('checkbox', { name: '选择 Prism Studio' }), { after: 350 })
    await go('更多操作', { after: 390 })
    await go(p.getByRole('menuitem', { name: '批量强制移除' }), { after: 1350 })
    await close()
    await go('安装跟踪', { after: 800 })
    await go('手动跟踪', { after: 530 })
    await call({ op: 'labInstall' })
    await wait(1650)
    await go('结束并保存', { after: 1150 })
    await close()
    await go('游戏与 MOD', { after: 800 })
    await go('MOD 管理', { after: 520 })
    await go('扫描常用位置', { after: 810 })
    await go(btn('2 份配置共用').first(), { after: 1000 })
    await close()
    await go(p.getByRole('checkbox', { name: '在副本停用 Sky' }), { after: 500 })
    await go('空间分析', { after: 620 })
    await go('实测 Prism Studio', { after: 950 })
    if (await dlg.isVisible()) await close()
    await go('偏好设置', { after: 620 })
    await go('增大字号', { after: 255 })
    await go('自定义', { after: 690 })
    await snap('AppZero-Type')
    await go('搜索英文与数字字体', { after: 490 })
    await p.getByPlaceholder('搜索字体名称').pressSequentially('Arial', { delay: 120 })
    await wait(570)
    await snap('AppZero-FontSearch')
    await go('取消', { after: 440 })
    await go('预览字体', { after: 500 })
    await go('对比净空圆', { after: 900 })
    await close()
    await go('切换深色', { after: 550 })
    await go('软件管理', { after: 1200 })
    await snap('AppZero-Dark')
    await client.send('Page.stopScreencast')
    await Promise.all(writes)
    assert(frames.length > 100)
    const manifest = ['ffconcat version 1.0']
    frames.forEach(({ time, name }, i) => {
      manifest.push(
        "file '" + name + "'",
        'option framerate 60',
        'duration ' + Math.max(0.001, frames[i + 1] ? frames[i + 1].time - time : 1).toFixed(5),
      )
    })
    manifest.push("file '" + frames.at(-1).name + "'")
    await writeFile(join(dir, 'frames.ffconcat'), manifest.join('\n') + '\n')
    console.log(frames.length, 'frames in', Math.round(frames.at(-1).time - frames[0].time), 'seconds', dir)
  },
  { redactPaths: true },
)
execFileSync(
  executable,
  [
    '-v',
    'error',
    '-f',
    'concat',
    '-safe',
    '0',
    '-i',
    join(dir, 'frames.ffconcat'),
    '-an',
    '-vf',
    'fps=30,format=yuv420p',
    '-c:v',
    'libx264',
    '-crf',
    '16',
    '-threads',
    '4',
    '-movflags',
    '+faststart',
    '-metadata',
    'title=AppZero · 净空 | 隔离测试演示',
    '-y',
    'out/previews/AppZero-preview.mp4',
  ],
  { windowsHide: true },
)
