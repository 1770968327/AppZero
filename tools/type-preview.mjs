// Creates an entirely local interactive type specimen, with no embedded browser or network requests.
import { readFile, writeFile, mkdir } from 'node:fs/promises'
import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { existsSync } from 'node:fs'
import assert from 'node:assert/strict'
import { chromium } from 'playwright-core'
const dest = resolve('out', 'staging', 'AppZero-Round')
await mkdir(dest, { recursive: true })
await mkdir('out/previews', { recursive: true })
const data = (await readFile('src/assets/appzero.svg')).toString('base64')
const weights = [
  ['Regular', '常规', 400],
  ['Medium', '中等', 500],
  ['Bold', '粗体', 700],
]
const file = resolve(dest, '字体样张.html')
const doc = `<!doctype html>
<html lang="zh-CN">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; font-src 'self' file:; img-src data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'">
<title>净空圆 · AppZero Round</title>
<link rel="icon" href="data:image/svg+xml;base64,${data}">
<style>
${weights.map(([style, , w]) => '@font-face{font-family:Specimen;src:url("AppZeroRound-' + style + '.ttf") format("truetype");font-weight:' + w + ';font-display:swap}').join('\n')}
*{box-sizing:border-box} :root{color-scheme:light;--paper:#f8f9ff;--ink:#141d3c;--sub:#576487;--brand:#5048e5;--line:#d7dcf3;--accent:#02a395;--frost:#e9ecff;--size:38px}
:root.dark{color-scheme:dark;--paper:#111424;--ink:#f5f6ff;--sub:#b5c0e1;--brand:#aca9ff;--line:#353b52;--accent:#5de8db;--frost:#232842}
body{margin:0;background:var(--paper);color:var(--ink);font:500 16px/1.5 Specimen,"Microsoft YaHei",sans-serif;font-synthesis:none}
main{width:min(89vw,1290px);margin:auto;padding:30px 0 18px}
header,footer,.bar,.title,.options,.line,.group,.meta{display:flex;align-items:center}
header,footer,.bar{justify-content:space-between;gap:24px}
header{padding-bottom:20px;border-bottom:1px solid var(--line)}
img{width:35px;height:35px}
.title{font-size:25px;letter-spacing:-.04em;gap:11px;font-weight:700}.title small{font-size:16px;letter-spacing:.05em;font-weight:500}
.meta{gap:22px;font-size:14px;color:var(--sub)}
button,input{font:inherit;color:inherit;accent-color:var(--brand)}button{border:1px solid var(--line);border-radius:13px;background:transparent;padding:7px 16px;cursor:pointer}
button:hover,button[aria-pressed=true]{color:var(--brand);background:var(--frost);border-color:var(--brand)}
button:focus-visible,input:focus-visible{outline:3px solid var(--brand);outline-offset:4px}
.hero{position:relative;display:grid;grid-template-columns:1fr 40%;align-items:center;gap:24px;min-height:306px;padding:26px 0}
h1,h2,p{margin:0}h1{font-size:clamp(76px,8.75vw,142px);letter-spacing:-.065em;line-height:1.14;font-weight:700;margin-left:-.06em}
h2{font-size:clamp(34px,4.25vw,72px);line-height:1.3;letter-spacing:-.04em;font-weight:700;color:var(--brand)}
.demo-art{position:relative;display:flex;justify-content:center;align-items:center;gap:6px;overflow:hidden;min-height:264px;background-image:radial-gradient(var(--line) 1px,transparent 1px);background-size:16px 16px;border-radius:28px}
.demo-art span,.demo-art i{font-size:clamp(136px,15vw,233px);line-height:1;font-weight:700;position:relative;font-style:normal;letter-spacing:-.056em}
.demo-art span{color:var(--brand)}.demo-art i{color:var(--ink)}
.demo-art svg{position:absolute;right:8%;top:7%;width:12%;color:var(--accent)}
.demo-art:before,.demo-art:after{content:'';height:1px;position:absolute;right:6%;left:6%;background:var(--line)}
.demo-art:before{top:calc(50% - min(5.21vw,81px))}.demo-art:after{top:calc(50% + min(5.45vw,85px))}
.bar{padding:16px 20px;background:var(--frost);border-radius:17px}.options,.group{gap:14px}input[type=text]{background:transparent;min-width:80px;flex:1;border:0;padding:5px 0;font-size:19px}
input[type=range]{width:130px}output{min-width:43px;color:var(--brand);white-space:nowrap}
.bar button{border-color:var(--line);background-color:var(--paper);font-size:14px;white-space:nowrap}
.line{gap:28px;min-height:95px;border-bottom:1px solid var(--line);padding:15px 0}
.line small{width:125px;display:grid;grid-template-columns:42px 1fr;color:var(--sub);font-size:15px;flex-shrink:0;letter-spacing:.02em}
.line small b{color:var(--brand);font-weight:700}.line p{font-size:var(--size);line-height:1.28;overflow-wrap:anywhere;white-space:pre-wrap}
.digits{margin-left:auto;white-space:nowrap;color:var(--sub);font-size:24px}
.data .numeric{font-feature-settings:'zero' 1}
footer{padding:20px 0 4px;color:var(--sub);font-size:14px;flex-wrap:wrap}a{color:inherit;text-underline-offset:4px}
@media(max-width:980px){.digits,.meta span{display:none}.line{gap:8px}.line small{width:92px}.hero{min-height:0}.demo-art{min-height:190px}.bar{flex-wrap:wrap;gap:8px}.bar input[type=text]{flex-basis:100%}}
@media(max-width:650px){main{padding-top:16px}.hero{grid-template-columns:1fr}.demo-art{display:none}.title{font-size:22px}button{padding:7px 11px}.options{flex-wrap:wrap;gap:10px}.line{display:block}.line p{margin-top:8px}.group{gap:8px}input[type=range]{width:100px}footer{gap:10px}h1{font-size:70px}}
</style>
<body>
<main>
 <header>
 <div class="title"><img src="data:image/svg+xml;base64,${data}" alt="">AppZero <small>净空</small></div>
 <div class="meta"><span>简体中文　/　Latin　　3 款字重　·　v1.000</span><button id="theme" aria-pressed="false">深色背景</button></div>
 </header>
 <section class="hero">
  <div><h1>净空圆</h1><h2>AppZero Round</h2></div>
  <div class="demo-art" aria-label="大小写和数字示例"><i>Aa</i><span class="numeric">0</span><svg viewBox="0 0 64 64" aria-hidden="true"><path fill="currentColor" d="M29 5Q32-3 35 5C40 21 43 24 59 29Q67 32 59 35C43 40 40 43 35 59Q32 67 29 59C24 43 21 40 5 35Q-3 32 5 29C21 24 24 21 29 5Z"/></svg></div>
 </section>
 <section class="bar" aria-label="试字">
 <input type="text" id="copy" maxlength="100" autocomplete="off" spellcheck="false" placeholder="输入你想预览的文字" aria-label="试写内容">
 <div class="options"><div class="group"><input type="range" id="size" aria-label="预览字号" min="12" max="72" value="38"><output for="size">38 px</output></div>
 <button id="zero" aria-pressed="true">带点的 0</button><button id="reset">恢复默认</button></div>
 </section>
 <div id="weights">
 ${weights.map(([, zh, w]) => '<div class="line"><small><b>' + w + '</b>' + zh + '</small><p class="numeric" style="font-weight:' + w + '"></p><span class="digits numeric" style="font-weight:' + w + '">0123456789</span></div>').join('\n')}
 </div>
 <footer><span>基于霞鹜 975 圆体与 Nunito 改制　·　SIL Open Font License 1.1</span>
 <div class="group"><a href="./OFL-975Yuan.txt">中文授权</a><a href="./OFL-Nunito.txt">西文授权</a></div></footer>
</main>
<script>
const by=id=>document.getElementById(id), copy=by('copy'), size=by('size'), root=document.documentElement
const lines=['软件清单　File Explorer','保护存档　Profile O1 · 01','净空一下　AppZero']
function draw(){
 document.querySelectorAll('.line p').forEach((n,i)=>n.textContent=copy.value||lines[i])
 root.style.setProperty('--size',size.value+'px')
 document.querySelector('output').textContent=size.value+' px'
}
function set(name,cls,on){root.classList.toggle(cls,on);by(name).setAttribute('aria-pressed',String(on))}
copy.addEventListener('input',draw);size.addEventListener('input',draw)
by('theme').onclick=()=>set('theme','dark',!root.classList.contains('dark'))
by('zero').onclick=()=>set('zero','data',!root.classList.contains('data'))
by('reset').onclick=()=>{size.value='38';copy.value='';set('zero','data',true);draw()}
by('reset').click()
</script></body></html>`
await writeFile(file, doc)
await writeFile(
  resolve(dest, '字体说明.txt'),
  `净空圆 · AppZero Round　1.000

解压整个目录，打开「字体样张.html」即可试写，支持调整字号、切换深浅背景和带点的 0。
AppZero 内已嵌入常用字符，无需安装字体。需要在其他软件里使用时，可在 Windows 字体预览中自行安装所需 TTF 文件。

三档字重分别为 Regular 常规 400、Medium 中等 500、Bold 粗体 700。三份完整字体各覆盖 31,108 个 Unicode 码位。
中文源自霞鹜 975 圆体简体版，西文取自 Nunito。为净空调整了基线、数字宽度和字重配对，重绘了大写 I 和数字 0。启用 OpenType 特性 zero 后，0 内显示一个圆点，用来识别文件名、版本和路径。不同应用对 OpenType 特性的支持程度可能不同。

本字体是开源字体改作，遵循 SIL Open Font License 1.1。再分发请附上两份授权与版权说明。
中文源字体 https://github.com/lxgw/975Yuan
拉丁源字体 https://github.com/google/fonts/tree/main/ofl/nunito
随附 OFL-975Yuan.txt 和 OFL-Nunito.txt
`,
)
const exe = [
  process.env.BROWSER_PATH,
  'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe',
  'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe',
].find((f) => f && existsSync(f))
const browser = await chromium.launch({
  headless: true,
  executablePath: exe,
  chromiumSandbox: true,
  args: ['--disable-background-networking'],
})
try {
  const p = await browser.newPage({ viewport: { width: 1310, height: 855 }, deviceScaleFactor: 1.25 })
  const errors = []
  p.on('console', (m) => {
    if (['error', 'warning'].includes(m.type())) errors.push(m.text())
  })
  p.on('pageerror', (e) => errors.push(e.message))
  await p.goto(pathToFileURL(file).href)
  const loaded = await p.evaluate(async () => {
    await document.fonts.ready
    return [...document.fonts].filter((f) => f.status === 'loaded').length
  })
  assert.equal(loaded, 3)
  assert.deepEqual(errors, [])
  const img = await p.locator('.demo-art').screenshot()
  await p.screenshot({ path: 'out/previews/AppZero-Round.png', fullPage: true })
  await p.locator('#zero').click()
  assert(!img.equals(await p.locator('.demo-art').screenshot()), 'zero alternate not displayed')
  await p.locator('#copy').fill('试写 QIO10')
  assert.deepEqual(await p.locator('.line p').allTextContents(), Array(3).fill('试写 QIO10'))
  await p.locator('#theme').click()
  await p.locator('#size').focus()
  await p.keyboard.press('End')
  assert.equal(await p.locator('output').innerText(), '72 px')
  await p.setViewportSize({ width: 374, height: 682 })
  assert(await p.evaluate(() => document.documentElement.scrollWidth === window.innerWidth))
  await p.locator('#reset').click()
  assert.equal(await p.locator('#copy').inputValue(), '')
  assert.deepEqual(errors, [])
  console.log('PASS offline specimen · TTFs, zero, dark, text, 72px, mobile, reset')
} finally {
  await browser.close()
}
