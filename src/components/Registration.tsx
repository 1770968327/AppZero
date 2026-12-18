import { useState } from 'react'
import { AnimatePresence } from 'motion/react'
import { Copy, Database } from 'lucide-react'
import { Button, Empty, Modal, Pill, SearchField, VirtualList } from './common'
import { set, useAZ, copyText } from '@/lib/state'
import { matches, cn } from '@/lib/utils'
import type { Registration } from '@/lib/types'

function Keys({ record: r }: { record: Registration }) {
  const [q, search] = useState(''),
    [current, choose] = useState(r.fields[0])
  const rows = r.fields.filter((f) => matches(q, f.key, f.name, f.kind, f.display))
  const focus = rows.includes(current) ? current : rows[0]
  const close = () => set({ registration: undefined })
  return (
    <Modal
      title={
        <>
          注册表项<Pill tone="brand">只读</Pill>
        </>
      }
      wide
      className="registry-view"
      close={close}
      footer={
        <>
          <div className="grow">
            <small className="muted">
              {rows.length} / {r.fields.length} 条
            </small>
          </div>
          <Button variant="outline" onClick={() => copyText(r.path + (focus?.key ? '\\' + focus.key : ''))}>
            <Copy />
            复制键路径
          </Button>
          <Button disabled={!focus?.display} variant="outline" onClick={() => copyText(focus.display)}>
            <Copy />
            复制数据
          </Button>
          <Button onClick={close}>返回</Button>
        </>
      }
    >
      <div className="path-box data-type">
        <Database size={16} />
        <span className="break">{r.path}</span>
      </div>
      <div className="bar my-3">
        <small className="muted">仅展示常用软件信息和数值，其余数据只显示类型与长度。</small>
        <SearchField value={q} onChange={search} placeholder="筛选键名或数据" />
      </div>
      {rows.length ? (
        <VirtualList
          items={rows}
          itemKey={(r) => r.key + '\0' + r.name}
          height={57}
          reset={q}
          render={(f) => (
            <button
              className={cn('tool-row w-full text-left', focus === f && 'is-picked')}
              onClick={() => choose(f)}
              aria-pressed={focus === f}
            >
              <div className="grow min-w-0">
                <strong className="ellipsis block">
                  {f.key ? f.key + '\\' : ''}
                  {f.name}
                </strong>
                <p className="ellipsis data-type">{f.display || '未展示数据'}</p>
              </div>
              <Pill>{f.kind}</Pill>
              <small className="muted num">{f.bytes} B</small>
            </button>
          )}
        />
      ) : (
        <Empty title="没有匹配的键值" />
      )}
      {focus && (
        <div className="registry-focus data-type break">
          <strong>
            {focus.key ? focus.key + '\\' : ''}
            {focus.name}
          </strong>
          <p>{focus.display || '未展示数据'}</p>
        </div>
      )}
    </Modal>
  )
}
export function RegistrationDialog() {
  const r = useAZ((s) => s.registration)
  return <AnimatePresence>{r && <Keys key={r.path} record={r} />}</AnimatePresence>
}
