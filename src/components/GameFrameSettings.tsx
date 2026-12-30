import { useState } from 'react'
import { Check, ChevronLeft, ChevronRight } from 'lucide-react'
import { type GameFrame } from '@/lib/gameFrame'
import { type Game } from '@/lib/games'
import { useAZ } from '@/lib/state'
import { GameCard } from './GameCard'
import { IconButton, Toggle } from './common'

const choices = [
  ['auto', '智能主题色'],
  ['classic', '经典幻彩'],
  ['gold', '统一鎏金'],
] as const
const switches = [
  ['ambient', '主题色环境光'],
  ['shimmer', '悬浮流光'],
  ['tilt', '3D 卡片动效'],
] as const

export default function GameFrameSettings({
  frame,
  change,
  games,
  versionFor,
}: {
  frame: GameFrame
  change: (next: GameFrame) => void
  games: Game[]
  versionFor: (id: string) => string
}) {
  const [index, select] = useState(0)
  const game = games[index] ?? games[0]
  const motion = useAZ((s) => s.settings.motion)
  const step = (by: number) => select((i) => (i + by + games.length) % games.length)
  return (
    <div className="frame-editor">
      <div className="frame-preview">
        {game ? (
          <>
            <GameCard
              key={game.id}
              game={game}
              frame={frame}
              preview
              version={versionFor(game.id)}
              reduce={!motion}
              selected={false}
              open={() => step(1)}
            />
            {games.length > 1 && (
              <div className="frame-pager">
                <IconButton label="预览上一款" onClick={() => step(-1)}>
                  <ChevronLeft size={16} />
                </IconButton>
                <span className="num" aria-live="polite" aria-atomic="true">
                  {index + 1} / {games.length}
                </span>
                <IconButton label="预览下一款" onClick={() => step(1)}>
                  <ChevronRight size={16} />
                </IconButton>
              </div>
            )}
          </>
        ) : (
          <span className="muted">添加游戏后可在这里预览</span>
        )}
      </div>
      <div className="frame-options">
        <div className="frame-choices" role="group" aria-label="边框配色">
          {choices.map(([id, title]) => (
            <button key={id} aria-pressed={frame.mode === id} onClick={() => change({ ...frame, mode: id })}>
              <span aria-hidden className={'frame-swatch swatch-' + id} />
              {title}
              {frame.mode === id && <Check size={16} />}
            </button>
          ))}
        </div>
        <label className="frame-intensity">
          边框发光强度
          <output className="num">{frame.strength}%</output>
          <input
            type="range"
            aria-label="边框发光强度"
            aria-valuetext={frame.strength + '%'}
            value={frame.strength}
            min="0"
            max="100"
            onChange={(e) => change({ ...frame, strength: e.target.valueAsNumber })}
          />
        </label>
        {switches.map(([key, label]) => (
          <div className="frame-switch" key={key}>
            <span>{label}</span>
            <Toggle
              label={label}
              checked={frame[key]}
              change={(value) => change({ ...frame, [key]: value })}
            />
          </div>
        ))}
        {!motion && <p className="art-hint">已关闭界面动效。可在偏好设置中开启。</p>}
      </div>
    </div>
  )
}
