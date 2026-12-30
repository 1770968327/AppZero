import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import {
  ArrowLeft,
  ChevronRight,
  Copy,
  Ellipsis,
  FileClock,
  History,
  Pencil,
  Plus,
  RotateCcw,
  ScanSearch,
  ShieldCheck,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  IconButton,
  Input,
  Loading,
  Menu,
  Modal,
  Note,
  Pill,
  SearchField,
  Toggle,
  VirtualList,
  easing,
} from './common'
import { ask, bump, run, safe, set, showOutcome, toast, useAZ } from '@/lib/state'
import { useMotionEnabled } from '@/lib/appearance'
import { bytes, dateTime, locked, matches, sum } from '@/lib/utils'
import type { Item, Outcome } from '@/lib/types'
import { toggleSet } from '@/lib/transfer'
import './Rules.css'
type Spec = {
  name: string
  folder: string
  extensions: string[]
  days: number
  minKb: number
  exclude: string[]
}
type Folder = { id: string; path: string; label: string }
type Revision = { spec: Spec; appId: string; appName: string; version: string; root: Folder; time: number }
type Rule = { id: string; enabled: boolean; revisions: Revision[] }
type Preview = {
  id: string
  draft: boolean
  items: Item[]
  ignored: string[]
  skipped: number
  checked: number
}
const defaults: Spec = {
  name: '旧日志',
  folder: '',
  extensions: ['log'],
  days: 30,
  minKb: 0,
  exclude: ['important', 'crash', '重要'],
}
const latest = (r: Rule) => r.revisions[r.revisions.length - 1]
const summary = (s: Spec) =>
  s.extensions.map((e) => '.' + e).join(' / ') +
  ' · ' +
  (s.days ? '至少 ' + s.days + ' 天前' : '不限日期') +
  (s.minKb ? ' · ≥ ' + s.minKb + ' KB' : '')
const split = (s: string) =>
  s
    .split(/[,，、\n]/)
    .map((v) => v.trim())
    .filter(Boolean)
const maxKb = 64 * 1024 * 1024
const validNumber = (n: number, limit: number) => Number.isInteger(n) && n >= 0 && n <= limit

