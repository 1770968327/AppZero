import { useMemo, useState, useDeferredValue, type ReactNode } from 'react'
import {
  ListChecks,
  Copy,
  FolderOpen,
  RotateCcw,
  ChevronRight,
  Filter,
  SearchX,
  FileStack,
  Files,
  Info,
} from 'lucide-react'
import {
  Button,
  Checkbox,
  Empty,
  IconButton,
  Modal,
  Note,
  Pill,
  SearchField,
  VirtualList,
  Menu,
} from './common'
import { copyText } from '@/lib/state'
import { bytes, dateTime, cn } from '@/lib/utils'
import {
  baseName,
  toggleSet,
  states,
  canWrite,
  listText,
  type Bundle,
  type Review,
  type DataRow,
  type Conflict,
  type Destination,
} from '@/lib/transfer'

export function NoteLines({ notes }: { notes: string[] }) {
  const [query, search] = useState(''),
    [page, turn] = useState(0)
  const q = query.trim().toLowerCase()
  const rows = useMemo(() => (q ? notes.filter((s) => s.toLowerCase().includes(q)) : notes), [notes, q])
  const pages = Math.max(1, Math.ceil(rows.length / 40))
  const current = Math.min(page, pages - 1)
  return (
    <>
      {notes.length > 8 && (
        <div className="azt-bulk">
          <SearchField
            placeholder="搜索文件名、路径或原因"
            value={query}
            onChange={(v) => {
              search(v)
              turn(0)
            }}
          />
          <span>{rows.length} 条</span>
          {pages > 1 && (
            <>
              <Button variant="outline" size="sm" disabled={!current} onClick={() => turn(current - 1)}>
                上一页
              </Button>
              <span>
                {current + 1} / {pages}
              </span>
              <Button
                variant="outline"
                size="sm"
                disabled={current >= pages - 1}
                onClick={() => turn(current + 1)}
              >
                下一页
              </Button>
            </>
          )}
        </div>
      )}
      <ol key={current} className="azt-notes" start={current * 40 + 1}>
        {rows.slice(current * 40, current * 40 + 40).map((line, i) => (
          <li key={i}>{line}</li>
        ))}
      </ol>
      {q && !rows.length && (
        <p role="status" className="azt-no-notes">
          没有符合条件的说明
        </p>
      )}
    </>
  )
}
export function FileNotes({ skipped, notes }: { skipped: number; notes: string[] }) {
  const [open, show] = useState(false)
  if (!skipped) return null
  return (
    <>
      <button className="azt-omitted" aria-haspopup="dialog" onClick={() => show(true)}>
        <Info size={15} />
        已跳过 {skipped}
      </button>
      {open && (
        <Modal
          title="未纳入备份"
          subtitle={'共 ' + skipped + ' 项，显示前 ' + notes.length + ' 条说明'}
          close={() => show(false)}
          footer={<Button onClick={() => show(false)}>知道了</Button>}
        >
          <Note tone="warn">
            请核对缺失的资料。涉及密码、激活信息、缓存或不受支持的内容会被排除。遇到文件占用，请退出软件后重新检查。
          </Note>
          <NoteLines notes={notes} />
        </Modal>
      )}
    </>
  )
}

