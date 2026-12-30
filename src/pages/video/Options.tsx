import { useLayoutEffect, useRef, useState } from 'react'
import {
  FolderPlus,
  FolderOpen,
  Plus,
  Trash2,
  ShieldCheck,
  Download,
  FolderInput,
  FolderOutput,
  Clapperboard,
  EyeOff,
  ScanSearch,
} from 'lucide-react'
import { open } from '@tauri-apps/plugin-dialog'
import { Button, IconButton, Input, Modal, Note, Tabs, Toggle, Checkbox } from '@/components/common'
import { ask, run, safe, toast, fail, reveal } from '@/lib/state'
import { pick } from '@/lib/api'
import { sources, kinds, type Config, type Data, type Panel } from './model'

export default function Options({
  data,
  initial,
  close,
  reload,
  onDone,
}: {
  data: Data
  initial: Panel
  close: () => void
  reload: () => Promise<void>
  onDone: (res: Data, scanNow: boolean) => void
}) {
  const [tab, change] = useState(initial)
  const [draft, edit] = useState<Config>(data.config)
  const panel = useRef<HTMLDivElement>(null)
  const lastPath = useRef<HTMLDivElement>(null)
  const pathCount = draft.sources.length + draft.hidden.length
  const previousCount = useRef(pathCount)
  useLayoutEffect(() => {
    if (pathCount > previousCount.current) lastPath.current?.scrollIntoView({ block: 'nearest' })
    previousCount.current = pathCount
  }, [pathCount])
  useLayoutEffect(() => {
    const body = panel.current?.closest('.modal-body')
    if (body) body.scrollTop = 0
  }, [tab])
  const rule = draft.rules
  const rules = (v: Partial<Config['rules']>) => edit({ ...draft, rules: { ...rule, ...v } })
  const patch = (v: Partial<Config>) => edit({ ...draft, ...v })
  const add = async (where: 'source' | 'hide' | 'dest') => {
    const p = await pick('folder').catch(fail)
    if (!p) return
    if (where === 'dest') {
      patch({ destination: p })
      return
    }
    if (where === 'hide') patch({ hidden: [...new Set([...draft.hidden, p])] })
    else if (!draft.sources.some((s) => s.path === p))
      patch({ sources: [...draft.sources, { path: p, kind: 'detect', account: '' }] })
  }
  const save = async (scanNow: boolean) => {
    const scopeChanged =
      JSON.stringify(draft.sources) !== JSON.stringify(data.config.sources) ||
      JSON.stringify(draft.hidden) !== JSON.stringify(data.config.hidden) ||
      draft.destination !== data.config.destination
    if (
      data.catalog.resume &&
      (scopeChanged || scanNow) &&
      !(await ask(
        scanNow ? '重新扫描？' : '更改查找范围？',
        scanNow
          ? '新任务将替换上次的扫描进度。原视频文件不受影响。'
          : '保存后上次的扫描进度会重置。已收录的文件会保留，排除目录中的视频将从列表隐藏。',
        scanNow ? '保存并重新扫描' : '保存并重置进度',
      ))
    )
      return
    if (draft.auto) {
      if (!draft.destination || !rule.kinds.length) {
        toast('请在收纳规则中选定目标和来源', true)
        change('rules')
        return
      }
      if (
        !(await ask(
          '允许自动复制视频？',
          <>
            <p>
              轻卸运行期间，每分钟检查一次下列来源。首次扫描也会包含已有视频。仅复制连续两次检查未变、已停止写入至少
              30 秒的文件。
            </p>
            <div className="confirm-list">
              {rule.kinds.map((k) => sources[k]).join('、')}
              <br />
              {draft.destination}
            </div>
            <p>复制会占用额外空间，保留聊天原件。关闭轻卸后暂停。</p>
          </>,
          '启用自动收纳',
        ))
      )
        return
    }
    const res = await run<Data>(
      '保存视频设置',
      { op: 'videoConfig', extra: JSON.stringify(draft), flag: draft.auto },
      false,
    )
    if (res) {
      close()
      onDone(res, scanNow)
      if (!scanNow) toast(scopeChanged ? '设置已保存。请重新扫描以应用新范围。' : '设置已保存')
    }
  }
  const transfer = async (write: boolean) => {
    const path = await pick('folder').catch(fail)
    if (!path) return
    if (
      !(await ask(
        write ? '导出视频资料？' : '导入视频资料？',
        <>
          <p>
            {write
              ? '在此文件夹创建 AppZero-视频资料.json，包含内容指纹、收藏、标签和筛选规则，文件未加密。已有同名文件不会被覆盖。'
              : '读取 AppZero-视频资料.json。按内容匹配并更新当前列表中的收藏和标签，替换收纳规则，暂停自动收纳。'}
          </p>
          <div className="confirm-list">{path}</div>
        </>,
        write ? '导出' : '确认导入',
      ))
    )
      return
    const r = await run<number | string>(write ? '导出视频资料' : '按内容匹配视频', {
      op: write ? 'videoExport' : 'videoImport',
      path,
      flag: true,
    })
    if (r != null) {
      await reload()
      close()
      toast(write ? '视频资料已导出' : '已匹配 ' + r + ' 个视频，自动收纳已暂停')
    }
  }
  const tools = async (mode: string) => {
    let req = { op: 'videoTools', mode }
    if (mode === 'select') {
      const path = await open({
        title: '选择可信的 ffmpeg.exe',
        filters: [{ name: 'FFmpeg', extensions: ['exe'] }],
      }).catch(fail)
      if (!path || typeof path !== 'string') return
      const info = await run<{ pin: string; probe: string }>('核对组件文件', {
        ...req,
        mode: 'inspect',
        path,
      })
      if (
        !info ||
        !(await ask(
          '启用本地视频组件？',
          <>
            <p>启用后将运行你选择的程序，请确认来源可信。组件变化后需重新核对。</p>
            <div className="confirm-list">
              {path}
              <br />
              BLAKE3 · {info.pin}
              {info.probe && (
                <>
                  <br />
                  ffprobe.exe · {info.probe}
                </>
              )}
            </div>
          </>,
          '信任并启用',
        ))
      )
        return
      req = Object.assign(req, { mode: 'install', path, id: info.pin, extra: info.probe, flag: true })
    }
    if (mode === 'download') {
      await safe(req)
      return
    }
    if (
      mode === 'bundled' &&
      !(await ask(
        '启用随附组件？',
        '核对随附 FFmpeg 后使用它生成封面、比较画面并按需解码检查。视频保留在本机。',
        '核对并启用',
      ))
    )
      return
    const ok = await run<boolean>('更新解析组件', req, false)
    if (ok) {
      await reload()
      toast(mode === 'disconnect' ? '已断开组件，不会删除外部程序' : '已启用视频组件')
    }
  }
  const update = (i: number, p: Partial<Config['sources'][0]>) =>
    patch({ sources: draft.sources.map((s, n) => (n === i ? { ...s, ...p } : s)) })
  const titles: [Panel, string][] = [
    ['scope', '扫描范围'],
    ['rules', '收纳规则'],
    ['settings', '隐私与组件'],
    ['transfer', '备份与迁移'],
  ]
  return (
    <Modal
      wide
      className="vm-options"
      title="视频设置"
      close={close}
      footer={
        <>
          {tab === 'scope' && (
            <span className="mr-auto muted text-xs" aria-live="polite">
              {draft.sources.length
                ? `扫描后仅显示所选 ${draft.sources.length} 个目录中的视频`
                : '未添加目录，将使用智能扫描'}
            </span>
          )}
          <Button variant="outline" onClick={close}>
            取消
          </Button>
          <Button variant={tab === 'scope' ? 'outline' : 'default'} onClick={() => save(false)}>
            保存设置
          </Button>
          {tab === 'scope' && (
            <Button onClick={() => save(true)}>
              <ScanSearch />
              保存并立即扫描
            </Button>
          )}
        </>
      }
    >
      <Tabs options={titles} value={tab} change={change} />
      <div className="vm-fields" ref={panel} key={tab}>
        {tab === 'scope' && (
          <>
            <h3>自动查找的位置</h3>
            <p>
              智能扫描优先检查视频、下载、录屏、聊天和历史视频目录。增量扫描沿用上次范围，无法读取磁盘变更时自动补扫。全盘扫描检查本地固定磁盘，移动硬盘请单独添加。
            </p>
            <div className="vm-box vm-hint">
              <ShieldCheck />
              <div>
                微信与 QQ
                <small>
                  识别 WeChat Files、xwechat_files、Tencent Files
                  等目录。改过存储位置时，添加应用的接收文件夹并选定来源。一个账号对应一行。
                </small>
              </div>
            </div>
            <div className="vm-line">
              <h3>自定义目录</h3>
              <Button variant="outline" size="sm" onClick={() => add('source')}>
                <FolderPlus />
                添加目录
              </Button>
            </div>
            {draft.sources.map((s, i) => (
              <div
                className="vm-box"
                key={s.path}
                ref={i === draft.sources.length - 1 ? lastPath : undefined}
              >
                <div className="vm-line">
                  <bdi>{s.path}</bdi>
                  <IconButton
                    label="移除目录"
                    onClick={() => patch({ sources: draft.sources.filter((_, n) => n !== i) })}
                  >
                    <Trash2 />
                  </IconButton>
                </div>
                <div className="vm-line">
                  <select
                    aria-label="视频来源"
                    value={s.kind}
                    onChange={(e) => update(i, { kind: e.target.value })}
                  >
                    {Object.entries(kinds)
                      .filter(([k]) => k !== 'unknown')
                      .map(([k, v]) => (
                        <option key={k} value={k}>
                          {v}
                        </option>
                      ))}
                  </select>
                  <Input
                    maxLength={48}
                    aria-label="账号别名"
                    placeholder="账号别名（可选）"
                    value={s.account}
                    disabled={!sources[s.kind]}
                    onChange={(e) => update(i, { account: e.target.value })}
                  />
                </div>
              </div>
            ))}
            <Note>
              跳过系统目录、回收站、备份、隐藏目录、链接和云占位文件。未下载、加密或不完整的缓存可能无法收录。
            </Note>
          </>
        )}
        {tab === 'rules' && (
          <>
            <div className="vm-line">
              <h3>复制收纳到</h3>
              <Button size="sm" variant="outline" onClick={() => add('dest')}>
                <FolderOpen />
                选择收纳目录
              </Button>
            </div>
            <div className="vm-box">
              <bdi>{draft.destination || '请选一个专用文件夹，例如 F:＼视频归档'}</bdi>
              <small>按应用、账号和月份建立子目录，复制校验后保留原件。收纳目录不再扫描。</small>
            </div>
            <div className="vm-line">
              <b>自动收纳</b>
              <Toggle label="自动收纳" checked={draft.auto} change={(auto) => patch({ auto })} />
            </div>
            <p>
              仅在轻卸运行时每分钟检查，关闭后停止。首次开启也会处理符合规则的已有视频。已撤回的副本可手动再次收纳。
            </p>
            <h3>允许收纳的来源</h3>
            <div className="vm-chips">
              {Object.entries(sources).map(([k, v]) => (
                <label key={k}>
                  <Checkbox
                    checked={rule.kinds.includes(k)}
                    onCheckedChange={(c) =>
                      rules({ kinds: c ? [...rule.kinds, k] : rule.kinds.filter((n) => n !== k) })
                    }
                  />
                  {v}
                </label>
              ))}
            </div>
            <div className="vm-rule-grid">
              {(
                [
                  ['minMb', '最小 MB'],
                  ['maxMb', '最大 MB'],
                  ['minSeconds', '最短秒数'],
                  ['minHeight', '最小高度 px'],
                ] as const
              ).map(([k, title]) => (
                <label key={k}>
                  {title}
                  <Input
                    type="number"
                    min="0"
                    max="999999"
                    value={rule[k] || ''}
                    placeholder="不限"
                    onChange={(e) =>
                      rules({ [k]: Math.trunc(Math.min(999999, Math.max(0, Number(e.target.value)))) })
                    }
                  />
                </label>
              ))}
            </div>
            <Input
              aria-label="文件名包含"
              placeholder="文件名包含（可选）"
              value={rule.names}
              maxLength={200}
              onChange={(e) => rules({ names: e.target.value })}
            />
            <div className="vm-line">
              按修改月份分文件夹
              <Toggle checked={!rule.noMonth} change={(c) => rules({ noMonth: !c })} label="按月份分文件夹" />
            </div>
            <div className="vm-line">
              按来源、日期和内容指纹命名副本
              <Toggle checked={rule.rename} change={(rename) => rules({ rename })} label="智能命名" />
            </div>
          </>
        )}
        {tab === 'settings' && (
          <>
            <div className="vm-line">
              <h3>隐私模式</h3>
              <Toggle label="隐私模式" checked={draft.privacy} change={(privacy) => patch({ privacy })} />
            </div>
            <p>不生成列表封面或悬停大图。文件名及位置仍可见。下列目录不参与扫描和自动收纳。</p>
            <div className="vm-line">
              <b>隐藏目录</b>
              <Button variant="outline" size="sm" onClick={() => add('hide')}>
                <EyeOff />
                添加隐藏目录
              </Button>
            </div>
            {draft.hidden.map((path, i) => (
              <div className="vm-line" key={path} ref={i === draft.hidden.length - 1 ? lastPath : undefined}>
                <bdi>{path}</bdi>
                <IconButton
                  label="取消隐藏"
                  onClick={() => patch({ hidden: draft.hidden.filter((p) => p !== path) })}
                >
                  <Trash2 />
                </IconButton>
              </div>
            ))}
            <h3>本地解析组件</h3>
            <div className="vm-box vm-hint">
              <Clapperboard />
              <div>
                {data.encoder
                  ? 'FFmpeg 已启用' + (data.probe ? ' · FFprobe 已启用' : '')
                  : '内置封装检查和 Windows 缩略图'}
                <small>
                  {data.encoder || '可选用 FFmpeg 补充封面和完整解码检查。同目录的 ffprobe.exe 会一并核对。'}
                </small>
              </div>
            </div>
            <div className="vm-chips">
              {data.bundled && !data.encoder && (
                <Button size="sm" onClick={() => tools('bundled')}>
                  启用随附组件
                </Button>
              )}
              <Button variant="outline" size="sm" onClick={() => tools('select')}>
                <Plus />
                选择 FFmpeg
              </Button>
              <Button variant="outline" size="sm" onClick={() => tools('download')}>
                <Download />
                前往官网下载
              </Button>
              {data.encoder && (
                <Button variant="outline" size="sm" onClick={() => tools('disconnect')}>
                  停用组件
                </Button>
              )}
            </div>
            <p>程序只引用本地组件，选择新文件即可更换。停用后可自行移除组件文件。</p>
          </>
        )}
        {tab === 'transfer' && (
          <>
            <h3>随视频带走收藏和规则</h3>
            <p>
              在原电脑扫描后导出资料，将 JSON
              文件和视频分别备份。换机后先扫描视频，再导入资料。内容相同的文件可以跨盘匹配。
            </p>
            <Note>
              资料不包含视频文件、账号路径、来源目录或自动执行权限。导入后需要重新选择收纳目录并确认是否开启自动收纳。
            </Note>
            <div className="vm-line">
              <Button variant="outline" onClick={() => transfer(true)}>
                <FolderOutput />
                导出视频资料
              </Button>
              <Button onClick={() => transfer(false)}>
                <FolderInput />
                导入视频资料
              </Button>
            </div>
            {data.config.destination && (
              <Button variant="outline" onClick={() => reveal(data.config.destination)}>
                <FolderOpen />
                打开收纳目录
              </Button>
            )}
          </>
        )}
      </div>
    </Modal>
  )
}
