import { useCallback, useEffect, useRef, useState } from 'react'
import { adminApi } from '../../api/admin'
import { apiUrl } from '../../api/client'
import type { AutoTagOverview, PlaceCandidate, PlaceView } from '../../api/types'

const PLACES_EXAMPLE = `{
  "places": [
    { "name": "家", "lat": 31.2304, "lon": 121.4737, "radius_m": 200 }
  ]
}`

function formatClock(ts: number | null): string {
  if (!ts) return ''
  return new Date(ts * 1000).toLocaleString('zh-CN', { hour12: false })
}

function formatDay(ts: number): string {
  const d = new Date(ts * 1000)
  return `${d.getFullYear()}年${d.getMonth() + 1}月`
}

function formatRange(a: number, b: number): string {
  if (!a || !b) return ''
  const fa = formatDay(a)
  const fb = formatDay(b)
  return fa === fb ? fa : `${fa} ~ ${fb}`
}

function CandidateRow({
  cand,
  saving,
  onAdd,
}: {
  cand: PlaceCandidate
  saving: boolean
  onAdd: (name: string, cand: PlaceCandidate) => void
}) {
  const [name, setName] = useState('')
  const add = () => {
    const v = name.trim()
    if (v) onAdd(v, cand)
  }
  return (
    <div className="candidate-row">
      <div className="candidate-row__thumbs">
        {cand.sample_media_ids.map((id) => (
          <img key={id} src={apiUrl(`/api/media/${id}/thumb`)} alt="" loading="lazy" />
        ))}
      </div>
      <div className="candidate-row__info">
        <div className="candidate-row__title">
          {cand.count} 张 · {formatRange(cand.first_taken_at, cand.last_taken_at)}
        </div>
        <div className="candidate-row__sub">
          {cand.lat.toFixed(5)}, {cand.lon.toFixed(5)} · 建议半径 {cand.radius_m} 米
        </div>
      </div>
      {cand.existing_place ? (
        <span className="adm-badge adm-badge--auto">已是「{cand.existing_place}」</span>
      ) : (
        <div className="candidate-row__add">
          <input
            className="admin-input admin-input--sm"
            value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') add()
            }}
            placeholder="起个名，如 家"
            maxLength={40}
            aria-label="候选地点名称"
          />
          <button
            type="button"
            className="btn btn--small btn--primary"
            disabled={saving || !name.trim()}
            onClick={add}
          >
            添加
          </button>
        </div>
      )}
    </div>
  )
}

/**
 * 后台「自动打标」：
 * - 一键启动离线任务：EXIF GPS → 本地地点映射表 → 自动 location 标签；
 *   同天同地点 ≥3 张 → 自动 event 标签（随后自动合集机制会把它们收进"自动生成"）。
 * - 扫描完成后会自动衔接运行；候选地点从照片 GPS 聚类出来，命名即可写入 places.json。
 * - 任务可断点续跑（media_auto_tag 记录每张媒体的处理签名），运行中每 0.5 秒轮询进度。
 * - 人脸识别（face_id / ArcFace ONNX 模型）当前版本未启用，如实说明。
 */
