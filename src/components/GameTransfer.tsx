import { useMemo, useState } from 'react'
import { Copy, FolderOpen, Network } from 'lucide-react'
import { Button, IconButton, Modal, Note, Pill, VirtualList } from './common'
import { ask, reveal, run } from '@/lib/state'
import { baseName, type Bundle, type Review } from '@/lib/transfer'

type RefLine = { profile: string; name: string; group: string; from: string; to?: string; reason?: string }
const labels: Record<string, string> = { packages: '资源包', natives: '原生插件', savefile: '独立存档' }
export const omissions = (bundle: Bundle, selected: Set<string>) =>
  bundle.bindings.filter(
    (b) =>
      selected.has(b.profile) &&
      (b.expected === 0 ||
        b.expected !== b.members.length ||
        b.members.some((id) => !selected.has(id)) ||
        b.blocked),
  )
export function GameTransfer({
  pack,
  review,
  selected,
}: {
  pack: Bundle
  review?: Review
  selected: Set<string>
}) {
  const [lines, display] = useState<RefLine[]>(),
    [active, choose] = useState(''),
    [file, saved] = useState('')
  const profiles = useMemo(() => pack.files.filter((f) => f.kind === 'MOD 资源'), [pack])
  async function inspect() {
    const data = review
      ? await run<RefLine[]>('核对迁移后的 ME3 路径', { op: 'transferGame', id: review.id }, false)
      : pack.bindings.map((b) => {
          const count = b.members.filter((id) => selected.has(id)).length
          return {
            profile: b.profile,
            name: b.name,
            group: b.group,
            from: b.source,
            to: b.expected ? '已选 ' + count + ' / ' + b.expected + ' 项' : '',
            reason:
              b.blocked ||
              (!b.expected
                ? '未找到可迁移的资源，请返回添加资料'
                : !selected.has(b.profile)
                  ? '此配置未选'
                  : count !== b.expected
                    ? '资源未选齐'
                    : ''),
          }
        })
    if (data) {
      display(data)
      choose(profiles[0]?.id || '')
      saved('')
    }
  }
  const filtered = lines?.filter((l) => l.profile === active) || []
  async function write() {
    if (
      !review ||
      !(await ask(
        '生成路径预览副本？',
        '请先恢复此配置和全部引用。净空将复核文件，在配置旁新建 .me3.txt 文本。不会修改原配置或启用插件。',
        '生成文本副本',
      ))
    )
      return
    const output = await run<string>('验证资料并生成路径副本', {
      op: 'transferGameCopy',
      id: review.id,
      extra: active,
    })
    if (output) saved(output)
  }
  if (!pack.bindings.length) return null
  return (
    <>
      <IconButton label="ME3 引用与路径" onClick={inspect}>
        <Network size={17} />
      </IconButton>
      {lines && (
        <Modal
          wide
          className="az-log"
          title="ME3 引用与路径"
          subtitle={review ? '按新位置预览，原配置保留' : '共用资源只计一次，勾选配置不会自动勾选外部文件'}
          close={() => display(undefined)}
          footer={
            <>
              <Button variant="ghost" onClick={() => display(undefined)}>
                返回资料
              </Button>
              <div className="spacer" />
              {review && (
                <Button disabled={!filtered.length || filtered.some((l) => l.reason)} onClick={write}>
                  <Copy />
                  生成路径副本
                </Button>
              )}
            </>
          }
        >
          <Note>
            {review
              ? '先选择另存目录并恢复所需资料。完整校验后才能生成 .me3.txt，插件保持禁用。'
              : '检查每个配置的存档、资源包和插件。没找到的外部资源，可以返回“选择软件与额外资料”手动添加。'}
          </Note>
          <select
            className="az-game-select"
            aria-label="切换 ME3 配置"
            value={active}
            onChange={(e) => {
              choose(e.target.value)
              saved('')
            }}
          >
            {profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {baseName(p.relative)} · {p.source}
              </option>
            ))}
          </select>
          {file && (
            <div className="azt-path">
              <span>{file}</span>
              <IconButton label="打开副本位置" onClick={() => reveal(file, true)}>
                <FolderOpen size={16} />
              </IconButton>
            </div>
          )}
          <VirtualList
            items={filtered}
            height={84}
            reset={active}
            itemKey={(l) => String(lines.indexOf(l))}
            render={(l) => (
              <div className="azt-row">
                <div className="azt-text">
                  <span className="row gap-2">
                    <strong className="ellipsis">{l.name}</strong>
                    <Pill>{labels[l.group]}</Pill>
                  </span>
                  <span className="ellipsis" title={l.from}>
                    {l.from}
                  </span>
                  <span className={l.reason ? 'ellipsis azt-warning' : 'ellipsis'} title={l.to || l.reason}>
                    {[l.to, l.reason].filter(Boolean).join(' · ')}
                  </span>
                </div>
                <Pill tone={l.reason ? 'warn' : 'good'}>
                  {l.reason ? '待核对' : review ? '已映射' : '已选择'}
                </Pill>
              </div>
            )}
          />
        </Modal>
      )}
    </>
  )
}