export function Rules({ seed }: { seed: string }) {
  const animate = useMotionEnabled()
  const apps = useAZ((s) => s.apps).filter((a) => !locked(a))
  const [rows, load] = useState<Rule[]>(),
    [appId, choose] = useState(seed),
    [q, search] = useState('')
  const [folders, locations] = useState<Folder[]>(),
    [spec, change] = useState<Spec>(),
    [exclude, words] = useState(''),
    [editing, edit] = useState(''),
    [log, history] = useState<Rule>()
  const [rules, tick] = useState(new Set<string>()),
    [preview, show] = useState<Preview>(),
    [files, select] = useState(new Set<string>()),
    [ignored, notes] = useState(false)
  const app = apps.find((a) => a.id === appId)
  const stage = preview ? 'preview' : log ? 'history' : spec ? 'editor' : 'list'
  const panel = useRef<HTMLDivElement>(null)
  const previous = useRef(stage)
  useLayoutEffect(() => {
    if (previous.current === stage) return
    previous.current = stage
    panel.current?.focus({ preventScroll: true })
  }, [stage])
  const title = preview
    ? preview.draft
      ? '试算结果'
      : '规则清理预演'
    : log
      ? '版本记录'
      : spec
        ? editing
          ? '编辑规则'
          : '新建规则'
        : '清理规则'
  const terms = split(exclude)
  const badTerm = terms.length > 50 || terms.some((w) => [...w].length > 80 || /[\p{Cc}:*?|<>]|\.\./u.test(w))
  const badDays = !!spec && !validNumber(spec.days, 36500)
  const badSize = !!spec && !validNumber(spec.minKb, maxKb)
  const folder = folders?.find((f) => f.id === spec?.folder)
  const filtered =
    rows?.filter((r) => matches(q, latest(r).spec.name, latest(r).appName, latest(r).root.path)) || []
  const close = () => set({ ruleSeed: undefined })
  const back = () => {
    if (preview) show(undefined)
    else if (log) history(undefined)
    else if (spec) change(undefined)
    else close()
  }
  useEffect(() => {
    void safe<Rule[]>({ op: 'ruleList' }).then((data) => load(data || []))
  }, [])
  const writing = !!spec
  useEffect(() => {
    let mounted = true
    if (!writing || !appId) {
      locations([])
      return
    }
    locations(undefined)
    void safe<Folder[]>({ op: 'ruleFolders', id: appId }).then((data) => {
      if (!mounted) return
      locations(data || [])
      change(
        (prev) =>
          prev && {
            ...prev,
            folder:
              (
                data?.find((d) => d.id === prev.folder) ??
                (!prev.folder && data?.length === 1 ? data[0] : undefined)
              )?.id || '',
          },
      )
    })
    return () => {
      mounted = false
    }
  }, [appId, writing])
  function editor(row?: Rule, copy = false) {
    const rev = row && latest(row)
    choose(rev?.appId || seed)
    const source = rev?.spec || defaults
    edit((!copy && row?.id) || '')
    change({ ...source, name: source.name + (copy ? ' 副本' : '') })
    words(source.exclude.join('，'))
  }
  async function save(op: string, id: string, extra?: string, flag?: boolean) {
    const result = await run<Rule[]>('保存规则版本', { op, id, extra, flag }, false)
    if (result) {
      load(result)
      history(undefined)
      show(undefined)
      change(undefined)
      tick(new Set())
      toast(op === 'ruleToggle' ? (flag ? '规则已启用' : '规则已停用') : '已保存版本，未改动任何文件')
    }
  }
  async function test() {
    const data = await run<Preview>(
      spec ? '试算编辑中的规则' : '核对版本和受保护内容',
      spec
        ? { op: 'ruleTest', id: appId, query: JSON.stringify({ ...spec, exclude: terms }) }
        : { op: 'rulePreview', ids: [...rules] },
    )
    if (data) {
      show(data)
      select(new Set())
      notes(false)
    }
  }
  async function apply() {
    if (!preview || !files.size || preview.draft) return
    if (
      !(await ask(
        '隔离已选规则命中项？',
        '将再次核对文件、版本和其他引用。通过后仅把已勾选的 ' + files.size + ' 个文件移入恢复中心。',
        '确认隔离',
        true,
      ))
    )
      return
    const data = await run<Outcome[]>('重新核对并隔离所选', {
      op: 'ruleApply',
      id: preview.id,
      ids: [...files],
    })
    if (data) {
      bump()
      close()
      showOutcome(
        '规则清理结果',
        data,
        '已检查 ' + data.length + ' / ' + files.size + ' 项。可在恢复中心还原。',
        'vault',
      )
    }
  }
  function patch(v: Partial<Spec>) {
    if (spec) change({ ...spec, ...v })
  }
  return (
    <Modal
      wide
      className="az-rules"
      title={
        <>
          <span aria-live="polite">{title}</span>
          {!log && (
            <span className="az-rule-steps">
              <span aria-current={!preview ? 'step' : undefined}>{spec ? '设置条件' : '选择规则'}</span>
              <ChevronRight size={14} />
              <span aria-current={preview ? 'step' : undefined}>{spec ? '试算并保存' : '核对文件'}</span>
            </span>
          )}
        </>
      }
      subtitle={
        preview ? (
          '共检查 ' +
          preview.checked +
          ' 个位置 · 命中 ' +
          preview.items.length +
          ' 项 · 保护或排除 ' +
          preview.skipped +
          ' 项'
        ) : spec ? (
          '仅检查所选软件的已核实缓存和日志目录'
        ) : log ? (
          <span className="block ellipsis" title={latest(log).spec.name}>
            {latest(log).spec.name}
          </span>
        ) : (
          '为软件、游戏和工具设置可重复使用的筛选条件'
        )
      }
      close={close}
      footer={
        <>
          {preview || spec || log ? (
            <Button variant="ghost" onClick={back}>
              <ArrowLeft />
              返回
            </Button>
          ) : (
            <Button variant="outline" onClick={() => editor()}>
              <Plus />
              新建规则
            </Button>
          )}
          <div className="spacer" />
          {preview ? (
            preview.draft ? (
              <Button onClick={() => save('ruleSave', preview.id, editing)}>
                <ShieldCheck />
                保存规则
              </Button>
            ) : (
              <>
                <span className="muted text-xs">
                  {bytes(
                    sum(
                      preview.items.filter((i) => files.has(i.id)),
                      (i) => i.bytes,
                    ),
                  )}
                </span>
                <Button variant="destructive" disabled={!files.size} onClick={apply}>
                  隔离所选 · {files.size}
                </Button>
              </>
            )
          ) : log ? (
            <Button onClick={back}>完成</Button>
          ) : spec ? (
            <Button
              disabled={
                !app ||
                !folder ||
                !spec.name.trim() ||
                !spec.extensions.length ||
                badDays ||
                badSize ||
                badTerm
              }
              onClick={test}
            >
              <ScanSearch />
              试算
            </Button>
          ) : (
            <Button disabled={!rules.size} onClick={test}>
              <ScanSearch />
              预演所选 · {rules.size}
            </Button>
          )}
        </>
      }
    >
      <motion.div
        key={stage}
        ref={panel}
        className="az-rule-stage"
        tabIndex={-1}
        role="group"
        aria-label={title}
        initial={animate ? { opacity: 0.55, y: 5, rotateX: -2.5, transformPerspective: 950 } : false}
        animate={{ opacity: 1, y: 0, rotateX: 0 }}
        transition={{ duration: animate ? 0.19 : 0, ease: easing }}
      >
        {preview ? (
          <>
            <Note>
              {preview.draft
                ? '当前为试算，保存规则不会执行清理。'
                : '只隔离本次勾选的文件。执行前将重新核对引用和版本。'}
              多个规则命中同一文件只计一次，排除条件优先。
            </Note>
            {preview.draft && spec && (
              <div className="az-rule-summary">
                <strong className="break">{spec.name}</strong>
                <span className="break">{summary(spec)}</span>
              </div>
            )}
            <div className="az-rule-bar">
              {!preview.draft && (
                <Checkbox
                  aria-label="选择全部命中文件"
                  checked={
                    files.size ? (files.size === preview.items.length ? true : 'indeterminate') : false
                  }
                  disabled={!preview.items.length}
                  onCheckedChange={() =>
                    select(
                      toggleSet(
                        files,
                        preview.items.map((i) => i.id),
                      ),
                    )
                  }
                />
              )}
              <span>
                匹配 {preview.items.length} 项 · {bytes(sum(preview.items, (i) => i.bytes))}
              </span>
              <div className="spacer" />
              {!!preview.skipped && (
                <button className="inline-link" aria-haspopup="dialog" onClick={() => notes(true)}>
                  查看排除 · {preview.skipped}
                </button>
              )}
            </div>
            {preview.items.length ? (
              <VirtualList
                items={preview.items}
                height={68}
                itemKey={(i) => i.id}
                render={(i) => (
                  <div className={files.has(i.id) ? 'tool-row is-picked' : 'tool-row'}>
                    {!preview.draft && (
                      <Checkbox
                        aria-label={'选择 ' + i.path}
                        checked={files.has(i.id)}
                        onCheckedChange={() => select(toggleSet(files, [i.id]))}
                      />
                    )}
                    <div className="grow min-w-0">
                      <strong className="ellipsis block" title={i.path}>
                        {i.path}
                      </strong>
                      <p title={i.appName + ' · ' + i.reason}>
                        {i.appName} · {i.reason}
                      </p>
                    </div>
                    <small>{bytes(i.bytes)}</small>
                  </div>
                )}
              />
            ) : (
              <Empty title="没有可处理的文件" hint="没有匹配，或内容已受保护。可返回调整条件。" />
            )}
          </>
        ) : log ? (
          <div className="az-rule-body">
            {[...log.revisions.entries()].reverse().map(([n, v]) => (
              <div className="az-rule-rev" key={n}>
                <div className="grow min-w-0">
                  <strong className="break">
                    第 {n + 1} 版 · {v.spec.name}
                  </strong>
                  <p>
                    {v.appName} {v.version} · {dateTime(v.time, true)}
                  </p>
                  <p>
                    {summary(v.spec)} · 排除 {v.spec.exclude.join('、') || '无'}
                  </p>
                  <p>{v.root.path}</p>
                </div>
                {n + 1 === log.revisions.length ? (
                  <Pill tone="brand">当前</Pill>
                ) : (
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={async () => {
                      if (
                        await ask(
                          '回到第 ' + (n + 1) + ' 版？',
                          '旧条件会作为新版本保存，现有版本可回看。不会自动清理文件。',
                          '确认回退',
                        )
                      )
                        await save('ruleRollback', log.id, String(n))
                    }}
                  >
                    <RotateCcw />
                    回到此版
                  </Button>
                )}
              </div>
            ))}
          </div>
        ) : spec ? (
          <div className="az-rule-body">
            <Note>
              以当前版本和专属目录为准。升级、目录变更后请重新编辑。存档、个人文件、占用项和共享内容保持原样。
            </Note>
            <div className="az-rule-grid">
              <label>
                适用软件
                <select
                  aria-label="适用软件"
                  disabled={!!editing}
                  title={app?.name}
                  value={appId}
                  onChange={(e) => {
                    choose(e.target.value)
                    patch({ folder: '' })
                  }}
                >
                  <option value="">选择游戏、工具或软件</option>
                  {apps.map((a) => (
                    <option value={a.id} key={a.id}>
                      {a.name} · {a.version || a.location || '版本未知'}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                规则名称
                <Input
                  aria-label="规则名称"
                  aria-invalid={!spec.name.trim()}
                  value={spec.name}
                  maxLength={60}
                  onChange={(e) => patch({ name: e.target.value })}
                />
                {!spec.name.trim() && <small className="warn-text">请输入规则名称。</small>}
              </label>
              <label className="across">
                专属目录
                <select
                  aria-label="专属目录"
                  title={folder?.path}
                  disabled={!app || !folders?.length}
                  value={spec.folder}
                  onChange={(e) => patch({ folder: e.target.value })}
                >
                  <option value="">
                    {!app
                      ? '请先选择软件'
                      : !folders
                        ? '检查目录中…'
                        : folders.length
                          ? '选择一个已核对的目录'
                          : '没有可用目录，或已被其他软件使用'}
                  </option>
                  {folders?.map((f) => (
                    <option value={f.id} key={f.id}>
                      {f.label} · {f.path}
                    </option>
                  ))}
                </select>
              </label>
              <div className="across" role="group" aria-label="允许匹配的扩展名">
                <p>
                  允许匹配的扩展名
                  {!spec.extensions.length && <small className="warn-text ml-2">至少选择一项。</small>}
                </p>
                <div className="az-rule-ext">
                  {['log', 'tmp', 'cache', 'temp', 'etl', 'trace'].map((ext) => (
                    <label key={ext}>
                      <Checkbox
                        aria-label={'.' + ext}
                        checked={spec.extensions.includes(ext)}
                        onCheckedChange={() =>
                          patch({ extensions: [...toggleSet(new Set(spec.extensions), [ext])] })
                        }
                      />
                      .{ext}
                    </label>
                  ))}
                </div>
              </div>
              <label>
                至少多少天前修改
                <Input
                  type="number"
                  min={0}
                  max={36500}
                  aria-label="文件天数"
                  aria-invalid={badDays}
                  value={Number.isFinite(spec.days) ? spec.days : ''}
                  onChange={(e) => patch({ days: e.target.valueAsNumber })}
                />
                {badDays && <small className="warn-text">请输入 0 到 36500 之间的整数。</small>}
              </label>
              <label>
                最小大小（KB）
                <Input
                  type="number"
                  min={0}
                  max={maxKb}
                  aria-label="最小大小"
                  aria-invalid={badSize}
                  value={Number.isFinite(spec.minKb) ? spec.minKb : ''}
                  onChange={(e) => patch({ minKb: e.target.valueAsNumber })}
                />
                {badSize && <small className="warn-text">请输入 0 到 {maxKb} 之间的整数。</small>}
              </label>
              <label className="across">
                排除路径或文件名中含有的词
                <Input
                  aria-label="排除词"
                  aria-invalid={badTerm}
                  value={exclude}
                  onChange={(e) => words(e.target.value)}
                  placeholder="用逗号分隔，不使用通配符或脚本"
                />
                {badTerm && (
                  <small className="warn-text">
                    最多 50 个词，每个不超过 80 字。请用普通名称或相对目录，不含通配符或上级目录。
                  </small>
                )}
              </label>
            </div>
          </div>
        ) : !rows ? (
          <Loading />
        ) : (
          <>
            <Note>
              保存或启用规则不会立即运行。每次执行都要重新预演、勾选并确认。隔离文件可从恢复中心还原。
            </Note>
            {!!rows.length && (
              <div className="az-rule-bar">
                <span role="status">
                  {q ? '匹配 ' + filtered.length + ' / ' : '共 '}
                  {rows.length} 条
                </span>
                <div className="spacer" />
                <SearchField value={q} onChange={search} placeholder="搜索规则、软件或位置" />
              </div>
            )}
            {filtered.length ? (
              <VirtualList
                items={filtered}
                itemKey={(r) => r.id}
                reset={q}
                height={79}
                render={(r) => {
                  const v = latest(r)
                  const app = apps.find((a) => a.id === v.appId)
                  return (
                    <div className={rules.has(r.id) ? 'tool-row is-picked' : 'tool-row'}>
                      <Checkbox
                        aria-label={'选择 ' + v.spec.name}
                        disabled={!r.enabled || !app || v.version !== app.version}
                        checked={rules.has(r.id)}
                        onCheckedChange={() => tick(toggleSet(rules, [r.id]))}
                      />
                      <button
                        className="grow text-left min-w-0"
                        title={'编辑 ' + v.spec.name}
                        onClick={() => editor(r)}
                      >
                        <span className="row gap-2">
                          <strong className="ellipsis">{v.spec.name}</strong>
                          <Pill>第 {r.revisions.length} 版</Pill>
                          {(!app || v.version !== app.version) && <Pill tone="warn">需重新核对</Pill>}
                        </span>
                        <p className="ellipsis">
                          {v.appName} {v.version} · {summary(v.spec)}
                        </p>
                        <p className="ellipsis" title={v.root.path}>
                          {v.root.path}
                        </p>
                      </button>
                      <Toggle
                        checked={r.enabled}
                        label={'启用 ' + v.spec.name}
                        change={(value) => save('ruleToggle', r.id, '', value)}
                      />
                      <Menu
                        items={[
                          { label: '编辑规则', icon: Pencil, run: () => editor(r) },
                          { label: '复制为新规则', icon: Copy, run: () => editor(r, true) },
                          { label: '版本记录', icon: History, run: () => history(r) },
                        ]}
                      >
                        <IconButton label={'更多规则操作 ' + v.spec.name}>
                          <Ellipsis size={16} />
                        </IconButton>
                      </Menu>
                    </div>
                  )
                }}
              />
            ) : (
              <Empty
                icon={FileClock}
                title={q ? '没有匹配的规则' : '还没有清理规则'}
                hint={q ? '试试软件名、规则名称或目录中的关键词。' : '可以从一条超过 30 天的日志规则开始。'}
              >
                {q ? (
                  <Button variant="outline" onClick={() => search('')}>
                    清除筛选
                  </Button>
                ) : (
                  <Button variant="ghost" onClick={() => editor()}>
                    创建第一条规则
                    <ChevronRight />
                  </Button>
                )}
              </Empty>
            )}
          </>
        )}
      </motion.div>
      <AnimatePresence>
        {ignored && preview && (
          <Modal
            key="exclusions"
            title="受保护和排除的内容"
            subtitle="最多展示前 200 项"
            close={() => notes(false)}
          >
            <div className="path-list">
              {preview.ignored.map((s, i) => (
                <p key={i} className="break">
                  {s}
                </p>
              ))}
            </div>
          </Modal>
        )}
      </AnimatePresence>
    </Modal>
  )
}