export function DataBrowser({
  pack,
  selected,
  select,
  policy = 'keep',
  changePolicy,
  review,
  remap,
  footer,
  openList = false,
}: {
  pack: Bundle
  selected: Set<string>
  select: (v: Set<string>) => void
  policy?: Conflict
  changePolicy?: (v: Conflict) => void
  review?: Review
  remap?: (name: string, path?: string) => void
  footer: ReactNode
  openList?: boolean
}) {
  const trial = !!review?.maps.trial
  const [scope, setScope] = useState(''),
    [kind, setKind] = useState(''),
    [query, setQuery] = useState(''),
    [state, setState] = useState(''),
    [showApps, list] = useState(openList),
    [term, find] = useState(''),
    [detail, show] = useState<DataRow>()
  const q = useDeferredValue(query.trim().toLowerCase())
  const index = useMemo(() => {
    const apps = new Map(pack.apps.map((a) => [a.id, a]))
    const targets = new Map(review?.targets.map((t) => [t.id, t]))
    const matches = new Map(review?.matches.map((m) => [m.owner, m]))
    const counts = new Map<string, number>(),
      kinds = new Map<string, number>(),
      stats = new Map<string, number>()
    for (const f of pack.files) {
      counts.set(f.owner, (counts.get(f.owner) || 0) + 1)
      kinds.set(f.kind, (kinds.get(f.kind) || 0) + 1)
      const s = targets.get(f.id)?.state
      if (s) stats.set(s, (stats.get(s) || 0) + 1)
    }
    return { apps, targets, matches, counts, kinds, stats }
  }, [pack, review])
  const { apps, targets, matches, counts, kinds, stats } = index
  const summary = useMemo(() => {
    const omitted = pack.apps.reduce((sum, a) => sum + (a.omitted ?? 0), 0)
    const failures = pack.apps.flatMap((a) => (a.failures || []).map((reason) => '未备份 · ' + reason))
    const notes = failures.length
      ? [...failures, ...pack.notes.filter((line) => !line.startsWith('未备份 · '))]
      : pack.notes
    const extra =
      (omitted ? ' · 未选 ' + omitted + ' 项' : '') +
      (failures.length ? ' · 未备份 ' + failures.length + ' 项' : '')
    return { extra, notes }
  }, [pack])
  const usedBy = useMemo(() => {
    const owners = new Map<string, Set<string>>()
    for (const ref of pack.bindings) {
      for (const id of ref.members) {
        const set = owners.get(id) ?? new Set<string>()
        set.add(ref.profile)
        owners.set(id, set)
      }
    }
    return owners
  }, [pack])
  const filtered = useMemo(
    () =>
      pack.files.filter((f) => {
        const t = targets.get(f.id)
        return (
          (!kind || kind === f.kind) &&
          (!scope || scope === f.owner) &&
          (!state ||
            (state === 'picked'
              ? selected.has(f.id)
              : state === 'caution'
                ? !!f.caution
                : state === t?.state)) &&
          (!q ||
            [apps.get(f.owner)?.name, f.source, f.kind, t?.path, t?.note].some((v) =>
              v?.toLowerCase().includes(q),
            ))
        )
      }),
    [kind, scope, state, q, pack, apps, targets, selected],
  )
  const available = useMemo(
    () => filtered.filter((f) => canWrite(targets.get(f.id), policy, f.kind)).map((f) => f.id),
    [filtered, targets, policy],
  )
  const picked = available.filter((id) => selected.has(id)).length
  const listed = pack.apps.filter((a) =>
    [a.name, a.publisher, a.version, matches.get(a.id)?.status].some((v) =>
      v?.toLowerCase().includes(term.trim().toLowerCase()),
    ),
  )
  const pending = review?.matches.filter((m) => m.status === '等你安装').length ?? 0
  function resetFilters(owner = '') {
    setState('')
    setKind('')
    setQuery('')
    setScope(owner)
  }
  function title(f: DataRow) {
    const a = apps.get(f.owner)
    return a?.kind === 'manual' ? '自选资料' : a?.name
  }
  function fileDetail(f: DataRow, t?: Destination) {
    return (
      <Modal
        className="azt-file-modal"
        title={baseName(f.relative)}
        subtitle={title(f) + ' · ' + f.kind + ' · ' + bytes(f.size)}
        close={() => show(undefined)}
        footer={
          <>
            {t && remap && !trial && (
              <Button
                variant="outline"
                onClick={() => {
                  show(undefined)
                  remap(f.owner)
                }}
              >
                <FolderOpen />
                该软件另存
              </Button>
            )}
            <Button onClick={() => show(undefined)}>返回</Button>
          </>
        }
      >
        {t && (
          <Note tone={t.state === 'new' || t.state === 'same' ? 'good' : 'warn'}>
            {t.note}
            {f.kind === '游戏存档' && t.newer ? '。本机进度更新，仅可另存。' : ''}
          </Note>
        )}
        {!!f.caution && <Note tone="warn">{f.caution}</Note>}
        {!!f.users.length && (
          <Note tone="warn">
            原位置还可能被这些软件使用。{f.users.join('、')}。自动匹配时保留为独立资料。
          </Note>
        )}
        {t?.direct && !trial && remap && (
          <div className="azt-actions mt-3">
            <Button
              size="sm"
              variant="outline"
              onClick={() => {
                show(undefined)
                remap('file:' + f.id)
              }}
            >
              <FolderOpen />
              单独指定文件夹
            </Button>
            {review?.maps['file:' + f.id] && (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  show(undefined)
                  remap('file:' + f.id, '')
                }}
              >
                取消指定
              </Button>
            )}
            <span className="muted text-xs">仅此文件使用原文件名</span>
          </div>
        )}
        <dl className="azt-info">
          {[
            ['原位置', f.source],
            ['目标', t?.path],
            ['来源', f.anchor],
            ['修改时间', f.stamp ? dateTime(f.stamp / 10000 - 11644473600000) : ''],
            ['SHA-256', f.hash],
            ['现有大小', t?.prior_hash ? bytes(t.prior_size) : ''],
            ['现有时间', t?.prior_stamp ? dateTime(t.prior_stamp / 10000 - 11644473600000) : ''],
            ['现有摘要', t?.prior_hash],
          ].map(
            ([k, v]) =>
              v && (
                <div key={k} className={k === '原位置' || k === '目标' ? 'azt-location' : undefined}>
                  <dt>{k}</dt>
                  <dd>{v}</dd>
                  <IconButton label={'复制' + k} onClick={() => copyText(v)}>
                    <Copy size={14} />
                  </IconButton>
                </div>
              ),
          )}
        </dl>
        {f.kind === '插件附件' && (
          <Note tone="warn">插件只会另存为禁用附件。请在确认来源、版本与依赖后自行处理。</Note>
        )}
      </Modal>
    )
  }
  return (
    <>
      <div className="azt-filters">
        <SearchField placeholder="搜索资料或路径" hotkey value={query} onChange={setQuery} />
        <select aria-label="按软件筛选" value={scope} onChange={(e) => setScope(e.target.value)}>
          <option value="">全部来源 · {pack.apps.length}</option>
          {pack.apps.map((a) => (
            <option value={a.id} key={a.id}>
              {a.name} · {counts.get(a.id) || 0}
            </option>
          ))}
        </select>
        <select aria-label="按类别筛选" value={kind} onChange={(e) => setKind(e.target.value)}>
          <option value="">全部类别</option>
          {Array.from(kinds).map(([k, n]) => (
            <option value={k} key={k}>
              {k} · {n}
            </option>
          ))}
        </select>
        <select aria-label="按状态筛选" value={state} onChange={(e) => setState(e.target.value)}>
          <option value="">全部 · {pack.files.length}</option>
          <option value="picked">已选择 · {selected.size}</option>
          {pack.files.some((f) => f.caution) && <option value="caution">配置需核对</option>}
          {review &&
            Object.entries(states).map(([k, v]) => (
              <option value={k} key={k}>
                {v} · {stats.get(k) || 0}
              </option>
            ))}
        </select>
        <IconButton label="清除筛选" onClick={() => resetFilters()}>
          <Filter size={16} />
        </IconButton>
      </div>
      <div className="azt-bulk">
        <Checkbox
          aria-label="选择当前可用资料"
          checked={picked ? (picked === available.length ? true : 'indeterminate') : false}
          disabled={!available.length}
          onCheckedChange={() => select(toggleSet(selected, available))}
        />
        <span>
          可选 {available.length} / {filtered.length}
        </span>
        {selected.size > picked && (
          <button
            className="azt-omitted"
            onClick={() => {
              resetFilters()
              setState('picked')
            }}
          >
            筛选外已选 {selected.size - picked}
          </button>
        )}
        <button className="inline-link" aria-haspopup="dialog" onClick={() => list(true)}>
          <ListChecks size={16} />
          {review ? '匹配与路径' : '软件清单'}
          {pending ? ' · 待装 ' + pending : ''}
        </button>
        <FileNotes notes={summary.notes} skipped={pack.skipped} />
        <div className="spacer" />
        {trial && <Pill tone="brand">试还原</Pill>}
        {!trial && review && changePolicy && (
          <select
            aria-label="同名冲突处理"
            value={policy}
            onChange={(e) => changePolicy(e.target.value as Conflict)}
          >
            <option value="keep">同名保留现有 · {stats.get('conflict') || 0}</option>
            <option value="copy">同名另存副本</option>
            <option value="replace">同名备份后替换</option>
          </select>
        )}
      </div>
      {filtered.length ? (
        <VirtualList
          height={review ? 79 : 65}
          reset={[q, scope, kind, state].join(':')}
          items={filtered}
          itemKey={(f) => f.id}
          className="azt-rows"
          render={(f) => {
            const t = targets.get(f.id),
              blocked = !canWrite(t, policy, f.kind),
              isSelected = selected.has(f.id)
            return (
              <div className={cn('azt-row', isSelected && 'is-picked')}>
                <Checkbox
                  checked={isSelected}
                  disabled={blocked}
                  aria-label={'选择 ' + f.relative}
                  onCheckedChange={() => select(toggleSet(selected, [f.id]))}
                />
                <button className="azt-text" aria-haspopup="dialog" onClick={() => show(f)}>
                  <span className="row gap-2">
                    <strong className="ellipsis" title={f.relative}>
                      {baseName(f.relative)}
                    </strong>
                    <Pill>{f.kind}</Pill>
                    {f.caution && <Pill tone="warn">需核对</Pill>}
                    {f.users.length > 0 && <Pill tone="warn">共用</Pill>}
                    {(usedBy.get(f.id)?.size || 0) > 1 && (
                      <Pill tone="brand">{usedBy.get(f.id)?.size} 份共用</Pill>
                    )}
                    <span className="muted ellipsis">{title(f)}</span>
                  </span>
                  <span className="ellipsis" title={f.source}>
                    {f.source}
                  </span>
                  {t && (
                    <span
                      className={cn('ellipsis', blocked && t.state !== 'same' && 'azt-warning')}
                      title={t.note + (t.path ? ' · ' + t.path : '')}
                    >
                      {t.path ? '→ ' + t.path : t.note}
                    </span>
                  )}
                </button>
                {t && (
                  <button title={t.note} aria-haspopup="dialog" onClick={() => show(f)}>
                    <Pill tone={t.state === 'new' ? 'good' : t.state === 'same' ? '' : 'warn'}>
                      {states[t.state]}
                    </Pill>
                  </button>
                )}
                <span className="muted num">{bytes(f.size)}</span>
                <IconButton label={'查看 ' + f.relative} onClick={() => show(f)}>
                  <ChevronRight size={16} />
                </IconButton>
              </div>
            )
          }}
        />
      ) : (
        <Empty
          icon={pack.files.length ? SearchX : FileStack}
          title={pack.files.length ? '没有符合筛选条件的资料' : '只有软件清单'}
          hint={
            pack.files.length
              ? '试试清除筛选，之前的选择会保留。'
              : review
                ? '可查看软件清单，按需自行安装。'
                : '没有找到支持的资料。可以返回添加文件或文件夹，也可仅导出清单。'
          }
        >
          {pack.files.length > 0 && (
            <Button variant="outline" onClick={() => resetFilters()}>
              清除筛选
            </Button>
          )}
        </Empty>
      )}
      {footer}
      {showApps && (
        <Modal
          wide
          className="azt-match-modal"
          title={review ? '匹配与路径' : '软件清单'}
          subtitle={dateTime(pack.created) + ' · ' + pack.apps.length + ' 个来源' + summary.extra}
          close={() => list(false)}
          footer={
            <>
              {review && (
                <Button variant="ghost" onClick={() => copyText(listText(review))}>
                  <Copy />
                  复制软件清单
                </Button>
              )}
              <div className="spacer" />
              {review && remap && !trial && (
                <Menu
                  items={[
                    {
                      label: '试还原到新目录',
                      icon: FolderOpen,
                      disabled: !pack.files.length,
                      run: () => {
                        list(false)
                        remap('trial')
                      },
                    },
                    { label: '全部另存到文件夹', icon: Files, run: () => remap('*') },
                    {
                      label: '恢复自动匹配',
                      icon: RotateCcw,
                      disabled: !Object.keys(review.maps).length,
                      run: () => remap('*', ''),
                    },
                  ]}
                >
                  <Button variant="outline">
                    <FolderOpen />
                    批量路径
                  </Button>
                </Menu>
              )}
              <Button onClick={() => list(false)}>查看资料</Button>
            </>
          }
        >
          <div className="azt-match-content">
            {review?.warning && <Note tone="warn">{review.warning}</Note>}
            {trial ? (
              <Note>试还原仅写入全新的独立目录，登记偏好保存为 JSON。实际配置与存档保持不变。</Note>
            ) : review ? (
              <Note>
                软件由你自行安装，装好后刷新匹配。另存会在所选位置建立独立资料目录，方便先提取文档。修改路径后需重新勾选。
              </Note>
            ) : (
              <Note>所选软件信息都会写入清单。请在资料页勾选要带走的文件和设置。</Note>
            )}
            <SearchField value={term} onChange={find} placeholder="搜索名称、发布者或匹配状态" />
            {listed.length ? (
              <VirtualList
                items={listed}
                itemKey={(a) => a.id}
                reset={term}
                height={78}
                render={(a) => {
                  const m = matches.get(a.id)
                  return (
                    <div className="azt-row">
                      <button
                        className="azt-text"
                        onClick={() => {
                          resetFilters(a.id)
                          list(false)
                        }}
                      >
                        <span className="row gap-2">
                          <strong className="ellipsis" title={a.name}>
                            {a.name}
                          </strong>
                          <Pill>{counts.get(a.id) ? counts.get(a.id) + ' 项' : '仅清单'}</Pill>
                          {!!a.omitted && <Pill>未选 {a.omitted}</Pill>}
                          {!!a.failures?.length && <Pill tone="warn">未备份 {a.failures.length}</Pill>}
                        </span>
                        <span className="ellipsis">
                          {a.kind === 'manual'
                            ? '自选资料'
                            : [
                                a.publisher || '发布者未知',
                                a.version && '原版 ' + a.version,
                                a.arch,
                                m?.installed && '本机 ' + m.installed,
                              ]
                                .filter(Boolean)
                                .join(' · ')}
                        </span>
                        {m?.directory && (
                          <span className="ellipsis" title={m.directory}>
                            {m.directory}
                          </span>
                        )}
                      </button>
                      {m && (
                        <Pill
                          tone={m.status === '匹配' ? 'good' : m.status === '独立目录' ? 'brand' : 'warn'}
                        >
                          {m.status}
                        </Pill>
                      )}
                      {m && !trial && remap && counts.has(a.id) && (
                        <IconButton label={'另存 ' + a.name} onClick={() => remap(a.id)}>
                          <FolderOpen size={16} />
                        </IconButton>
                      )}
                      {review?.maps[a.id] && remap && (
                        <IconButton label={'重置 ' + a.name + ' 的另存路径'} onClick={() => remap(a.id, '')}>
                          <RotateCcw size={16} />
                        </IconButton>
                      )}
                    </div>
                  )
                }}
              />
            ) : (
              <Empty title="未找到对应软件" />
            )}
          </div>
        </Modal>
      )}
      {detail && fileDetail(detail, targets.get(detail.id))}
    </>
  )
}
