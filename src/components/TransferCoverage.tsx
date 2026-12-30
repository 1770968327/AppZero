import { useMemo, useState } from 'react'
import { motion } from 'motion/react'
import { ClipboardList, FileDown } from 'lucide-react'
import { Button, Empty, IconButton, Modal, Note, Pill, SearchField, VirtualList, easing } from './common'
import { useMotionEnabled } from '@/lib/appearance'
import { pick } from '@/lib/api'
import { ask, fail, reveal, run } from '@/lib/state'
import { bytes } from '@/lib/utils'
import type { Bundle, Review } from '@/lib/transfer'

export function Coverage({
  pack,
  selected,
  failed,
}: {
  pack: Bundle
  selected: Set<string>
  failed?: string[]
}) {
  const animated = useMotionEnabled()
  const [open, show] = useState(false),
    [term, query] = useState('')
  const data = useMemo(() => {
    const rows = new Map(pack.apps.map((a) => [a.id, { ...a, total: 0, chosen: 0, missing: 0, size: 0 }]))
    const missed = new Set(failed)
    for (const f of pack.files) {
      const item = rows.get(f.owner)
      if (!item) continue
      item.total++
      if (missed.has(f.id)) item.missing++
      else if (selected.has(f.id)) {
        item.chosen++
        item.size += f.size
      }
    }
    return [...rows.values()].sort(
      (a, b) =>
        b.missing - a.missing ||
        Number(!!a.chosen) - Number(!!b.chosen) ||
        a.name.localeCompare(b.name, 'zh-CN'),
    )
  }, [pack, selected, failed])
  const count = data.filter((r) => !r.chosen).length
  const visible = data.filter((r) =>
    [r.name, r.version, r.publisher, r.chosen ? '已选资料' : '仅清单', r.missing ? '未备份' : ''].some((v) =>
      v.toLowerCase().includes(term.trim().toLowerCase()),
    ),
  )
  return (
    <>
      <button className="azt-coverage" aria-haspopup="dialog" onClick={() => show(true)}>
        <ClipboardList size={16} />
        <span>
          含资料 {data.length - count} 个来源 · 仅清单 {count} 个
        </span>
        {data.length > 0 && (
          <span className="azt-coverage-rail" aria-hidden="true">
            <motion.i
              initial={animated ? { scaleX: 0 } : false}
              animate={{ scaleX: (data.length - count) / data.length }}
              transition={{ duration: animated ? 0.38 : 0, ease: easing }}
            />
          </span>
        )}
        <span>逐项核对</span>
      </button>
      {open && (
        <Modal
          className="azt-match-modal"
          title={failed ? '已打包的资料' : '确认每款软件的备份范围'}
          close={() => show(false)}
          footer={<Button onClick={() => show(false)}>返回</Button>}
        >
          <div className="azt-match-content">
            <Note tone={count ? 'warn' : ''}>
              仅清单只能帮助核对名称和版本。识别不到的资料可以手动添加。
              {failed ? '未备份项目需要另行补备。' : '返回资料页可更改选择。'}
            </Note>
            <SearchField value={term} onChange={query} placeholder="搜索软件或输入“仅清单”" />
            {visible.length ? (
              <VirtualList
                height={66}
                items={visible}
                itemKey={(a) => a.id}
                reset={term}
                render={(r) => (
                  <div className="azt-row">
                    <div className="azt-text">
                      <strong className="ellipsis">{r.name}</strong>
                      <span className="ellipsis">
                        {r.total
                          ? '已识别 ' + r.total + ' 项 · 未选 ' + (r.total - r.chosen - r.missing) + ' 项'
                          : '未识别到支持的资料'}
                      </span>
                    </div>
                    {!!r.missing && <Pill tone="warn">未备份 {r.missing}</Pill>}
                    <Pill tone={r.chosen ? 'good' : 'warn'}>
                      {r.chosen
                        ? (failed ? '已验证 ' : '已选 ') + r.chosen + ' 项 · ' + bytes(r.size)
                        : '仅清单'}
                    </Pill>
                  </div>
                )}
              />
            ) : (
              <Empty title="没有符合条件的来源">
                {term && (
                  <Button variant="outline" size="sm" onClick={() => query('')}>
                    显示全部来源
                  </Button>
                )}
              </Empty>
            )}
          </div>
        </Modal>
      )}
    </>
  )
}
export function Report({ view }: { view: Review }) {
  async function report() {
    if (
      !(await ask(
        '导出迁移核对单？',
        '将以明文记录软件名、版本、匹配情况和各类资料的处理数量。省略个人路径、自选资料名称和文件内容。',
        '选择位置',
      ))
    )
      return
    try {
      const path = await pick('folder')
      if (!path) return
      const file = await run<string>('导出本机迁移核对单', { op: 'transferReport', id: view.id, path })
      if (file && (await ask('核对单已保存', file, '查看位置'))) await reveal(file, true)
    } catch (e) {
      fail(e)
    }
  }
  return (
    <IconButton label="导出迁移核对单" onClick={report}>
      <FileDown size={16} />
    </IconButton>
  )
}