export function AdminAutoTag({ password }: { password: string }) {
  const [data, setData] = useState<AutoTagOverview | null>(null)
  const [candidates, setCandidates] = useState<PlaceCandidate[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [starting, setStarting] = useState(false)
  const [savingPlaces, setSavingPlaces] = useState(false)
  const [clearing, setClearing] = useState(false)
  const wasRunning = useRef(false)

  const loadCandidates = useCallback(async () => {
    try {
      const list = await adminApi.autoTag.candidates(password)
      setCandidates(list)
    } catch {
      setCandidates([])
    }
  }, [password])

  const load = useCallback(async () => {
    try {
      const d = await adminApi.autoTag.overview(password)
      setData(d)
      setError(null)
      return d
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
      return null
    }
  }, [password])

  useEffect(() => {
    void load()
    void loadCandidates()
  }, [load, loadCandidates])

  // 运行中轮询进度
  useEffect(() => {
    if (!data?.running) return
    const t = window.setInterval(() => {
      void load()
    }, 500)
    return () => window.clearInterval(t)
  }, [data?.running, load])

  // 任务刚跑完：候选地点可能变了，刷新一下
  useEffect(() => {
    const running = data?.running ?? false
    if (wasRunning.current && !running) void loadCandidates()
    wasRunning.current = running
  }, [data?.running, loadCandidates])

  const start = async () => {
    setStarting(true)
    setMessage(null)
    try {
      const res = await adminApi.autoTag.start(password)
      if (!res.started) setMessage('已有自动打标任务在运行')
      await load()
    } catch (e) {
      setMessage(`启动失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setStarting(false)
    }
  }

  const savePlaces = async (next: PlaceView[], okMessage: string) => {
    setSavingPlaces(true)
    setMessage(null)
    try {
      const res = await adminApi.places.save(next, password)
      setMessage(
        okMessage +
          (res.auto_tag_started
            ? '，已自动开始重新打标'
            : '（自动打标正在运行，稍后会按新表重算）'),
      )
      await load()
      await loadCandidates()
    } catch (e) {
      setMessage(`保存地点失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setSavingPlaces(false)
    }
  }

  const addCandidate = (name: string, cand: PlaceCandidate) => {
    const places = data?.places ?? []
    void savePlaces(
      [...places, { name, lat: cand.lat, lon: cand.lon, radius_m: cand.radius_m }],
      `已添加地点「${name}」`,
    )
  }

  const removePlace = (index: number) => {
    const places = data?.places ?? []
    const target = places[index]
    if (!target) return
    if (!window.confirm(`删除地点「${target.name}」？删除后重新打标会撤销它的自动地点标签。`))
      return
    void savePlaces(
      places.filter((_, i) => i !== index),
      `已删除地点「${target.name}」`,
    )
  }

  const clearAutoTags = async () => {
    if (
      !window.confirm(
        '清除所有自动标签？会删掉自动打标写入的全部标签关联并清空进度记录（手动打的标签保留），下次点自动打标会从头重跑。',
      )
    )
      return
    setClearing(true)
    setMessage(null)
    try {
      const res = await adminApi.autoTag.clear(password)
      setMessage(
        `已清除自动标签：移除 ${res.removed_links} 条关联、${res.removed_tags} 个自动标签、${res.removed_media_records} 条进度记录`,
      )
      await load()
      await loadCandidates()
    } catch (e) {
      setMessage(`清除失败：${e instanceof Error ? e.message : String(e)}`)
    } finally {
      setClearing(false)
    }
  }

  const running = data?.running ?? false
  const total = data?.total ?? 0
  const processed = data?.processed ?? 0
  const percent =
    total > 0 ? Math.min(100, Math.round((processed / total) * 100)) : running ? 0 : 100
  const hasRun = Boolean(data?.started_at)
  const places = data?.places ?? []
  const placesFile = data?.places_file ?? ''
  const pendingCandidates = (candidates ?? []).filter((c) => !c.existing_place)

  return (
    <div className="admin-panel admin-panel--wide">
      {error && <div className="state state--error">加载失败：{error}</div>}
      {message && (
        <div className="admin-toast" role="status" onClick={() => setMessage(null)}>
          {message}
        </div>
      )}

      <div className="adm-tip glass">
        自动打标只写入"自动"标签，<b>不会覆盖</b>你手动打的标签，也<b>不会</b>把照片标成已整理。
        <b>新照片扫描完成后会自动衔接跑一次</b>，也可以在这里手动触发。
        <br />① 读照片 EXIF 里的 GPS → 在下方地点映射表里找半径内最近的地点 → 自动打上<b>地点</b>
        标签；
        <br />② 同一天 + 同一个地点 ≥ 3 张 → 自动打上<b>事件</b>标签（如「客厅 · 2025年3月15日」），
        这些事件标签和地点标签会被自动合集机制收进"自动生成"。
      </div>

      {/* 任务控制 + 进度 */}
      <section className="admin-card glass autotag-card">
        <div className="admin-card__head">
          <span className="admin-card__title">自动打标任务</span>
          <span className="admin-card__head-right">
            {running ? (
              <span className="status-badge status-badge--featured">
                运行中{data?.trigger === 'scan' ? '（随扫描）' : ''}
              </span>
            ) : hasRun ? (
              <span className="status-badge status-badge--draft">
                上次完成 {formatClock(data?.finished_at ?? null)}
                {data?.trigger ? ` · ${data.trigger === 'scan' ? '随扫描自动' : '手动'}` : ''}
              </span>
            ) : (
              <span className="status-badge status-badge--draft">尚未运行</span>
            )}
          </span>
        </div>
        <div className="autotag-body">
          <div className="autotag-actions">
            <button
              type="button"
              className="btn btn--primary"
              disabled={running || starting}
              onClick={() => void start()}
            >
              {running ? '正在自动打标…' : starting ? '启动中…' : '开始自动打标'}
            </button>
            <button
              type="button"
              className="btn btn--small"
              disabled={running || clearing}
              onClick={() => void clearAutoTags()}
              title="删除所有自动写入的标签和进度记录（手动标签保留）"
            >
              {clearing ? '清除中…' : '清除所有自动标签'}
            </button>
            <span className="admin-hint">
              已处理过且没变化的照片会自动跳过（断点续跑）；改了地点映射表后会自动重新匹配全部照片。
            </span>
          </div>

          {data?.last_error && (
            <div className="autotag-error" role="alert">
              上次运行出错：{data.last_error}
            </div>
          )}

          {hasRun && (
            <>
              <div className="autotag-progress" aria-label="自动打标进度">
                <div
                  className={`autotag-progress__bar ${running && total === 0 ? 'is-indeterminate' : ''}`}
                  style={{ width: `${percent}%` }}
                />
              </div>
              <div className="autotag-progress__meta">
                <span>
                  {running
                    ? total === 0
                      ? '正在检查媒体…'
                      : `正在处理 ${processed} / ${total}（${percent}%）`
                    : `处理 ${processed} / ${total}（${percent}%）`}
                </span>
                {running && data?.current && (
                  <span className="autotag-current">{data.current}</span>
                )}
              </div>
            </>
          )}

          <div className="autotag-stats">
            <div className="autotag-stat">
              <span className="autotag-stat__num">{total}</span>
              <span className="autotag-stat__label">本次待处理</span>
            </div>
            <div className="autotag-stat">
              <span className="autotag-stat__num">{processed}</span>
              <span className="autotag-stat__label">已处理</span>
            </div>
            <div className="autotag-stat">
              <span className="autotag-stat__num">{data?.tagged ?? 0}</span>
              <span className="autotag-stat__label">新打地点标签（张）</span>
            </div>
            <div className="autotag-stat">
              <span className="autotag-stat__num">{data?.events ?? 0}</span>
              <span className="autotag-stat__label">识别事件（个）</span>
            </div>
            <div className="autotag-stat">
              <span className="autotag-stat__num">{data?.skipped ?? 0}</span>
              <span className="autotag-stat__label">跳过（已完成）</span>
            </div>
          </div>
        </div>
      </section>

      {/* 地点映射表 + 候选地点 */}
      <section className="admin-card glass">
        <div className="admin-card__head">
          <span className="admin-card__title">地点映射表</span>
          <span className="admin-card__head-right adm-badge">{places.length} 个地点</span>
        </div>
        <div className="autotag-body">
          <div className="autotag-places-path">
            文件：<code>{placesFile}</code>
            <span className="admin-hint">（也可以直接改文件；内容变了会重新匹配全部照片）</span>
          </div>

          {data?.places_error ? (
            <div className="autotag-error" role="alert">
              地点映射表解析失败：{data.places_error}
            </div>
          ) : places.length === 0 ? (
            <div className="autotag-empty">
              <p className="admin-hint">
                还没有配置地点。可以在下面的候选地点里给常去的地方起个名直接添加，或者在数据目录下新建{' '}
                <code>places.json</code>：
              </p>
              <pre className="autotag-code">{PLACES_EXAMPLE}</pre>
              <p className="admin-hint">
                字段：<code>name</code> 会自动变成地点标签名；<code>lat</code> / <code>lon</code>{' '}
                是经纬度；
                <code>radius_m</code> 是匹配半径（米，缺省 200）。
              </p>
            </div>
          ) : (
            <div className="adm-table adm-table--places">
              <div className="adm-table__head">
                <span>地点标签</span>
                <span>纬度</span>
                <span>经度</span>
                <span>匹配半径</span>
                <span>操作</span>
              </div>
              {places.map((p, i) => (
                <div key={`${p.name}-${i}`} className="adm-row adm-row--static">
                  <span className="adm-ellipsis">{p.name}</span>
                  <span className="adm-cell-muted" data-label="纬度">
                    {p.lat.toFixed(6)}
                  </span>
                  <span className="adm-cell-muted" data-label="经度">
                    {p.lon.toFixed(6)}
                  </span>
                  <span className="adm-col-count" data-label="匹配半径">
                    {p.radius_m} 米
                  </span>
                  <span className="adm-cell-ops">
                    <button
                      type="button"
                      className="btn btn--small"
                      disabled={savingPlaces}
                      onClick={() => removePlace(i)}
                    >
                      删除
                    </button>
                  </span>
                </div>
              ))}
            </div>
          )}

          <div className="candidate-head">
            <span className="adm-section-title">候选地点（从照片 GPS 自动找出来）</span>
            {candidates !== null && candidates.length > 0 && (
              <span className="admin-hint">
                共 {candidates.length} 处，{pendingCandidates.length} 处还没命名
              </span>
            )}
          </div>
          {candidates === null ? (
            <div className="state state--small">正在分析照片位置…</div>
          ) : candidates.length === 0 ? (
            <p className="admin-hint">
              还没有足够的 GPS 照片（同一个地方附近 ≥ 3 张才会成为候选）。带 GPS
              的照片入库后再来看看。
            </p>
          ) : (
            <div className="candidate-list">
              {candidates.map((c) => (
                <CandidateRow key={c.key} cand={c} saving={savingPlaces} onAdd={addCandidate} />
              ))}
            </div>
          )}
        </div>
      </section>

      {/* 人脸识别：如实说明当前未启用 */}
      <section className="admin-card glass">
        <div className="admin-card__head">
          <span className="admin-card__title">人脸识别</span>
          <span className="admin-card__head-right status-badge status-badge--draft">未启用</span>
        </div>
        <div className="autotag-body">
          <p className="admin-hint autotag-face-note">
            按人物的自动打标需要 face_id（ONNX + ArcFace）模型文件与 ONNX Runtime
            运行库，体积较大且本机离线拿不到， 当前版本只提供上面的「位置 +
            事件」自动打标；人脸标签仍可在「待整理」里手动打。
          </p>
        </div>
      </section>
    </div>
  )
}
